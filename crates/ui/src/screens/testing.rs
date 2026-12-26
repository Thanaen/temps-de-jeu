//! Ce que partagent les tests des écrans de corrections (programmes, fiche
//! d'un jeu) : un agent qui écrit les corrections dans la base comme le
//! vrai, la fenêtre ouverte sur un écran, et les gestes de l'utilisateur.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_channel::Sender;
use gpui::{
    Entity, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext,
};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tdj_core::format::Lang;
use tdj_core::model::{Detection, GameId, Precision, ProgramId};
use tdj_core::platform::{AutostartState, HourCycle, Weekday};
use tdj_core::protocol::{
    CurrentSession, ErrorCode, Live, NotGameTarget, Outcome, UiMessage, Undo,
};
use tdj_store::{Erasure, NewSession, Refused, Store};

use super::game::GameSheet;
use super::games::Games;
use super::programs::dismissed::Dismissed;
use super::programs::unrecognized::Unrecognized;
use crate::Env;
use crate::clock::Clock;
use crate::commands::Commands;
use crate::feed::FeedEvent;
use crate::shell::Shell;
use crate::tab::Screen;

const ENV: Env = Env {
    lang: Lang::Fr,
    first_weekday: Weekday::Monday,
    hour_cycle: HourCycle::H24,
    reduce_motion: false,
};

const SATURDAY_EVENING: &str = "2026-12-05T21:36:00Z";

/// Ce que fait l'agent des commandes qu'il reçoit.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Il les écrit et le dit, comme `run/corrections.rs`.
    Apply,
    /// Il les écrit, mais sa réponse se perd.
    ApplyUnanswered,
    /// Il les écrit, puis la base devient illisible pour l'interface.
    ApplyThenUnreadable,
    /// Il les refuse.
    Refuse,
    /// Il ne répond pas à temps, sans rien écrire.
    Silent,
}

/// Un agent qui écrit les corrections dans la base, comme le vrai : un
/// jeton d'annulation vaut jusqu'à son échéance, à son horloge, qui avance
/// avec celle des tests, et une correction contraire à l'état est refusée.
struct Agent {
    store: Store,
    clock: Clock,
    answer: Answer,
    /// Ce qu'il fait d'une sorte de commande, à la place de `answer`.
    by_kind: HashMap<&'static str, Answer>,
    /// Ce que met la réponse à chaque sorte de commande.
    late: HashMap<&'static str, Duration>,
    undos: HashMap<String, Erasure>,
    asked: Vec<UiMessage>,
}

/// La sorte d'une commande, comme `late` la nomme.
fn kind(message: &UiMessage) -> &'static str {
    match message {
        UiMessage::MarkGame { .. } => "mark_game",
        UiMessage::MarkNotGame { .. } => "mark_not_game",
        UiMessage::Undo { .. } => "undo",
        UiMessage::RestoreDismissed { .. } => "restore_dismissed",
        UiMessage::RenameGame { .. } => "rename_game",
        UiMessage::MergeGames { .. } => "merge_games",
        UiMessage::SplitGame { .. } => "split_game",
        UiMessage::DeleteSession { .. } => "delete_session",
        UiMessage::DeleteGame { .. } => "delete_game",
        other => panic!("commande inattendue : {other:?}"),
    }
}

/// La réponse de l'agent à une écriture, refus compris.
fn outcome<T>(written: tdj_store::Result<T>, done: impl FnOnce(T) -> Outcome) -> Outcome {
    match written {
        Ok(written) => done(written),
        Err(tdj_store::Error::Refused(Refused::NotFound)) => Outcome::Failed(ErrorCode::NotFound),
        Err(tdj_store::Error::Refused(Refused::Invalid)) => Outcome::Failed(ErrorCode::Invalid),
        Err(e) => panic!("écriture de l'agent : {e}"),
    }
}

impl Agent {
    fn handle(&mut self, message: UiMessage) -> Result<Outcome, String> {
        self.asked.push(message.clone());
        let answer = self
            .by_kind
            .get(kind(&message))
            .copied()
            .unwrap_or(self.answer);
        match answer {
            Answer::Apply | Answer::ApplyUnanswered | Answer::ApplyThenUnreadable => {}
            Answer::Refuse => return Ok(Outcome::Failed(ErrorCode::Internal)),
            Answer::Silent => return Err("pas de réponse de l'agent".to_owned()),
        }
        let now = self.clock.timestamp().as_millisecond();
        let undos = &mut self.undos;
        let mut undoable = |erasure: Erasure| {
            let token = format!("u-{}", undos.len() + 1);
            let until = erasure.until;
            undos.insert(token.clone(), erasure);
            Outcome::Done {
                undo: Some(Undo { token, until }),
            }
        };
        let done = |_| Outcome::Done { undo: None };
        let outcome = match message {
            UiMessage::MarkNotGame { target, .. } => {
                outcome(self.store.dismiss(target, now), &mut undoable)
            }
            UiMessage::DeleteSession { session_id, .. } => {
                outcome(self.store.delete_session(session_id, now), &mut undoable)
            }
            UiMessage::DeleteGame { game_id, .. } => {
                outcome(self.store.delete_game(game_id, now), &mut undoable)
            }
            UiMessage::RenameGame { game_id, name, .. } => {
                outcome(self.store.rename_game(game_id, &name), done)
            }
            UiMessage::MergeGames {
                source_id,
                target_id,
                ..
            } => outcome(self.store.merge_games(source_id, target_id), done),
            UiMessage::SplitGame { game_id, .. } => outcome(self.store.split_game(game_id), done),
            UiMessage::MarkGame {
                program_id,
                game_id,
                ..
            } => outcome(self.store.mark_game(program_id, game_id, now), |_| {
                Outcome::Done { undo: None }
            }),
            UiMessage::RestoreDismissed { program_id, .. } => {
                outcome(self.store.restore_dismissed(program_id), |_| {
                    Outcome::Done { undo: None }
                })
            }
            UiMessage::Undo { undo_token, .. } => match self.undos.get(&undo_token) {
                Some(erasure)
                    if now < erasure.until && self.store.undo_erasure(erasure).unwrap() =>
                {
                    self.undos.remove(&undo_token);
                    Outcome::Done { undo: None }
                }
                _ => Outcome::Failed(ErrorCode::Invalid),
            },
            other => panic!("commande inattendue : {other:?}"),
        };
        match answer {
            Answer::ApplyUnanswered => Err("réponse perdue".to_owned()),
            Answer::ApplyThenUnreadable => {
                self.store
                    .connection()
                    .execute_batch("ALTER TABLE session RENAME TO session_away")
                    .unwrap();
                Ok(outcome)
            }
            _ => Ok(outcome),
        }
    }
}

/// La fenêtre, active, son agent et la base, que le test écrit aussi.
pub(crate) struct Fixture {
    pub(crate) shell: Entity<Shell>,
    pub(crate) events: Sender<FeedEvent>,
    _dir: tempfile::TempDir,
    pub(crate) store: Store,
    agent: Arc<Mutex<Agent>>,
}

impl Fixture {
    /// La fenêtre ouverte sur `screen`, la base remplie par `fill`.
    pub(crate) fn open(
        cx: &mut TestAppContext,
        screen: Screen,
        fill: impl FnOnce(&mut Store),
    ) -> (Fixture, &mut VisualTestContext) {
        let dir = tempfile::tempdir().unwrap();
        let path: PathBuf = dir.path().join("t.db");
        let mut store = Store::open(&path).unwrap();
        fill(&mut store);
        let (events, inbox) = async_channel::unbounded();
        let at: Timestamp = SATURDAY_EVENING.parse().unwrap();
        let agent = Arc::new(Mutex::new(Agent {
            store: Store::open(&path).unwrap(),
            clock: Clock::following(at, TimeZone::UTC, cx.executor()),
            answer: Answer::Apply,
            by_kind: HashMap::new(),
            late: HashMap::new(),
            undos: HashMap::new(),
            asked: Vec::new(),
        }));
        let commands = {
            let asks = Arc::clone(&agent);
            let late = Arc::clone(&agent);
            Commands::with_latency(
                Arc::new(move |message| asks.lock().unwrap().handle(message)),
                Arc::new(move |message| {
                    let late = &late.lock().unwrap().late;
                    late.get(kind(message)).copied().unwrap_or_default()
                }),
            )
        };
        let executor = cx.executor();
        cx.update(|cx| {
            crate::install(cx, ENV, inbox, Some(path), commands);
            cx.set_global(Clock::following(at, TimeZone::UTC, executor));
        });
        let (shell, cx) = cx.add_window_view(Shell::new);
        cx.update(|window, _| window.activate_window());
        shell.update_in(cx, |shell, window, cx| shell.open(screen, window, cx));
        cx.run_until_parked();
        let fixture = Fixture {
            shell,
            events,
            _dir: dir,
            store,
            agent,
        };
        (fixture, cx)
    }

    pub(crate) fn unrecognized(&self, cx: &mut VisualTestContext) -> Entity<Unrecognized> {
        self.shell
            .read_with(cx, |shell, _| shell.unrecognized().clone())
    }

    pub(crate) fn game(&self, cx: &mut VisualTestContext) -> Entity<GameSheet> {
        self.shell.read_with(cx, |shell, _| shell.game().clone())
    }

    pub(crate) fn games(&self, cx: &mut VisualTestContext) -> Entity<Games> {
        self.shell.read_with(cx, |shell, _| shell.games().clone())
    }

    pub(crate) fn dismissed(&self, cx: &mut VisualTestContext) -> Entity<Dismissed> {
        self.shell
            .read_with(cx, |shell, _| shell.dismissed().clone())
    }

    pub(crate) fn screen_shown(&self, cx: &mut VisualTestContext) -> Screen {
        self.shell.read_with(cx, |shell, _| shell.screen())
    }

    pub(crate) fn open_screen(&self, cx: &mut VisualTestContext, screen: Screen) {
        self.shell
            .update_in(cx, |shell, window, cx| shell.open(screen, window, cx));
        cx.run_until_parked();
    }

    /// L'agent publie son état : `waiting` programmes attendent une
    /// décision, et la barre d'onglets le dit.
    pub(crate) fn live(&self, cx: &mut VisualTestContext, waiting: u32) {
        let at: Timestamp = SATURDAY_EVENING.parse().unwrap();
        self.events
            .try_send(FeedEvent::Live(Live {
                now: at.as_millisecond(),
                current: None,
                today_active_ms: 0,
                unrecognized_pending: waiting,
                precision: Precision::Full,
                autostart: AutostartState::Enabled,
                update_available: None,
                update_ready: false,
            }))
            .unwrap();
        cx.run_until_parked();
    }

    /// L'agent mesure une session de `game` en ce moment.
    pub(crate) fn playing(&self, cx: &mut VisualTestContext, game: GameId, name: &str) {
        let at: Timestamp = SATURDAY_EVENING.parse().unwrap();
        self.events
            .try_send(FeedEvent::Live(Live {
                now: at.as_millisecond(),
                current: Some(CurrentSession {
                    game_id: game,
                    name: name.to_owned(),
                    session_started_at: at.as_millisecond() - 600_000,
                    active_ms: 600_000,
                }),
                today_active_ms: 600_000,
                unrecognized_pending: 0,
                precision: Precision::Full,
                autostart: AutostartState::Enabled,
                update_available: None,
                update_ready: false,
            }))
            .unwrap();
        cx.run_until_parked();
    }

    /// La base a changé : l'agent le publie.
    pub(crate) fn data_changed(&self, cx: &mut VisualTestContext) {
        self.events.try_send(FeedEvent::DataChanged).unwrap();
        cx.run_until_parked();
    }

    pub(crate) fn message(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.shell.read_with(cx, |shell, cx| shell.message(cx))
    }

    /// Le libellé du bouton du message, s'il en a un.
    pub(crate) fn message_button(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.message_button_focus(cx).map(|(label, _)| label)
    }

    pub(crate) fn message_button_focus(
        &self,
        cx: &mut VisualTestContext,
    ) -> Option<(String, FocusHandle)> {
        self.shell
            .read_with(cx, |shell, cx| shell.message_button(cx))
    }

    /// Amène le focus sur le bouton du message, puis Entrée.
    pub(crate) fn press_message_button(&self, cx: &mut VisualTestContext) {
        let (_, button) = self
            .message_button_focus(cx)
            .expect("le message propose d'annuler");
        cx.update(|window, cx| window.focus(&button, cx));
        press(cx, "enter");
        cx.run_until_parked();
    }

    /// Ctrl+Z, ou Cmd+Z sous macOS : la touche que la coquille lie.
    pub(crate) fn ctrl_z(&self, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(crate::shell::UNDO_KEY);
        cx.run_until_parked();
    }

    /// Amène le focus sur `button`, puis Espace.
    pub(crate) fn press_button(&self, cx: &mut VisualTestContext, button: &FocusHandle) {
        cx.update(|window, cx| window.focus(button, cx));
        press(cx, "space");
        cx.run_until_parked();
    }

    /// Les messages affichés pendant `by`, chacun une fois, dans l'ordre.
    pub(crate) fn told_during(&self, by: Duration, cx: &mut VisualTestContext) -> Vec<String> {
        let mut told: Vec<String> = Vec::new();
        let step = Duration::from_millis(250);
        let mut waited = Duration::ZERO;
        while waited < by {
            if let Some(message) = self.message(cx)
                && told.last() != Some(&message)
            {
                told.push(message);
            }
            wait(step, cx);
            waited += step;
        }
        told
    }

    pub(crate) fn focused(&self, cx: &mut VisualTestContext, handle: &FocusHandle) -> bool {
        cx.update(|window, _| handle.is_focused(window))
    }

    /// Ce que l'agent fait des commandes, sauf des sortes que
    /// [`Fixture::answer_to`] a nommées.
    pub(crate) fn answer(&self, answer: Answer) {
        self.agent.lock().unwrap().answer = answer;
    }

    /// Ce que l'agent fait des commandes `kind`, quel que soit `answer`.
    pub(crate) fn answer_to(&self, kind: &'static str, answer: Answer) {
        self.agent.lock().unwrap().by_kind.insert(kind, answer);
    }

    /// Les réponses à `kind` arrivent après `by`, et les commandes envoyées
    /// après elles attendent (`Commands::send`).
    pub(crate) fn late(&self, kind: &'static str, by: Duration) {
        self.agent.lock().unwrap().late.insert(kind, by);
    }

    pub(crate) fn asked(&self) -> Vec<UiMessage> {
        self.agent.lock().unwrap().asked.clone()
    }

    /// Le sélecteur du bouton `button` de la ligne de `name` : celui que
    /// lui donne `row_button`.
    pub(crate) fn selector(&self, button: &str, name: &str) -> &'static str {
        let key = self.id(name).0;
        Box::leak(format!("{button}-{key}").into_boxed_str())
    }

    /// Un double clic au milieu du bouton `button` de la ligne de `name`,
    /// comme le fait une souris : le second clic arrive après que l'écran
    /// s'est redessiné. Rend le point cliqué.
    /// Un double clic sur le bouton `button` de la ligne `name`.
    pub(crate) fn double_click(
        &self,
        cx: &mut VisualTestContext,
        button: &str,
        name: &str,
    ) -> gpui::Point<gpui::Pixels> {
        double_click(cx, self.selector(button, name))
    }

    pub(crate) fn id(&self, name: &str) -> ProgramId {
        self.store
            .connection()
            .query_row(
                "SELECT id FROM program WHERE display_name = ?1",
                [name],
                |row| row.get(0),
            )
            .map(ProgramId)
            .unwrap()
    }
}

/// Un programme non reconnu et ses sessions closes : (jour, minutes
/// actives), chacune commencée à 20 h.
pub(crate) fn played(store: &Store, exe: &str, sessions: &[(&str, i64)]) -> ProgramId {
    let program = store
        .find_or_create_program(&format!("/jeux/{exe}"), exe, None)
        .unwrap()
        .id;
    for (day, minutes) in sessions {
        let date: Date = day.parse().unwrap();
        let started_at_ms = TimeZone::UTC
            .to_timestamp(date.at(20, 0, 0, 0))
            .unwrap()
            .as_millisecond();
        let id = store
            .open_session(&NewSession {
                program_id: program,
                started_at_ms,
                local_date: day,
                utc_offset_min: 0,
                detection: Detection::Heuristic,
                precision: Precision::Full,
            })
            .unwrap();
        store
            .connection()
            .execute(
                "UPDATE session SET active_ms = ?2, launched_ms = ?2, is_open = 0 WHERE id = ?1",
                rusqlite::params![id.0, minutes * 60_000],
            )
            .unwrap();
    }
    program
}

/// Un jeu nommé `name`, marqué jeu depuis la liste des non reconnus, et ses
/// sessions closes : (jour, minutes actives).
pub(crate) fn marked_game(store: &mut Store, name: &str, sessions: &[(&str, i64)]) -> GameId {
    let program = played(store, name, sessions);
    store.mark_game(program, None, 0).unwrap();
    store
        .connection()
        .query_row(
            "SELECT game_id FROM program WHERE id = ?1",
            [program.0],
            |row| row.get(0),
        )
        .map(GameId)
        .unwrap()
}

/// Des programmes vus tourner une fois, écartés pour de bon : le délai
/// d'annulation passé, la purge les a réduits à leur nom.
pub(crate) fn dismissed_for_good(store: &mut Store, names: &[&str]) {
    for exe in names {
        let program = played(store, exe, &[("2026-12-04", 10)]);
        store
            .dismiss(
                NotGameTarget::Program {
                    program_id: program,
                },
                0,
            )
            .unwrap();
    }
    store.purge_expired(i64::MAX).unwrap();
}

/// Une vraie frappe : touche enfoncée, puis relâchée ; Entrée et Espace
/// agissent au relâchement.
pub(crate) fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("touche valide");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
}

pub(crate) fn wait(by: Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

/// Un double clic de souris au centre de `selector` : le second clic
/// arrive après que l'écran s'est redessiné. Rend le point cliqué.
pub(crate) fn double_click(
    cx: &mut VisualTestContext,
    selector: &'static str,
) -> gpui::Point<gpui::Pixels> {
    redraw(cx);
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} n'est pas dessiné"))
        .center();
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count,
        });
        redraw(cx);
    }
    at
}

pub(crate) fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// Un réglage de banc lu dans l'environnement, `default` sinon.
pub(crate) fn setting(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// Coupe les `fsync` d'une base de banc : `Store::open` en fait un par
/// écriture (FR-007), et remplir des milliers de sessions prendrait des
/// minutes.
pub(crate) fn without_fsync(store: &Store) {
    store
        .connection()
        .execute_batch("PRAGMA synchronous = OFF")
        .unwrap();
}

/// Les durées de plusieurs exécutions d'un banc, en millisecondes, triées.
pub(crate) struct Timings(Vec<f64>);

impl Timings {
    pub(crate) fn of(runs: usize, mut run: impl FnMut()) -> Timings {
        assert!(runs > 0, "un banc chronomètre au moins une exécution");
        let mut times: Vec<f64> = (0..runs)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1_000.
            })
            .collect();
        times.sort_by(f64::total_cmp);
        Timings(times)
    }

    pub(crate) fn median(&self) -> f64 {
        self.0[self.0.len() / 2]
    }
}

impl fmt::Display for Timings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "médiane {:.2} ms (min {:.2}, max {:.2})",
            self.median(),
            self.0[0],
            self.0[self.0.len() - 1]
        )
    }
}

/// `frames` images complètes de l'écran ouvert, après une première qui
/// chauffe.
pub(crate) fn frame_timings(frames: usize, cx: &mut VisualTestContext) -> Timings {
    redraw(cx);
    Timings::of(frames, || redraw(cx))
}
