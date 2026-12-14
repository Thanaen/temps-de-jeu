use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_channel::Sender;
use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, px};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tdj_core::format::Lang;
use tdj_core::model::{Detection, Precision, ProgramState};
use tdj_core::platform::{HourCycle, Weekday};
use tdj_core::protocol::{ErrorCode, NotGameTarget, Undo};
use tdj_store::{Dismissal, NewSession, Store};

use super::*;
use crate::Env;
use crate::clock::Clock;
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

/// Un agent qui écrit les corrections dans la base, comme le vrai :
/// « Proposer de nouveau » efface le programme et ne rend pas de jeton.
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
        UiMessage::RestoreDismissed { .. } => "restore_dismissed",
        UiMessage::MarkNotGame { .. } => "mark_not_game",
        UiMessage::Undo { .. } => "undo",
        other => panic!("commande inattendue : {other:?}"),
    }
}

impl Agent {
    fn handle(&mut self, message: UiMessage) -> Result<Outcome, String> {
        self.asked.push(message.clone());
        match self.answer {
            Answer::Apply => {}
            Answer::Refuse => return Ok(Outcome::Failed(ErrorCode::Internal)),
            Answer::Silent => return Err("pas de réponse de l'agent".to_owned()),
        }
        let now = self.clock.timestamp().as_millisecond();
        Ok(match message {
            UiMessage::RestoreDismissed { program_id, .. } => {
                match self.store.restore_dismissed(program_id) {
                    Ok(_) => Outcome::Done { undo: None },
                    Err(_) => Outcome::Failed(ErrorCode::Invalid),
                }
            }
            UiMessage::MarkNotGame { target, .. } => {
                let dismissal = self.store.dismiss(target, now).unwrap();
                let token = format!("u-{}", self.undos.len() + 1);
                let until = dismissal.until;
                self.undos.insert(token.clone(), dismissal);
                Outcome::Done {
                    undo: Some(Undo { token, until }),
                }
            }
            UiMessage::Undo { undo_token, .. } => match self.undos.remove(&undo_token) {
                Some(dismissal) if self.store.undo_dismissal(&dismissal).unwrap() => {
                    Outcome::Done { undo: None }
                }
                _ => Outcome::Failed(ErrorCode::Invalid),
            },
            other => panic!("commande inattendue : {other:?}"),
        })
    }
}

struct Fixture {
    shell: Entity<Shell>,
    events: Sender<FeedEvent>,
    _dir: tempfile::TempDir,
    store: Store,
    agent: Arc<Mutex<Agent>>,
}

/// La fenêtre, active, ouverte sur l'écran des programmes écartés. Trois
/// programmes y sont, écartés pour de bon, le délai d'annulation passé :
/// obs64.exe, TerraNova.x86_64 et Discord.exe, entrés dans cet ordre.
fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open_with(cx, &["obs64.exe", "TerraNova.x86_64", "Discord.exe"])
}

fn open_with<'a>(
    cx: &'a mut TestAppContext,
    dismissed: &[&str],
) -> (Fixture, &'a mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("t.db");
    let mut store = Store::open(&path).unwrap();
    for exe in dismissed {
        let program = program(&store, exe);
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
        shell.open(Screen::Dismissed, window, cx);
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

/// Un programme vu tourner une fois, non reconnu.
fn program(store: &Store, exe: &str) -> ProgramId {
    let program = store
        .find_or_create_program(&format!("/jeux/{exe}"), exe, None)
        .unwrap()
        .id;
    store
        .open_session(&NewSession {
            program_id: program,
            started_at_ms: 1_000,
            local_date: "2026-12-04",
            utc_offset_min: 0,
            detection: Detection::Heuristic,
            precision: Precision::Full,
        })
        .unwrap();
    program
}

impl Fixture {
    fn screen(&self, cx: &mut VisualTestContext) -> Entity<Dismissed> {
        self.shell
            .read_with(cx, |shell, _| shell.dismissed().clone())
    }

    fn shown(&self, cx: &mut VisualTestContext) -> Vec<String> {
        let screen = self.screen(cx);
        screen.read_with(cx, |screen, _| screen.shown_for_test())
    }

    fn message(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.shell.read_with(cx, |shell, cx| shell.message(cx))
    }

    fn message_button(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.shell
            .read_with(cx, |shell, cx| shell.message_button(cx))
            .map(|(label, _)| label)
    }

    fn button(&self, cx: &mut VisualTestContext, name: &str) -> FocusHandle {
        let screen = self.screen(cx);
        screen
            .read_with(cx, |screen, _| screen.button_for_test(name))
            .unwrap_or_else(|| panic!("pas de ligne {name}"))
    }

    fn back(&self, cx: &mut VisualTestContext) -> FocusHandle {
        self.screen(cx)
            .read_with(cx, |screen, _| screen.back_focus().clone())
    }

    /// Amène le focus sur « Proposer de nouveau » d'une ligne, puis Espace.
    fn restore(&self, cx: &mut VisualTestContext, name: &str) {
        let button = self.button(cx, name);
        cx.update(|window, cx| window.focus(&button, cx));
        press(cx, "space");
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

    fn focused(&self, cx: &mut VisualTestContext, handle: &FocusHandle) -> bool {
        cx.update(|window, _| handle.is_focused(window))
    }

    fn screen_shown(&self, cx: &mut VisualTestContext) -> Screen {
        self.shell.read_with(cx, |shell, _| shell.screen())
    }

    fn answer(&self, answer: Answer) {
        self.agent.lock().unwrap().answer = answer;
    }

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

    /// Le compte du réglage « Programmes écartés », `None` pour « Aucun ».
    fn settings_count(&self, cx: &mut VisualTestContext) -> Option<u32> {
        self.shell.read_with(cx, |shell, cx| {
            shell.settings().read(cx).dismissed_for_test()
        })
    }

    fn open_screen(&self, cx: &mut VisualTestContext, screen: Screen) {
        self.shell
            .update_in(cx, |shell, window, cx| shell.open(screen, window, cx));
        cx.run_until_parked();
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

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

const DISCORD: &str = "Discord.exe";
const OBS: &str = "obs64.exe";
const TERRA: &str = "TerraNova.x86_64";

fn restored_text(name: &str) -> String {
    format!("{name} sera de nouveau proposé à son prochain lancement.")
}

fn refused_text(name: &str) -> String {
    format!("{name} est resté écarté\u{a0}: la demande n’a pas pu être enregistrée.")
}

#[gpui::test]
fn the_dismissed_programs_are_listed_by_name(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    assert_eq!(fixture.shown(cx), [DISCORD, OBS, TERRA]);
    assert_eq!(fixture.screen_shown(cx).tab(), Tab::Settings);
}

/// Le réglage compte les programmes écartés ; son lien ouvre la liste, et le
/// lien de retour y ramène le focus.
#[gpui::test]
fn the_settings_item_counts_them_and_opens_the_list(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.open_screen(cx, Screen::Tab(Tab::Settings));
    assert_eq!(fixture.settings_count(cx), Some(3));
    let link = fixture.shell.read_with(cx, |shell, cx| {
        shell.settings().read(cx).dismissed_focus().clone()
    });
    cx.update(|window, cx| window.focus(&link, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fixture.screen_shown(cx), Screen::Dismissed);

    let back = fixture.back(cx);
    cx.update(|window, cx| window.focus(&back, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Settings));
    assert!(fixture.focused(cx, &link), "le focus revient sur le lien");
}

#[gpui::test]
fn suggest_again_takes_the_row_away_and_says_when_it_comes_back(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let obs = fixture.id(OBS);
    fixture.restore(cx, OBS);
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::RestoreDismissed { program_id, .. }] if *program_id == obs
    ));
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
    assert_eq!(fixture.message(cx), Some(restored_text(OBS)));
    // Rien ne se défait : le programme attend son prochain lancement parmi
    // les non reconnus, sans y paraître encore.
    assert_eq!(fixture.message_button(cx), None);
    assert_eq!(
        fixture
            .store
            .program(&format!("/jeux/{OBS}"))
            .unwrap()
            .map(|p| p.state),
        Some(ProgramState::Unrecognized)
    );
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 0);
    // Le focus passe à la ligne suivante.
    let next = fixture.button(cx, TERRA);
    assert!(fixture.focused(cx, &next));
    cx.simulate_keystrokes(crate::shell::UNDO_KEY);
    cx.run_until_parked();
    assert_eq!(fixture.asked().len(), 1, "Ctrl+Z n'envoie rien");
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
    fixture.open_screen(cx, Screen::Tab(Tab::Settings));
    assert_eq!(fixture.settings_count(cx), Some(2));
}

/// La dernière ligne partie, le focus revient à la précédente ; la liste
/// vidée, au lien de retour, et la phrase de la liste vide prend sa place.
#[gpui::test]
fn the_focus_follows_the_list_down_to_the_back_link(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.restore(cx, TERRA);
    let previous = fixture.button(cx, OBS);
    assert!(fixture.focused(cx, &previous));
    fixture.restore(cx, OBS);
    fixture.restore(cx, DISCORD);
    assert_eq!(fixture.shown(cx), Vec::<String>::new());
    let back = fixture.back(cx);
    assert!(fixture.focused(cx, &back));
    assert_eq!(fixture.message(cx), Some(restored_text(DISCORD)));
    fixture.open_screen(cx, Screen::Tab(Tab::Settings));
    assert_eq!(fixture.settings_count(cx), None, "« Aucun »");
}

fn refused(answer: Answer, cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(answer);
    fixture.restore(cx, OBS);
    assert_eq!(
        fixture.shown(cx),
        [DISCORD, OBS, TERRA],
        "la base n'a pas changé"
    );
    assert_eq!(fixture.message(cx), Some(refused_text(OBS)));
    assert_eq!(fixture.message_button(cx), None);
}

#[gpui::test]
fn a_refused_request_brings_the_row_back_and_says_so(cx: &mut TestAppContext) {
    refused(Answer::Refuse, cx);
}

#[gpui::test]
fn a_request_without_answer_brings_the_row_back_and_says_so(cx: &mut TestAppContext) {
    refused(Answer::Silent, cx);
}

/// Restée sans réponse, la demande peut être écrite plus tard : l'agent le
/// dit en publiant, la ligne part et le message ne dit plus vrai.
#[gpui::test]
fn a_late_write_withdraws_the_refusal(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx);
    fixture.answer(Answer::Silent);
    fixture.restore(cx, OBS);
    assert_eq!(fixture.message(cx), Some(refused_text(OBS)));
    let obs = fixture.id(OBS);
    fixture.store.restore_dismissed(obs).unwrap();
    fixture.events.try_send(FeedEvent::DataChanged).unwrap();
    cx.run_until_parked();
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
    assert_eq!(fixture.message(cx), None);
}

/// Un refus se dit jusqu'au bout : la confirmation qui suit attend qu'il
/// s'en aille.
#[gpui::test]
fn a_confirmation_waits_for_a_refusal(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::Refuse);
    fixture.restore(cx, OBS);
    fixture.answer(Answer::Apply);
    fixture.restore(cx, TERRA);
    assert_eq!(fixture.shown(cx), [DISCORD, OBS]);
    assert_eq!(
        fixture.told_during(Duration::from_secs(20), cx),
        [refused_text(OBS), restored_text(TERRA)]
    );
}

/// Un écart encore annulable, demandé depuis les programmes non reconnus :
/// son message garde « Annuler », et celui de « Proposer de nouveau » le
/// suit. L'écart, dans son délai, n'est pas encore dans la liste.
#[gpui::test]
fn the_message_waits_for_an_undo_still_offered(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    program(&fixture.store, "zeta.exe");
    fixture.events.try_send(FeedEvent::DataChanged).unwrap();
    cx.run_until_parked();
    fixture.open_screen(cx, Screen::Unrecognized);
    let back = fixture.shell.read_with(cx, |shell, cx| {
        shell.unrecognized().read(cx).back_focus().clone()
    });
    // Au clavier : le lien de retour, « C'est un jeu », « Ce n'est pas un
    // jeu ».
    cx.update(|window, cx| window.focus(&back, cx));
    cx.simulate_keystrokes("tab tab");
    press(cx, "space");
    cx.run_until_parked();
    let dismissed = "zeta.exe ne sera plus proposé. Temps observé effacé.";
    assert_eq!(fixture.message(cx).as_deref(), Some(dismissed));

    fixture.open_screen(cx, Screen::Dismissed);
    assert_eq!(fixture.shown(cx), [DISCORD, OBS, TERRA]);
    fixture.restore(cx, OBS);
    assert_eq!(fixture.message(cx).as_deref(), Some(dismissed));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    // Le délai passé, le message qui défait s'en va, puis celui qui
    // attendait vient.
    wait(motion::UNDO_DELAY + motion::FAST, cx);
    assert_eq!(fixture.message(cx), Some(restored_text(OBS)));
}

/// Un refus, puis le même programme proposé de nouveau, cette fois avec
/// succès : le refus ne dit plus vrai, il se retire et la confirmation se
/// dit aussitôt.
#[gpui::test]
fn a_refusal_no_longer_true_gives_way(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::Refuse);
    fixture.restore(cx, OBS);
    fixture.answer(Answer::Apply);
    fixture.late("restore_dismissed", Duration::from_secs(2));
    fixture.restore(cx, OBS);
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
    assert_eq!(fixture.message(cx), Some(refused_text(OBS)));
    wait(Duration::from_secs(2), cx);
    assert_eq!(fixture.message(cx), Some(restored_text(OBS)));
}

/// 137 programmes : l'en-tête reste, seules les lignes défilent, et la zone
/// suit le focus jusqu'à la dernière ligne.
#[gpui::test]
fn a_long_list_follows_the_focus(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..137).map(|n| format!("programme-{n:03}.exe")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (fixture, cx) = open_with(cx, &names);
    redraw(cx);
    let scroll = fixture
        .screen(cx)
        .read_with(cx, |screen, _| screen.scroll_for_test().clone());
    assert_eq!(scroll.offset_y(), px(0.));
    let last = fixture.button(cx, "programme-136.exe");
    cx.update(|window, cx| window.focus(&last, cx));
    redraw(cx);
    redraw(cx);
    assert!(scroll.offset_y() < px(-5000.), "{:?}", scroll.offset_y());
    // Proposé de nouveau, il laisse le focus à la précédente, visible.
    fixture.restore(cx, "programme-136.exe");
    let previous = fixture.button(cx, "programme-135.exe");
    assert!(fixture.focused(cx, &previous));
}
