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
/// avec celle des tests.
struct Agent {
    store: Store,
    clock: Clock,
    answer: Answer,
    /// Ce que met la réponse à chaque sorte de commande.
    late: HashMap<&'static str, Duration>,
    undos: HashMap<String, Dismissal>,
    asked: Vec<UiMessage>,
}

fn kind(message: &UiMessage) -> &'static str {
    match message {
        UiMessage::MarkGame { .. } => "mark_game",
        UiMessage::MarkNotGame { .. } => "mark_not_game",
        UiMessage::Undo { .. } => "undo",
        other => panic!("commande inattendue : {other:?}"),
    }
}

impl Agent {
    fn handle(&mut self, message: UiMessage) -> Result<Outcome, String> {
        self.asked.push(message.clone());
        match self.answer {
            Answer::Apply | Answer::ApplyUnanswered | Answer::ApplyThenUnreadable => {}
            Answer::Refuse => return Ok(Outcome::Failed(ErrorCode::Internal)),
            Answer::Silent => return Err("pas de réponse de l'agent".to_owned()),
        }
        let now = self.clock.timestamp().as_millisecond();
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
            UiMessage::Undo { undo_token, .. } => match self.undos.get(&undo_token) {
                Some(dismissal)
                    if now < dismissal.until && self.store.undo_dismissal(dismissal).unwrap() =>
                {
                    self.undos.remove(&undo_token);
                    Outcome::Done { undo: None }
                }
                _ => Outcome::Failed(ErrorCode::Invalid),
            },
            other => panic!("commande inattendue : {other:?}"),
        };
        match self.answer {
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
/// depuis le 1er décembre pour 1 h 35. blender.exe entre le premier dans
/// la base : la liste suit la première session, pas l'ordre d'entrée.
fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("t.db");
    let store = Store::open(&path).unwrap();
    program(
        &store,
        "blender.exe",
        &[("2026-12-01", 60), ("2026-12-03", 35)],
    );
    program(&store, "TerraNova.x86_64", &[("2026-11-28", 50); 4]);
    let (events, inbox) = async_channel::unbounded();
    let at: Timestamp = SATURDAY_EVENING.parse().unwrap();
    let agent = Arc::new(Mutex::new(Agent {
        store: Store::open(&path).unwrap(),
        clock: Clock::following(at, TimeZone::UTC, cx.executor()),
        answer: Answer::Apply,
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

    fn button(&self, cx: &mut VisualTestContext, name: &str, decision: Decision) -> FocusHandle {
        let screen = self.screen(cx);
        screen
            .read_with(cx, |screen, _| screen.button_for_test(name, decision))
            .unwrap_or_else(|| panic!("pas de ligne {name}"))
    }

    fn back(&self, cx: &mut VisualTestContext) -> FocusHandle {
        self.screen(cx)
            .read_with(cx, |screen, _| screen.back_focus().clone())
    }

    /// Amène le focus sur un bouton d'une ligne, puis Espace.
    fn decide(&self, cx: &mut VisualTestContext, name: &str, decision: Decision) {
        let button = self.button(cx, name, decision);
        cx.update(|window, cx| window.focus(&button, cx));
        press(cx, "space");
        cx.run_until_parked();
    }

    /// Amène le focus sur le bouton du message, puis Entrée.
    fn press_message_button(&self, cx: &mut VisualTestContext) {
        let (_, button) = self
            .shell
            .read_with(cx, |shell, cx| shell.message_button(cx))
            .expect("le message propose d'annuler");
        cx.update(|window, cx| window.focus(&button, cx));
        press(cx, "enter");
        cx.run_until_parked();
    }

    /// Les messages affichés pendant `by`, chacun une fois, dans l'ordre.
    fn told_during(&self, by: Duration, cx: &mut VisualTestContext) -> Vec<String> {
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

    /// Ctrl+Z, ou Cmd+Z sous macOS : la touche que la coquille lie.
    fn ctrl_z(&self, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(crate::shell::UNDO_KEY);
        cx.run_until_parked();
    }

    fn focused(&self, cx: &mut VisualTestContext, handle: &FocusHandle) -> bool {
        cx.update(|window, _| handle.is_focused(window))
    }

    fn answer(&self, answer: Answer) {
        self.agent.lock().unwrap().answer = answer;
    }

    /// Les réponses à `kind` arrivent après `by`.
    fn late(&self, kind: &'static str, by: Duration) {
        self.agent.lock().unwrap().late.insert(kind, by);
    }

    fn asked(&self) -> Vec<UiMessage> {
        self.agent.lock().unwrap().asked.clone()
    }

    fn id(&self, name: &str) -> ProgramId {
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
const TERRA: &str = "TerraNova.x86_64";
const BLENDER: &str = "blender.exe";
const TERRA_DISMISSED: &str = "TerraNova.x86_64 ne sera plus proposé. Temps observé effacé.";
const BLENDER_DISMISSED: &str = "blender.exe ne sera plus proposé. Temps observé effacé.";
const BLENDER_GAME: &str =
    "blender.exe est maintenant un jeu. Temps observé ajouté aux statistiques.";

fn refused_text(name: &str) -> String {
    format!("{name} est resté dans la liste\u{a0}: la décision n’a pas pu être enregistrée.")
}

fn still_dismissed_text(name: &str) -> String {
    format!("{name} est resté écarté\u{a0}: l’annulation n’a pas abouti.")
}

#[gpui::test]
fn the_programs_are_listed_from_the_first_seen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    assert_eq!(fixture.shown(cx), BOTH);
}

#[gpui::test]
fn not_a_game_takes_the_row_away_and_offers_to_undo(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::MarkNotGame { .. }]
    ));
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    // Le focus passe à la ligne suivante, sur le même bouton.
    let next = fixture.button(cx, BLENDER, Decision::NotGame);
    assert!(fixture.focused(cx, &next));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 1);
}

#[gpui::test]
fn the_undo_button_brings_the_program_back_and_takes_the_focus_to_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.press_message_button(cx);
    assert!(matches!(
        fixture.asked().last(),
        Some(UiMessage::Undo { undo_token, .. }) if undo_token == "u-1"
    ));
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
    let back = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &back));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 2);
}

#[gpui::test]
fn ctrl_z_undoes_only_while_the_message_is_shown(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
    // Le focus avait suivi le retrait : il revient sur la ligne rendue.
    let back = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &back));

    fixture.decide(cx, BLENDER, Decision::NotGame);
    wait(motion::UNDO_DELAY, cx);
    assert_eq!(fixture.message(cx), None, "le délai est passé");
    let asked = fixture.asked().len();
    fixture.ctrl_z(cx);
    assert_eq!(fixture.asked().len(), asked, "plus rien à défaire");
    assert_eq!(fixture.shown(cx), [TERRA]);
}

/// Deux écarts dans le délai : le message dit les deux et les défait
/// ensemble.
#[gpui::test]
fn undo_all_takes_back_every_dismissal_in_the_delay(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, BLENDER, Decision::NotGame);
    // La dernière ligne partie, le focus revient à la précédente.
    let previous = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &previous));
    wait(Duration::from_secs(2), cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.shown(cx), Vec::<String>::new());
    // La liste vidée, le focus va au lien de retour.
    let back = fixture.back(cx);
    assert!(fixture.focused(cx, &back));
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("2\u{a0}programmes ne seront plus proposés. Temps observé effacé.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    wait(Duration::from_secs(5), cx);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
    // Le focus était au lien de retour : il va à la première ligne rendue.
    let first = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &first));
}

/// Chaque jeton échoit huit secondes après son écart, même si le message,
/// reparti au second, est encore là : le premier n'est plus proposé, et
/// « Annuler » ne défait que le second.
#[gpui::test]
fn undo_all_offers_only_the_dismissals_still_in_their_delay(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, BLENDER, Decision::NotGame);
    wait(Duration::from_secs(5), cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    wait(Duration::from_secs(5), cx);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    fixture.ctrl_z(cx);
    let undone: Vec<String> = fixture
        .asked()
        .into_iter()
        .filter_map(|asked| match asked {
            UiMessage::Undo { undo_token, .. } => Some(undo_token),
            _ => None,
        })
        .collect();
    assert_eq!(undone, ["u-2"], "le jeton échu ne part pas");
    assert_eq!(fixture.shown(cx), [TERRA]);
    assert_eq!(fixture.message(cx), None);
}

/// Le message en pause, fenêtre inactive, ne propose plus un écart dont le
/// jeton est échu : il se retire, et Ctrl+Z n'envoie rien.
#[gpui::test]
fn an_expired_undo_is_withdrawn_even_while_the_message_is_paused(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    cx.deactivate_window();
    cx.run_until_parked();
    wait(Duration::from_secs(5), cx);
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    wait(Duration::from_secs(3), cx);
    assert_eq!(fixture.message(cx), None);
    assert_eq!(fixture.message_button(cx), None);
    cx.update(|window, _| window.activate_window());
    let asked = fixture.asked().len();
    fixture.ctrl_z(cx);
    assert_eq!(fixture.asked().len(), asked, "plus rien à défaire");
    assert_eq!(fixture.shown(cx), [BLENDER]);
}

/// Le délai échu sur « Annuler » qui a le focus : le focus revient à la
/// liste, pas sur un bouton disparu d'où Tab repartirait du haut.
#[gpui::test]
fn an_expired_undo_gives_the_focus_back_to_the_list(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    let (_, undo) = fixture
        .shell
        .read_with(cx, |shell, cx| shell.message_button(cx))
        .unwrap();
    cx.update(|window, cx| window.focus(&undo, cx));
    cx.run_until_parked();
    wait(Duration::from_secs(9), cx);
    assert_eq!(fixture.message_button(cx), None);
    let first = fixture.button(cx, BLENDER, Decision::NotGame);
    assert!(fixture.focused(cx, &first), "le focus est sur la liste");
}

#[gpui::test]
fn it_is_a_game_applies_at_once_without_undo(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.shown(cx), [TERRA]);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_GAME));
    assert_eq!(fixture.message_button(cx), None);
    let previous = fixture.button(cx, TERRA, Decision::Game);
    assert!(fixture.focused(cx, &previous));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 1);
}

/// Un jeu reconnu pendant qu'un écart attend : le message de l'écart reste
/// et se défait encore ; celui du jeu le suit.
#[gpui::test]
fn a_game_marked_during_an_undo_waits_for_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    wait(motion::UNDO_DELAY, cx);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_GAME));
}

/// Une décision refusée pendant qu'un écart se défait encore : le message
/// de l'écart reste, avec le focus sur « Annuler », et le temps de l'écart
/// n'est pas perdu. Le refus se dit ensuite.
#[gpui::test]
fn a_refusal_during_an_undo_waits_for_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.late("mark_game", Duration::from_secs(1));
    fixture.decide(cx, BLENDER, Decision::Game);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    let (_, undo) = fixture
        .shell
        .read_with(cx, |shell, cx| shell.message_button(cx))
        .unwrap();
    cx.update(|window, cx| window.focus(&undo, cx));
    cx.run_until_parked();
    fixture.answer(Answer::Refuse);
    wait(Duration::from_secs(1), cx);
    assert_eq!(fixture.shown(cx), [BLENDER], "blender.exe est revenu");
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    assert!(fixture.focused(cx, &undo), "le focus reste sur « Annuler »");

    fixture.answer(Answer::Apply);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 2);
    assert_eq!(fixture.message(cx), Some(refused_text(BLENDER)));
    let back = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &back));
}

/// Une annulation refusée pendant qu'un écart plus récent se défait : le
/// message de cet écart reste, son bouton et Ctrl+Z avec.
#[gpui::test]
fn a_failed_undo_does_not_hide_a_newer_offer(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.late("undo", Duration::from_secs(1));
    fixture.ctrl_z(cx);
    fixture.decide(cx, BLENDER, Decision::NotGame);
    fixture.answer(Answer::Refuse);
    wait(Duration::from_secs(1), cx);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));

    fixture.answer(Answer::Apply);
    fixture.ctrl_z(cx);
    wait(Duration::from_secs(1), cx);
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx), Some(still_dismissed_text(TERRA)));
}

fn refused(answer: Answer, cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(answer);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.shown(cx), BOTH, "la base n'a pas changé");
    assert_eq!(fixture.message(cx), Some(refused_text(TERRA)));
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
    fixture.decide(cx, TERRA, Decision::Game);
    assert!(fixture.message(cx).is_some());
    let terra = fixture.id(TERRA);
    fixture.store.mark_game(terra, None, 0).unwrap();
    fixture.events.try_send(FeedEvent::DataChanged).unwrap();
    cx.run_until_parked();
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx), None);
}

/// Restée sans réponse, « Ce n'est pas un jeu » a été écrit plus tard,
/// sans que l'écran l'apprenne ; « C'est un jeu », demandé ensuite, est
/// refusé. La ligne part, et le message dit ce que retient la base.
#[gpui::test]
fn a_refusal_on_a_program_decided_meanwhile_says_what_was_kept(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx);
    fixture.answer(Answer::Silent);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.shown(cx), BOTH);
    let terra = fixture.id(TERRA);
    fixture
        .store
        .dismiss(NotGameTarget::Program { program_id: terra }, 0)
        .unwrap();
    fixture.answer(Answer::Refuse);
    fixture.decide(cx, TERRA, Decision::Game);
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx), None, "plus rien à défaire");
}

/// La base illisible après une décision acceptée : rien n'en est conclu,
/// l'écart se défait encore.
#[gpui::test]
fn an_unreadable_base_does_not_turn_a_decision_into_a_refusal(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::ApplyThenUnreadable);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
}

#[gpui::test]
fn an_undo_the_agent_refuses_says_so(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.answer(Answer::Refuse);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx), Some(still_dismissed_text(TERRA)));
}

/// Sans réponse, l'annulation a pu aboutir : seule la base le dit.
#[gpui::test]
fn an_undo_without_answer_that_went_through_says_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.answer(Answer::ApplyUnanswered);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
}

#[gpui::test]
fn the_back_link_returns_to_the_games_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let back = fixture.back(cx);
    cx.update(|window, cx| window.focus(&back, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(
        fixture.shell.read_with(cx, |shell, _| shell.screen()),
        Screen::Tab(Tab::Games)
    );
}

/// « Annuler » pressé depuis l'onglet Jeux : le programme revient, mais le
/// focus ne part pas dans l'écran caché.
#[gpui::test]
fn undo_from_another_screen_leaves_the_focus_there(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.shell.update_in(cx, |shell, window, cx| {
        shell.open(Screen::Tab(Tab::Games), window, cx);
    });
    cx.run_until_parked();
    fixture.press_message_button(cx);
    assert_eq!(
        fixture.shell.read_with(cx, |shell, _| shell.screen()),
        Screen::Tab(Tab::Games)
    );
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 2);
    let terra = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(!fixture.focused(cx, &terra), "le focus est resté sur Jeux");
}

/// L'annulation répond tard ; entre-temps, un nouvel écart propose
/// « Annuler », que l'utilisateur a pris : la réponse ne le lui enlève pas.
#[gpui::test]
fn a_late_undo_leaves_the_focus_on_a_newer_undo_button(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.late("undo", Duration::from_secs(1));
    fixture.press_message_button(cx);
    fixture.decide(cx, BLENDER, Decision::NotGame);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_DISMISSED));
    let (_, undo) = fixture
        .shell
        .read_with(cx, |shell, cx| shell.message_button(cx))
        .unwrap();
    cx.update(|window, cx| window.focus(&undo, cx));
    cx.run_until_parked();
    wait(Duration::from_secs(1), cx);
    assert_eq!(fixture.shown(cx), [TERRA], "TerraNova.x86_64 est revenu");
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    assert!(fixture.focused(cx, &undo), "le focus reste sur « Annuler »");
}

/// Deux échecs attendent derrière le message qui défait : chacun se dit à
/// son tour, aucun ne remplace l'autre.
#[gpui::test]
fn every_failure_waiting_for_the_undo_message_is_told(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    program(&fixture.store, "zeta.exe", &[("2026-12-04", 10)]);
    fixture.events.try_send(FeedEvent::DataChanged).unwrap();
    cx.run_until_parked();
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.late("undo", Duration::from_secs(1));
    fixture.ctrl_z(cx);
    fixture.decide(cx, "zeta.exe", Decision::NotGame);
    fixture.answer(Answer::Refuse);
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(
        fixture.told_during(Duration::from_secs(20), cx),
        [
            "zeta.exe ne sera plus proposé. Temps observé effacé.".to_owned(),
            refused_text(BLENDER),
            still_dismissed_text(TERRA),
        ]
    );
}

/// Un refus attend derrière le message qui défait ; le même programme est
/// redécidé entre-temps, sa ligne partie : le refus ne se dit pas, la
/// nouvelle décision si.
#[gpui::test]
fn a_refusal_is_not_told_while_the_program_is_decided_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.answer(Answer::Refuse);
    fixture.decide(cx, BLENDER, Decision::Game);
    fixture.answer(Answer::Apply);
    fixture.late("mark_game", Duration::from_secs(10));
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.shown(cx), Vec::<String>::new());
    wait(motion::UNDO_DELAY, cx);
    assert_eq!(fixture.message(cx), None);
    wait(Duration::from_secs(2), cx);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_GAME));
}
