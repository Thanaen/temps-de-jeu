use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_channel::Sender;
use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tdj_core::format::Lang;
use tdj_core::model::{Detection, Precision};
use tdj_core::platform::{HourCycle, Weekday};
use tdj_core::protocol::{ErrorCode, Undo};
use tdj_store::{Dismissal, NewSession, Store};

use super::*;
use crate::Env;
use crate::feed::FeedEvent;
use crate::shell::Shell;
use crate::theme::motion;

const ENV: Env = Env {
    lang: Lang::Fr,
    first_weekday: Weekday::Monday,
    hour_cycle: HourCycle::H24,
    reduce_motion: false,
};

const SATURDAY_EVENING: &str = "2026-12-05T21:36:00Z";

/// Ce que fait l'agent des commandes qu'il reçoit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// Il les écrit et le dit, comme `run/corrections.rs`.
    Apply,
    /// Il les refuse.
    Refuse,
    /// Il ne répond pas à temps, sans rien écrire.
    Silent,
}

/// Un agent qui écrit les corrections dans la base, comme le vrai.
struct Agent {
    store: Store,
    answer: Answer,
    undos: HashMap<String, Dismissal>,
    asked: Vec<UiMessage>,
}

impl Agent {
    fn handle(&mut self, message: UiMessage) -> Result<Outcome, String> {
        self.asked.push(message.clone());
        match self.answer {
            Answer::Apply => {}
            Answer::Refuse => return Ok(Outcome::Failed(ErrorCode::Internal)),
            Answer::Silent => return Err("pas de réponse de l'agent".to_owned()),
        }
        let now = Timestamp::now().as_millisecond();
        let outcome = match message {
            UiMessage::MarkNotGame { target, .. } => {
                let dismissal = self.store.dismiss(target, now).unwrap();
                let token = format!("u-{}", self.undos.len() + 1);
                let until = dismissal.until;
                self.undos.insert(token.clone(), dismissal);
                Outcome::Done {
                    undo: Some(Undo { token, until }),
                }
            }
            UiMessage::MarkGame {
                program_id,
                game_id,
                ..
            } => {
                self.store.mark_game(program_id, game_id, now).unwrap();
                Outcome::Done { undo: None }
            }
            UiMessage::Undo { undo_token, .. } => match self.undos.remove(&undo_token) {
                Some(dismissal) if self.store.undo_dismissal(&dismissal).unwrap() => {
                    Outcome::Done { undo: None }
                }
                _ => Outcome::Failed(ErrorCode::Invalid),
            },
            other => panic!("commande inattendue : {other:?}"),
        };
        Ok(outcome)
    }
}

struct Fixture {
    shell: Entity<Shell>,
    events: Sender<FeedEvent>,
    _dir: tempfile::TempDir,
    store: Store,
    agent: Arc<Mutex<Agent>>,
}

/// La fenêtre, active, ouverte sur l'écran des programmes non reconnus.
/// Deux programmes attendent, ceux des maquettes : TerraNova.x86_64, vu
/// 4 fois depuis le 28 novembre pour 3 h 20, et blender.exe, vu 2 fois
/// depuis le 1er décembre pour 1 h 35.
fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("t.db");
    let store = Store::open(&path).unwrap();
    program(&store, "TerraNova.x86_64", &[("2026-11-28", 50); 4]);
    program(
        &store,
        "blender.exe",
        &[("2026-12-01", 60), ("2026-12-03", 35)],
    );
    let (events, inbox) = async_channel::unbounded();
    let agent = Arc::new(Mutex::new(Agent {
        store: Store::open(&path).unwrap(),
        answer: Answer::Apply,
        undos: HashMap::new(),
        asked: Vec::new(),
    }));
    let commands = {
        let agent = Arc::clone(&agent);
        Commands::new(Arc::new(move |message| {
            agent.lock().unwrap().handle(message)
        }))
    };
    cx.update(|cx| {
        crate::install(cx, ENV, inbox, Some(path), commands);
        cx.set_global(Clock::fixed(
            SATURDAY_EVENING.parse().unwrap(),
            TimeZone::UTC,
        ));
    });
    let (shell, cx) = cx.add_window_view(Shell::new);
    cx.update(|window, _| window.activate_window());
    shell.update_in(cx, |shell, window, cx| {
        shell.open(Screen::Unrecognized, window, cx);
    });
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

/// Un programme non reconnu et ses sessions : (jour, minutes actives).
fn program(store: &Store, exe: &str, sessions: &[(&str, i64)]) {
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
}

impl Fixture {
    fn screen(&self, cx: &mut VisualTestContext) -> Entity<Unrecognized> {
        self.shell
            .read_with(cx, |shell, _| shell.unrecognized().clone())
    }

    fn shown(&self, cx: &mut VisualTestContext) -> Vec<String> {
        let screen = self.screen(cx);
        screen.read_with(cx, |screen, _| screen.shown_for_test())
    }

    fn message(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.shell.read_with(cx, |shell, cx| shell.message(cx))
    }

    /// Le libellé du bouton du message, s'il en a un.
    fn message_button(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.shell
            .read_with(cx, |shell, cx| shell.message_button(cx))
            .map(|(label, _)| label)
    }

    fn button(&self, cx: &mut VisualTestContext, name: &str, not_game: bool) -> FocusHandle {
        let screen = self.screen(cx);
        screen
            .read_with(cx, |screen, _| screen.button_for_test(name, not_game))
            .unwrap_or_else(|| panic!("pas de ligne {name}"))
    }

    /// Amène le focus sur un bouton d'une ligne, puis Espace.
    fn decide(&self, cx: &mut VisualTestContext, name: &str, not_game: bool) {
        let button = self.button(cx, name, not_game);
        cx.update(|window, cx| window.focus(&button, cx));
        press(cx, "space");
        cx.run_until_parked();
    }

    fn focused(&self, cx: &mut VisualTestContext, handle: &FocusHandle) -> bool {
        cx.update(|window, _| handle.is_focused(window))
    }

    fn answer(&self, answer: Answer) {
        self.agent.lock().unwrap().answer = answer;
    }

    fn asked(&self) -> Vec<UiMessage> {
        self.agent.lock().unwrap().asked.clone()
    }
}

/// Une vraie frappe : touche enfoncée, puis relâchée ; Entrée et Espace
/// agissent au relâchement.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("touche valide");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
}

fn wait(by: Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

const BOTH: [&str; 2] = ["TerraNova.x86_64", "blender.exe"];
const TERRA_DISMISSED: &str = "TerraNova.x86_64 ne sera plus proposé. Temps observé effacé.";

#[gpui::test]
fn the_programs_are_listed_from_the_first_seen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    let programs = fixture
        .store
        .connection()
        .query_row("SELECT COUNT(*) FROM program", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap();
    assert_eq!(programs, 2);
}

#[gpui::test]
fn not_a_game_takes_the_row_away_and_offers_to_undo(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, "TerraNova.x86_64", true);
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::MarkNotGame { .. }]
    ));
    assert_eq!(fixture.shown(cx), ["blender.exe"]);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    // Le focus passe à la ligne suivante, sur le même bouton.
    let next = fixture.button(cx, "blender.exe", true);
    assert!(fixture.focused(cx, &next));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 1);
}

#[gpui::test]
fn the_undo_button_brings_the_program_back_and_takes_the_focus_to_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, "TerraNova.x86_64", true);
    let (_, button) = fixture
        .shell
        .read_with(cx, |shell, cx| shell.message_button(cx))
        .expect("le message propose d'annuler");
    cx.update(|window, cx| window.focus(&button, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert!(matches!(
        fixture.asked().last(),
        Some(UiMessage::Undo { undo_token, .. }) if undo_token == "u-1"
    ));
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
    let back = fixture.button(cx, "TerraNova.x86_64", true);
    assert!(fixture.focused(cx, &back));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 2);
}

#[gpui::test]
fn ctrl_z_undoes_only_while_the_message_is_shown(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, "TerraNova.x86_64", true);
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);

    fixture.decide(cx, "blender.exe", true);
    wait(motion::UNDO_DELAY, cx);
    assert_eq!(fixture.message(cx), None, "le délai est passé");
    let asked = fixture.asked().len();
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(fixture.asked().len(), asked, "plus rien à défaire");
    assert_eq!(fixture.shown(cx), ["TerraNova.x86_64"]);
}

/// Deux écarts dans le délai : le message dit les deux et les défait
/// ensemble ; le délai est reparti au second.
#[gpui::test]
fn undo_all_takes_back_every_dismissal_in_the_delay(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, "blender.exe", true);
    // La dernière ligne partie, le focus revient à la précédente.
    let previous = fixture.button(cx, "TerraNova.x86_64", true);
    assert!(fixture.focused(cx, &previous));
    wait(Duration::from_secs(5), cx);
    fixture.decide(cx, "TerraNova.x86_64", true);
    assert_eq!(fixture.shown(cx), Vec::<String>::new());
    // La liste vidée, le focus va au lien de retour.
    let back = fixture
        .screen(cx)
        .read_with(cx, |screen, _| screen.back_focus().clone());
    assert!(fixture.focused(cx, &back));
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("2\u{a0}programmes ne seront plus proposés. Temps observé effacé.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    wait(Duration::from_secs(5), cx);
    assert!(fixture.message(cx).is_some(), "le délai est reparti");
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(fixture.shown(cx), BOTH);
}

#[gpui::test]
fn it_is_a_game_applies_at_once_without_undo(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, "blender.exe", false);
    assert_eq!(fixture.shown(cx), ["TerraNova.x86_64"]);
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("blender.exe est maintenant un jeu. Temps observé ajouté aux statistiques.")
    );
    assert_eq!(fixture.message_button(cx), None);
    let previous = fixture.button(cx, "TerraNova.x86_64", false);
    assert!(fixture.focused(cx, &previous));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 1);
}

/// Un jeu reconnu pendant qu'un écart attend : le message de l'écart reste,
/// il ne dit que ce qu'il défait.
#[gpui::test]
fn a_game_does_not_hide_a_pending_undo(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, "TerraNova.x86_64", true);
    fixture.decide(cx, "blender.exe", false);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
}

fn refused(answer: Answer, cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(answer);
    fixture.decide(cx, "TerraNova.x86_64", true);
    assert_eq!(fixture.shown(cx), BOTH, "la base n'a pas changé");
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("TerraNova.x86_64 n’a pas pu être classé\u{a0}: il reste dans la liste.")
    );
    assert_eq!(fixture.message_button(cx), None);
}

#[gpui::test]
fn a_refused_decision_brings_the_row_back_and_says_so(cx: &mut TestAppContext) {
    refused(Answer::Refuse, cx);
}

#[gpui::test]
fn a_decision_without_answer_brings_the_row_back_and_says_so(cx: &mut TestAppContext) {
    refused(Answer::Silent, cx);
}

/// Restée sans réponse, la décision peut être écrite plus tard : l'agent le
/// dit en publiant, la ligne part et le message ne dit plus vrai.
#[gpui::test]
fn a_late_write_withdraws_the_refusal(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx);
    fixture.answer(Answer::Silent);
    fixture.decide(cx, "TerraNova.x86_64", false);
    assert!(fixture.message(cx).is_some());
    let terra = fixture
        .store
        .connection()
        .query_row(
            "SELECT id FROM program WHERE display_name = 'TerraNova.x86_64'",
            [],
            |row| row.get(0),
        )
        .map(ProgramId)
        .unwrap();
    fixture.store.mark_game(terra, None, 0).unwrap();
    fixture.events.try_send(FeedEvent::DataChanged).unwrap();
    cx.run_until_parked();
    assert_eq!(fixture.shown(cx), ["blender.exe"]);
    assert_eq!(fixture.message(cx), None);
}

#[gpui::test]
fn an_undo_the_agent_refuses_says_so(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, "TerraNova.x86_64", true);
    fixture.answer(Answer::Refuse);
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(fixture.shown(cx), ["blender.exe"]);
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("L’annulation n’a pas pu se faire.")
    );
}

#[gpui::test]
fn the_back_link_returns_to_the_games_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let back = fixture
        .screen(cx)
        .read_with(cx, |screen, _| screen.back_focus().clone());
    cx.update(|window, cx| window.focus(&back, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(
        fixture.shell.read_with(cx, |shell, _| shell.screen()),
        Screen::Tab(Tab::Games)
    );
}
