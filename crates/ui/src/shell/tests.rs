use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_channel::Sender;
use gpui::{
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext, point,
};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tdj_core::format::Lang;
use tdj_core::identity::Title;
use tdj_core::model::{Detection, GameId, Launcher, Precision, SourceKind};
use tdj_core::platform::{AutostartState, HourCycle, Weekday};
use tdj_core::protocol::{CurrentSession, ErrorCode, Live, Outcome, Setting, UiMessage};
use tdj_store::{MetadataOutcome, NewSession, SavedCover, Store};

use super::*;
use crate::Env;
use crate::commands::Commands;
use crate::feed::{FeedEvent, Loss};
use crate::search::SearchField;
use crate::theme::motion;

const ENV: Env = Env {
    lang: Lang::Fr,
    first_weekday: Weekday::Monday,
    hour_cycle: HourCycle::H24,
    reduce_motion: false,
};

struct Fixture {
    shell: gpui::Entity<Shell>,
    events: Sender<FeedEvent>,
    dir: tempfile::TempDir,
    store: Store,
    /// Les commandes envoyées à l'agent, qui n'est pas là.
    asked: Arc<Mutex<Vec<UiMessage>>>,
    /// La réponse qu'il leur fait.
    answer: Arc<Mutex<Result<Outcome, String>>>,
}

fn instant(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// La fenêtre ouverte sur une base vide, l'horloge arrêtée à `at` (UTC).
fn open<'a>(cx: &'a mut TestAppContext, at: &str) -> (Fixture, &'a mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("t.db");
    let store = Store::open(&path).unwrap();
    let (events, inbox) = async_channel::unbounded();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let answer = Arc::new(Mutex::new(Ok(Outcome::Done { undo: None })));
    let commands = {
        let (asked, answer) = (Arc::clone(&asked), Arc::clone(&answer));
        // L'agent écrit le réglage, ou efface tout, quand il répond qu'il l'a
        // fait.
        let agent = Mutex::new(Store::open(&path).unwrap());
        Commands::new(Arc::new(move |message| {
            let answer = answer.lock().unwrap().clone();
            if let Ok(Outcome::Done { .. }) = &answer {
                let mut agent = agent.lock().unwrap();
                match &message {
                    UiMessage::SetSetting { key, value, .. } => {
                        let Some(Setting::InternetAccess(on)) = Setting::parse(key, value) else {
                            panic!("réglage inconnu : {key}");
                        };
                        agent.set_internet_access(on).unwrap();
                    }
                    UiMessage::WipeAll { .. } => agent.wipe_all().unwrap(),
                    _ => {}
                }
            }
            asked.lock().unwrap().push(message);
            answer
        }))
    };
    cx.update(|cx| {
        crate::install(cx, ENV, inbox, Some(path), commands);
        cx.set_global(Clock::fixed(instant(at), TimeZone::UTC));
    });
    let (shell, cx) = cx.add_window_view(Shell::new);
    let fixture = Fixture {
        shell,
        events,
        dir,
        store,
        asked,
        answer,
    };
    (fixture, cx)
}

impl Fixture {
    fn send(&self, cx: &mut VisualTestContext, event: FeedEvent) {
        self.events.try_send(event).unwrap();
        cx.run_until_parked();
    }

    /// Une session terminée de `active_ms`, à la date `date` à 10 h UTC.
    fn play(&mut self, name: &str, date: &str, active_ms: i64) {
        let game = self
            .store
            .game_for_title(
                &Title {
                    name: name.into(),
                    source: SourceKind::Launcher(Launcher::Steam),
                    external_id: name.into(),
                },
                0,
            )
            .unwrap();
        let program = self
            .store
            .find_or_create_program(name, "exe", Some(game))
            .unwrap()
            .id;
        let day: Date = date.parse().unwrap();
        let started = day.at(10, 0, 0, 0);
        let started_at_ms = TimeZone::UTC
            .to_timestamp(started)
            .unwrap()
            .as_millisecond();
        let id = self
            .store
            .open_session(&NewSession {
                program_id: program,
                started_at_ms,
                local_date: date,
                utc_offset_min: 0,
                detection: Detection::Catalog,
                precision: Precision::Full,
            })
            .unwrap();
        self.store
            .connection()
            .execute(
                "UPDATE session SET active_ms = ?2, launched_ms = ?2, is_open = 0 WHERE id = ?1",
                rusqlite::params![id.0, active_ms],
            )
            .unwrap();
    }

    /// Le nombre de jeux de la semaine que l'accueil a lus.
    fn week_games(&self, cx: &mut VisualTestContext) -> usize {
        let home = self.shell.read_with(cx, |shell, _| shell.home.clone());
        home.read_with(cx, |home, _| {
            home.loaded_for_test().expect("lu").1.week_games.len()
        })
    }

    /// Ce que l'accueil a lu : version des données et temps du jour.
    fn home(&self, cx: &mut VisualTestContext) -> (u64, Date, usize) {
        let home = self.shell.read_with(cx, |shell, _| shell.home.clone());
        home.read_with(cx, |home, _| {
            let (version, stats) = home.loaded_for_test().expect("lu");
            (version, stats.today, stats.today_games.len())
        })
    }
}

fn live(unrecognized: u32, autostart: AutostartState, now: &str) -> Live {
    Live {
        now: instant(now).as_millisecond(),
        current: None,
        today_active_ms: 0,
        unrecognized_pending: unrecognized,
        precision: Precision::Full,
        autostart,
        update_available: None,
        update_ready: false,
    }
}

fn playing(now: &str) -> Live {
    let mut live = live(0, AutostartState::Enabled, now);
    live.current = Some(CurrentSession {
        game_id: GameId(1),
        name: "Astérie".into(),
        session_started_at: instant(now).as_millisecond() - 60_000,
        active_ms: 60_000,
    });
    live
}

/// Une vraie frappe : touche enfoncée, puis relâchée. `simulate_keystrokes`
/// n'envoie que l'enfoncement, or Entrée et Espace agissent au relâchement.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("touche valide");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
}

fn focused_tab(shell: &gpui::Entity<Shell>, cx: &mut VisualTestContext) -> Option<Tab> {
    let handles = shell.read_with(cx, |shell, _| shell.tab_focus.clone());
    cx.update(|window, _| {
        Tab::ALL
            .into_iter()
            .find(|tab| handles[tab.index()].is_focused(window))
    })
}

/// Tab jusqu'à ce que le focus tombe sur la poignée choisie, au plus
/// `tries` fois.
fn tab_to(
    fixture: &Fixture,
    cx: &mut VisualTestContext,
    tries: usize,
    handle: impl Fn(&Shell) -> FocusHandle,
) -> bool {
    let handle = fixture.shell.read_with(cx, |shell, _| handle(shell));
    for _ in 0..tries {
        cx.simulate_keystrokes("tab");
        if cx.update(|window, _| handle.is_focused(window)) {
            return true;
        }
    }
    false
}

fn screen(fixture: &Fixture, cx: &mut VisualTestContext) -> Screen {
    fixture.shell.read_with(cx, |shell, _| shell.screen())
}

const SATURDAY_EVENING: &str = "2026-12-05T21:36:00Z";

#[gpui::test]
fn the_app_opens_on_the_home_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Home));
}

#[gpui::test]
fn tab_works_from_the_first_frame_without_a_click(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    assert_eq!(focused_tab(&fixture.shell, cx), None);
    cx.simulate_keystrokes("tab");
    assert_eq!(focused_tab(&fixture.shell, cx), Some(Tab::Home));
    cx.simulate_keystrokes("tab");
    assert_eq!(focused_tab(&fixture.shell, cx), Some(Tab::History));
    cx.simulate_keystrokes("shift-tab shift-tab");
    // Avant le premier onglet, le focus quitte la barre : il revient à la fin.
    assert_eq!(focused_tab(&fixture.shell, cx), Some(Tab::Settings));
}

#[gpui::test]
fn enter_and_space_open_the_focused_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    cx.simulate_keystrokes("tab tab");
    press(cx, "enter");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::History));
    cx.simulate_keystrokes("tab");
    press(cx, "space");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Games));
    cx.simulate_keystrokes("tab");
    press(cx, "enter");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Settings));
    cx.simulate_keystrokes("shift-tab shift-tab");
    press(cx, "enter");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::History));
}

#[gpui::test]
fn a_new_tab_opens_scrolled_to_the_top(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    let history = fixture
        .shell
        .read_with(cx, |shell, _| shell.history.clone());
    let offset =
        |cx: &mut VisualTestContext| history.read_with(cx, |history, _| history.scroll_y());
    history.read_with(cx, |history, _| history.scroll_to(px(-120.)));
    assert_eq!(offset(cx), px(-120.));
    fixture.shell.update_in(cx, |shell, window, cx| {
        shell.select(Tab::History, window, cx)
    });
    assert_eq!(offset(cx), px(0.));
}

#[gpui::test]
fn the_unrecognized_link_opens_its_screen_from_the_keyboard(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    // Sans programme en attente, le lien n'existe pas.
    fixture.send(
        cx,
        FeedEvent::Live(live(0, AutostartState::Enabled, SATURDAY_EVENING)),
    );
    assert!(!tab_to(&fixture, cx, 6, |s| s.unrecognized_focus.clone()));
    fixture.send(
        cx,
        FeedEvent::Live(live(2, AutostartState::Enabled, SATURDAY_EVENING)),
    );
    // Les onglets d'abord, puis le lien, avant l'icône des Réglages.
    assert!(tab_to(&fixture, cx, 6, |s| s.unrecognized_focus.clone()));
    press(cx, "enter");
    assert_eq!(screen(&fixture, cx), Screen::Unrecognized);
    // L'écran appartient à l'onglet Jeux ; un onglet en revient.
    assert_eq!(screen(&fixture, cx).tab(), Tab::Games);
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Home, window, cx));
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Home));
}

#[gpui::test]
fn the_first_launch_line_opens_the_unrecognized_screen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.send(
        cx,
        FeedEvent::Live(live(1, AutostartState::Enabled, SATURDAY_EVENING)),
    );
    let home = fixture.shell.read_with(cx, |shell, _| shell.home.clone());
    let waiting = home.read_with(cx, |home, _| home.waiting_focus.clone());
    // Le lien de la barre d'onglets, puis celui de l'écran.
    let mut reached = false;
    for _ in 0..12 {
        cx.simulate_keystrokes("tab");
        if cx.update(|window, _| waiting.is_focused(window)) {
            reached = true;
            break;
        }
    }
    assert!(reached, "le focus n'a jamais atteint la ligne-lien");
    press(cx, "enter");
    assert_eq!(screen(&fixture, cx), Screen::Unrecognized);
}

#[gpui::test]
fn the_autostart_link_goes_once_the_settings_were_seen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.send(
        cx,
        FeedEvent::Live(live(0, AutostartState::DisabledByUser, SATURDAY_EVENING)),
    );
    assert!(tab_to(&fixture, cx, 8, |s| s.autostart_focus.clone()));
    press(cx, "enter");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Settings));
    // Retour à l'accueil : le lien a fait son travail.
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Home, window, cx));
    // Le focus du lien disparu ne compte plus : on repart du début.
    cx.update(|window, cx| window.blur(cx));
    assert!(!tab_to(&fixture, cx, 10, |s| s.autostart_focus.clone()));
    assert!(fixture.shell.read_with(cx, |shell, _| shell.settings_seen));
}

#[gpui::test]
fn the_home_rereads_the_base_on_data_changed(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.send(
        cx,
        FeedEvent::Live(live(0, AutostartState::Enabled, SATURDAY_EVENING)),
    );
    assert_eq!(fixture.home(cx).2, 0);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    // L'agent n'a rien dit : la minute n'a pas tourné, la base est relue à
    // `data_changed` seulement.
    fixture.send(
        cx,
        FeedEvent::Live(live(0, AutostartState::Enabled, SATURDAY_EVENING)),
    );
    assert_eq!(fixture.home(cx).2, 0);
    fixture.send(cx, FeedEvent::DataChanged);
    let (version, _, games) = fixture.home(cx);
    assert_eq!((version, games), (1, 1));
}

#[gpui::test]
fn the_home_turns_to_the_new_day_at_midnight(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, "2026-12-05T23:59:50Z");
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    fixture.send(cx, FeedEvent::DataChanged);
    let (_, today, games) = fixture.home(cx);
    assert_eq!((today.to_string(), games), ("2026-12-05".into(), 1));
    // Minuit passe : le prochain message de l'agent suffit.
    cx.update(|_, cx| cx.set_global(Clock::fixed(instant("2026-12-06T00:00:05Z"), TimeZone::UTC)));
    fixture.send(
        cx,
        FeedEvent::Live(live(0, AutostartState::Enabled, "2026-12-06T00:00:05Z")),
    );
    let (_, today, games) = fixture.home(cx);
    assert_eq!((today.to_string(), games), ("2026-12-06".into(), 0));
}

#[gpui::test]
fn losing_the_agent_rereads_the_base_and_keeps_the_last_known_programs(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.send(
        cx,
        FeedEvent::Live(live(3, AutostartState::Enabled, SATURDAY_EVENING)),
    );
    let (before, _, _) = fixture.home(cx);
    fixture.play("Astérie", "2026-12-05", 1_800_000);
    fixture.send(cx, FeedEvent::Closed(Loss::AgentGone));
    let (after, _, games) = fixture.home(cx);
    assert!(
        after > before,
        "les totaux restent amputés de la dernière mesure"
    );
    assert_eq!(games, 1);
    let feed = fixture.shell.read_with(cx, |shell, _| shell.feed.clone());
    let unrecognized = cx.update(|_, cx| {
        let clock = cx.global::<Clock>();
        feed.read(cx).now(Instant::now(), clock).unrecognized()
    });
    assert_eq!(unrecognized, 3);
}

#[gpui::test]
fn a_session_in_progress_keeps_the_screen_alive_without_a_database(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.send(cx, FeedEvent::Live(playing(SATURDAY_EVENING)));
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Home));
}

/// Un accueil laissé ouvert le dimanche soir, sans jeu et sans rien dire de
/// l'agent, voit le lundi : l'accueil se réveille à la minute, seul.
#[gpui::test]
fn an_idle_home_turns_to_the_new_week_without_any_agent_message(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, "2026-12-06T23:59:50Z");
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    fixture.send(
        cx,
        FeedEvent::Live(live(0, AutostartState::Enabled, "2026-12-06T23:59:50Z")),
    );
    fixture.send(cx, FeedEvent::DataChanged);
    let (_, today, _) = fixture.home(cx);
    assert_eq!(today.to_string(), "2026-12-06");
    assert_eq!(fixture.week_games(cx), 1);
    // Lundi 7 décembre, nouvelle semaine : l'agent n'envoie rien.
    cx.update(|_, cx| cx.set_global(Clock::fixed(instant("2026-12-07T00:05:00Z"), TimeZone::UTC)));
    cx.executor().advance_clock(Duration::from_secs(300));
    cx.run_until_parked();
    let (_, today, _) = fixture.home(cx);
    assert_eq!(today.to_string(), "2026-12-07");
    assert_eq!(fixture.week_games(cx), 0);
}

#[gpui::test]
fn a_home_without_agent_still_turns_at_midnight(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, "2026-12-06T23:59:50Z");
    fixture.send(cx, FeedEvent::Closed(Loss::AgentGone));
    cx.update(|_, cx| cx.set_global(Clock::fixed(instant("2026-12-07T00:05:00Z"), TimeZone::UTC)));
    cx.executor().advance_clock(Duration::from_secs(300));
    cx.run_until_parked();
    assert_eq!(fixture.home(cx).1.to_string(), "2026-12-07");
}

/// Les jeux que l'onglet Jeux a lus, dans l'ordre affiché.
fn games(fixture: &Fixture, cx: &mut VisualTestContext) -> Vec<String> {
    let games = fixture.shell.read_with(cx, |shell, _| shell.games.clone());
    games.read_with(cx, |games, _| games.names_for_test())
}

#[gpui::test]
fn the_games_tab_lists_every_game_and_sorts_it_both_ways(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-11-20", 3 * 3_600_000);
    fixture.play("Orbite basse", "2026-12-05", 3_600_000);
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    // La base a changé : l'agent le dit, l'onglet relit.
    fixture.send(cx, FeedEvent::DataChanged);
    assert_eq!(games(&fixture, cx), ["Astérie", "Orbite basse"]);
    // Le tri se choisit au clavier : un seul arrêt de tabulation, sur le
    // segment actif, et les flèches choisissent en déplaçant le focus.
    let [by_time, by_last] = fixture
        .shell
        .read_with(cx, |shell, cx| shell.games.read(cx).sort_focus_for_test());
    assert!(tab_to(&fixture, cx, 12, |_| by_time.clone()));
    cx.simulate_keystrokes("right");
    assert_eq!(games(&fixture, cx), ["Orbite basse", "Astérie"]);
    assert!(cx.update(|window, _| by_last.is_focused(window)));
    cx.simulate_keystrokes("right");
    assert!(cx.update(|window, _| by_last.is_focused(window)));
    // Le segment inactif n'est pas un arrêt de tabulation : avant le
    // segment actif vient le champ de recherche, et Tab en ressort.
    cx.simulate_keystrokes("shift-tab");
    assert!(search_focused(&fixture, cx));
    cx.simulate_keystrokes("tab");
    assert!(cx.update(|window, _| by_last.is_focused(window)));
    cx.simulate_keystrokes("left");
    assert_eq!(games(&fixture, cx), ["Astérie", "Orbite basse"]);
    assert!(cx.update(|window, _| by_time.is_focused(window)));
    cx.run_until_parked();
}

#[gpui::test]
fn the_games_list_opens_scrolled_to_the_top(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    for n in 0..40 {
        fixture.play(&format!("Jeu {n:02}"), "2026-12-05", 60_000 * (n + 1));
    }
    fixture.send(cx, FeedEvent::DataChanged);
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    let list = fixture
        .shell
        .read_with(cx, |shell, cx| shell.games.read(cx).list_for_test());
    let redraw = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    redraw(cx);
    list.scroll_to_item(30);
    redraw(cx);
    assert!(list.offset_y() < px(-1000.), "{:?}", list.offset_y());
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Home, window, cx));
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    redraw(cx);
    assert_eq!(list.offset_y(), px(0.));
}

fn search(fixture: &Fixture, cx: &mut VisualTestContext) -> SearchField {
    fixture
        .shell
        .read_with(cx, |shell, cx| shell.games.read(cx).search_for_test())
}

fn search_focused(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    let search = search(fixture, cx);
    cx.update(|window, cx| search.is_focused(window, cx))
}

fn search_value(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    let search = search(fixture, cx);
    cx.update(|_, cx| search.value_for_test(cx))
}

/// Le nombre de jeux écrit à côté du titre.
fn games_counted(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    fixture.shell.read_with(cx, |shell, cx| {
        shell.games.read(cx).count_label(cx.global::<I18n>())
    })
}

fn three_games(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-11-20", 3 * 3_600_000);
    fixture.play("Cœur de pierre", "2026-12-04", 2 * 3_600_000);
    fixture.play("Orbite basse", "2026-12-05", 3_600_000);
    fixture.send(cx, FeedEvent::DataChanged);
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    cx.run_until_parked();
    (fixture, cx)
}

#[gpui::test]
fn the_games_search_filters_as_you_type_and_empties_with_escape(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    assert_eq!(games_counted(&fixture, cx), "3\u{a0}jeux");
    cx.simulate_keystrokes(SEARCH_KEY);
    assert!(search_focused(&fixture, cx));
    cx.simulate_input("coeur");
    assert_eq!(games(&fixture, cx), ["Cœur de pierre"]);
    assert_eq!(games_counted(&fixture, cx), "1 sur 3\u{a0}jeux");
    // Échap vide le champ, le focus y reste.
    cx.simulate_keystrokes("escape");
    assert_eq!(search_value(&fixture, cx), "");
    assert_eq!(games(&fixture, cx).len(), 3);
    assert_eq!(games_counted(&fixture, cx), "3\u{a0}jeux");
    assert!(search_focused(&fixture, cx));
    // Le tri reste appliqué aux jeux gardés.
    cx.simulate_input("E");
    assert_eq!(
        games(&fixture, cx),
        ["Astérie", "Cœur de pierre", "Orbite basse"]
    );
    cx.run_until_parked();
}

#[gpui::test]
fn show_all_games_empties_the_search_and_returns_to_the_field(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    cx.simulate_keystrokes(SEARCH_KEY);
    cx.simulate_input("donjon");
    assert!(games(&fixture, cx).is_empty());
    assert_eq!(games_counted(&fixture, cx), "0 sur 3\u{a0}jeux");
    cx.run_until_parked();
    let show_all = fixture.shell.read_with(cx, |shell, cx| {
        shell.games.read(cx).show_all_focus_for_test()
    });
    assert!(tab_to(&fixture, cx, 4, |_| show_all.clone()));
    press(cx, "enter");
    assert_eq!(search_value(&fixture, cx), "");
    assert_eq!(games(&fixture, cx).len(), 3);
    assert!(search_focused(&fixture, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn changing_tab_clears_the_games_search(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    cx.simulate_keystrokes(SEARCH_KEY);
    cx.simulate_input("orb");
    assert_eq!(games(&fixture, cx), ["Orbite basse"]);
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Home, window, cx));
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    assert_eq!(search_value(&fixture, cx), "");
    assert_eq!(games(&fixture, cx).len(), 3);
}

#[gpui::test]
fn ctrl_f_does_nothing_outside_the_games_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Home, window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes(SEARCH_KEY);
    assert!(!search_focused(&fixture, cx));
}

#[gpui::test]
fn ctrl_f_does_nothing_with_a_single_game(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-11-20", 3_600_000);
    fixture.send(cx, FeedEvent::DataChanged);
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes(SEARCH_KEY);
    assert!(!search_focused(&fixture, cx));
}

fn row_focus(fixture: &Fixture, cx: &mut VisualTestContext, name: &str) -> FocusHandle {
    fixture.shell.read_with(cx, |shell, cx| {
        shell
            .games
            .read(cx)
            .row_focus_for_test(name)
            .expect("ligne du jeu")
    })
}

fn sheet_name(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<String> {
    fixture.shell.read_with(cx, |shell, cx| {
        shell
            .game
            .read(cx)
            .detail()
            .map(|detail| detail.name.clone())
    })
}

#[gpui::test]
fn enter_on_a_game_opens_its_sheet_under_the_games_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    let coeur = row_focus(&fixture, cx, "Cœur de pierre");
    assert!(tab_to(&fixture, cx, 12, |_| coeur.clone()));
    press(cx, "enter");
    assert!(matches!(screen(&fixture, cx), Screen::Game(..)));
    assert_eq!(screen(&fixture, cx).tab(), Tab::Games);
    assert_eq!(sheet_name(&fixture, cx).as_deref(), Some("Cœur de pierre"));
    // Le focus passe au lien « Jeux », qui ramène à la liste et à la ligne.
    let back = fixture
        .shell
        .read_with(cx, |shell, cx| shell.game.read(cx).back_focus().clone());
    assert!(cx.update(|window, _| back.is_focused(window)));
    press(cx, "enter");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Games));
    cx.run_until_parked();
    assert!(cx.update(|window, _| coeur.is_focused(window)));
}

#[gpui::test]
fn a_sheet_opened_from_history_returns_to_history(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    fixture.shell.update_in(cx, |shell, window, cx| {
        shell.select(Tab::History, window, cx)
    });
    cx.run_until_parked();
    // Samedi : la session d'Orbite basse est la seule du jour choisi.
    let bounds = cx
        .debug_bounds("history-session-0")
        .expect("session du jour");
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(matches!(
        screen(&fixture, cx),
        Screen::Game(_, Tab::History)
    ));
    // L'onglet Historique reste actif, et le lien de retour y ramène.
    assert_eq!(screen(&fixture, cx).tab(), Tab::History);
    assert_eq!(sheet_name(&fixture, cx).as_deref(), Some("Orbite basse"));
    press(cx, "enter");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::History));
    cx.run_until_parked();
    let row = fixture.shell.read_with(cx, |shell, cx| {
        shell.history.read(cx).row_focus_for_test(0).expect("ligne")
    });
    assert!(cx.update(|window, _| row.is_focused(window)));
}

#[gpui::test]
fn leaving_a_history_sheet_by_another_tab_enters_that_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    cx.simulate_keystrokes(SEARCH_KEY);
    cx.simulate_input("orb");
    fixture.shell.update_in(cx, |shell, window, cx| {
        shell.select(Tab::History, window, cx)
    });
    cx.run_until_parked();
    let bounds = cx
        .debug_bounds("history-session-0")
        .expect("session du jour");
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(matches!(
        screen(&fixture, cx),
        Screen::Game(_, Tab::History)
    ));
    // L'onglet Jeux s'ouvre comme un onglet : sans l'ancienne recherche.
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    assert_eq!(search_value(&fixture, cx), "");
    // Puis l'Historique, depuis la barre : aucune session ne prend le focus.
    fixture.shell.update_in(cx, |shell, window, cx| {
        shell.select(Tab::History, window, cx)
    });
    cx.run_until_parked();
    let row = fixture.shell.read_with(cx, |shell, cx| {
        shell.history.read(cx).row_focus_for_test(0).expect("ligne")
    });
    assert!(!cx.update(|window, _| row.is_focused(window)));
}

#[gpui::test]
fn the_games_search_survives_a_round_trip_to_a_sheet(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    cx.simulate_keystrokes(SEARCH_KEY);
    cx.simulate_input("orb");
    assert_eq!(games(&fixture, cx), ["Orbite basse"]);
    let orbite = row_focus(&fixture, cx, "Orbite basse");
    assert!(tab_to(&fixture, cx, 12, |_| orbite.clone()));
    press(cx, "enter");
    assert_eq!(sheet_name(&fixture, cx).as_deref(), Some("Orbite basse"));
    // Le lien « Jeux » et l'onglet Jeux ramènent tous deux à la recherche.
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    assert_eq!(search_value(&fixture, cx), "orb");
    assert_eq!(games(&fixture, cx), ["Orbite basse"]);
    // Changer d'onglet, lui, efface la recherche.
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Home, window, cx));
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    assert_eq!(search_value(&fixture, cx), "");
}

#[gpui::test]
fn a_game_deleted_while_its_sheet_is_shown_returns_to_the_games_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    let orbite = row_focus(&fixture, cx, "Orbite basse");
    assert!(tab_to(&fixture, cx, 12, |_| orbite.clone()));
    press(cx, "enter");
    assert!(matches!(screen(&fixture, cx), Screen::Game(..)));
    fixture
        .store
        .connection()
        .execute(
            "UPDATE game SET purge_after = 9 WHERE detected_name = 'Orbite basse'",
            [],
        )
        .unwrap();
    fixture.send(cx, FeedEvent::DataChanged);
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Games));
    assert_eq!(games(&fixture, cx), ["Astérie", "Cœur de pierre"]);
}

#[gpui::test]
fn arrows_move_between_game_rows(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    let asterie = row_focus(&fixture, cx, "Astérie");
    let coeur = row_focus(&fixture, cx, "Cœur de pierre");
    assert!(tab_to(&fixture, cx, 12, |_| asterie.clone()));
    cx.simulate_keystrokes("down");
    assert!(cx.update(|window, _| coeur.is_focused(window)));
    cx.simulate_keystrokes("up up");
    assert!(cx.update(|window, _| asterie.is_focused(window)));
    press(cx, "enter");
    assert_eq!(sheet_name(&fixture, cx).as_deref(), Some("Astérie"));
}

#[gpui::test]
fn the_search_field_leads_to_the_list_from_the_keyboard(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    let asterie = row_focus(&fixture, cx, "Astérie");
    let coeur = row_focus(&fixture, cx, "Cœur de pierre");
    // Bas : de la saisie à la première ligne gardée.
    cx.simulate_keystrokes(SEARCH_KEY);
    cx.simulate_input("er");
    assert_eq!(games(&fixture, cx), ["Astérie", "Cœur de pierre"]);
    cx.simulate_keystrokes("down");
    assert!(cx.update(|window, _| asterie.is_focused(window)));
    assert_eq!(search_value(&fixture, cx), "er");
    // Premier Échap : le champ se vide, le focus y reste ; le second rend le
    // focus à la liste.
    cx.simulate_keystrokes(SEARCH_KEY);
    cx.simulate_keystrokes("escape");
    assert_eq!(search_value(&fixture, cx), "");
    assert!(search_focused(&fixture, cx));
    cx.simulate_keystrokes("escape");
    assert!(cx.update(|window, _| asterie.is_focused(window)));
    // Entrée : la fiche du premier résultat, et le retour sur sa ligne.
    cx.simulate_keystrokes(SEARCH_KEY);
    cx.simulate_input("coeur");
    cx.simulate_keystrokes("secondary-enter");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Games));
    cx.simulate_keystrokes("enter");
    assert_eq!(sheet_name(&fixture, cx).as_deref(), Some("Cœur de pierre"));
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Games, window, cx));
    cx.run_until_parked();
    assert!(cx.update(|window, _| coeur.is_focused(window)));
}

#[gpui::test]
fn the_search_keys_do_nothing_without_a_result(cx: &mut TestAppContext) {
    let (fixture, cx) = three_games(cx);
    cx.simulate_keystrokes(SEARCH_KEY);
    cx.simulate_input("donjon");
    cx.simulate_keystrokes("down enter");
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Games));
    assert!(search_focused(&fixture, cx));
    assert_eq!(search_value(&fixture, cx), "donjon");
}

fn internet_shown(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    fixture
        .shell
        .read_with(cx, |shell, cx| shell.settings.read(cx).internet_access())
}

/// Les Réglages ouverts, le focus amené au clavier sur la bascule « Accès à
/// Internet ».
fn internet_toggle(fixture: &Fixture, cx: &mut VisualTestContext) {
    fixture.shell.update_in(cx, |shell, window, cx| {
        shell.select(Tab::Settings, window, cx)
    });
    let focus = fixture.shell.read_with(cx, |shell, cx| {
        shell.settings.read(cx).internet_focus().clone()
    });
    for _ in 0..8 {
        cx.simulate_keystrokes("tab");
        if cx.update(|window, _| focus.is_focused(window)) {
            return;
        }
    }
    panic!("Tab n'atteint pas la bascule");
}

#[gpui::test]
fn the_settings_show_internet_access_as_stored(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    internet_toggle(&fixture, cx);
    assert!(internet_shown(&fixture, cx), "actif par défaut");
    fixture.store.set_internet_access(false).unwrap();
    fixture
        .shell
        .update_in(cx, |shell, window, cx| shell.select(Tab::Home, window, cx));
    internet_toggle(&fixture, cx);
    assert!(!internet_shown(&fixture, cx));
}

#[gpui::test]
fn the_internet_toggle_asks_the_agent_from_the_keyboard(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    internet_toggle(&fixture, cx);
    press(cx, "space");
    cx.run_until_parked();
    assert!(!internet_shown(&fixture, cx));
    assert_eq!(
        *fixture.asked.lock().unwrap(),
        [Setting::InternetAccess(false).message(1)]
    );
    assert!(!fixture.store.internet_access().unwrap());
    press(cx, "enter");
    cx.run_until_parked();
    assert!(internet_shown(&fixture, cx));
    assert_eq!(fixture.asked.lock().unwrap().len(), 2);
}

/// Refusée ou sans réponse, la demande laisse la bascule à ce que dit la
/// base, et un message le dit.
fn refused_toggle(answer: Result<Outcome, String>, cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    internet_toggle(&fixture, cx);
    *fixture.answer.lock().unwrap() = answer;
    press(cx, "space");
    cx.run_until_parked();
    assert!(internet_shown(&fixture, cx), "la base dit actif");
    assert_eq!(
        message(&fixture, cx).as_deref(),
        Some("L’accès à Internet est resté actif\u{a0}: le changement n’a pas pu être enregistré.")
    );
    assert_eq!(fixture.asked.lock().unwrap().len(), 1);
}

#[gpui::test]
fn a_toggle_without_answer_comes_back_to_the_stored_value(cx: &mut TestAppContext) {
    refused_toggle(Err("agent injoignable".to_owned()), cx);
}

#[gpui::test]
fn a_refused_toggle_comes_back_to_the_stored_value(cx: &mut TestAppContext) {
    refused_toggle(Ok(Outcome::Failed(ErrorCode::Internal)), cx);
}

fn message(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<String> {
    fixture.shell.read_with(cx, |shell, cx| shell.message(cx))
}

#[gpui::test]
fn a_refused_toggle_says_internet_access_is_still_off(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.store.set_internet_access(false).unwrap();
    internet_toggle(&fixture, cx);
    *fixture.answer.lock().unwrap() = Ok(Outcome::Failed(ErrorCode::Internal));
    press(cx, "space");
    cx.run_until_parked();
    assert!(!internet_shown(&fixture, cx));
    assert_eq!(
        message(&fixture, cx).as_deref(),
        Some("L’accès à Internet est resté coupé\u{a0}: le changement n’a pas pu être enregistré.")
    );
}

/// Fenêtre active, le message part au bout de 8 secondes.
#[gpui::test]
fn the_settings_message_leaves_on_its_own(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    cx.update(|window, _| window.activate_window());
    internet_toggle(&fixture, cx);
    *fixture.answer.lock().unwrap() = Err("agent injoignable".to_owned());
    press(cx, "space");
    cx.run_until_parked();
    assert!(message(&fixture, cx).is_some());
    cx.executor()
        .advance_clock(crate::theme::motion::UNDO_DELAY);
    cx.run_until_parked();
    assert_eq!(message(&fixture, cx), None);
}

#[gpui::test]
fn a_saved_toggle_says_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    internet_toggle(&fixture, cx);
    press(cx, "space");
    cx.run_until_parked();
    assert!(!internet_shown(&fixture, cx));
    assert_eq!(message(&fixture, cx), None);
}

/// À la souris, la piste comme le bord de la cible de 44 × 32 basculent, une
/// seule fois par clic.
#[gpui::test]
fn one_click_on_the_internet_toggle_flips_it_once(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    internet_toggle(&fixture, cx);
    let track = cx.debug_bounds("settings-internet-track").unwrap();
    let target = cx.debug_bounds("settings-internet").unwrap();
    assert_eq!((target.size.width, target.size.height), (px(44.), px(32.)));
    cx.simulate_click(track.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(!internet_shown(&fixture, cx));
    assert_eq!(fixture.asked.lock().unwrap().len(), 1);
    // Le bord de la cible, hors de la piste.
    let edge = point(target.left() + px(1.), target.top() + px(1.));
    assert!(!track.contains(&edge));
    cx.simulate_click(edge, Modifiers::none());
    cx.run_until_parked();
    assert!(internet_shown(&fixture, cx));
    assert_eq!(fixture.asked.lock().unwrap().len(), 2);
}

/// Une demande sans réponse à temps peut être écrite plus tard : l'agent le
/// dit en publiant, et la bascule suit la base.
#[gpui::test]
fn a_late_write_by_the_agent_reaches_the_toggle(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    internet_toggle(&fixture, cx);
    *fixture.answer.lock().unwrap() = Err("pas de réponse de l'agent".to_owned());
    press(cx, "space");
    cx.run_until_parked();
    assert!(internet_shown(&fixture, cx));
    assert!(message(&fixture, cx).is_some());
    fixture.store.set_internet_access(false).unwrap();
    fixture.send(cx, FeedEvent::DataChanged);
    assert!(!internet_shown(&fixture, cx));
    assert_eq!(message(&fixture, cx), None, "le message ne dit plus vrai");
}

#[gpui::test]
fn the_cover_file_follows_the_data(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-12", 60_000);
    let game = fixture
        .store
        .game_for_title(
            &Title {
                name: "Astérie".into(),
                source: SourceKind::Launcher(Launcher::Steam),
                external_id: "Astérie".into(),
            },
            0,
        )
        .unwrap();
    let file = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| cx.global::<Covers>().file(game).map(Path::to_owned))
    };
    fixture.send(cx, FeedEvent::DataChanged);
    assert_eq!(file(cx), None, "pas encore de jaquette : les initiales");
    fixture
        .store
        .set_metadata(
            game,
            &MetadataOutcome {
                official_name: None,
                cover: Some(SavedCover {
                    file: "1-1000.jpg".into(),
                    tint: None,
                }),
            },
            1_000,
        )
        .unwrap();
    fixture.send(cx, FeedEvent::DataChanged);
    let covers = tdj_store::covers_dir(&fixture.dir.path().join("t.db"));
    assert_eq!(file(cx), Some(covers.join("1-1000.jpg")));
}

mod export;
mod update;
mod wipe;

fn hover(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
}

fn wait(cx: &mut VisualTestContext, by: Duration) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

/// Vendredi, seul jour joué de la semaine, partagé entre deux jeux : une
/// barre de 140 px en deux morceaux, dans la moitié droite du graphique.
fn a_day_of_two_games(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let (mut fixture, cx) = open(cx, "2026-12-05T21:36:00Z");
    fixture.play("Chroniques d'Aldéria", "2026-12-04", 9_000_000);
    fixture.play("Orbite", "2026-12-04", 6_000_000);
    fixture.send(cx, FeedEvent::DataChanged);
    (fixture, cx)
}

/// L'infobulle ouverte en arrivant sur un morceau par la valeur au-dessus de
/// la barre est tout de suite celle du morceau : aucune autre ne la remplace.
#[gpui::test]
fn a_bar_part_reached_from_above_opens_a_single_tooltip(cx: &mut TestAppContext) {
    let (_fixture, cx) = a_day_of_two_games(cx);
    let part = cx.debug_bounds("chart-part-1").unwrap();
    hover(
        cx,
        part.center() - point(px(0.), part.size.height / 2. + px(8.)),
    );
    wait(cx, motion::TOOLTIP_DELAY / 2);
    hover(cx, part.center());
    wait(cx, motion::TOOLTIP_DELAY / 2);
    let first = cx.debug_bounds("tooltip").expect("infobulle affichée");
    wait(cx, motion::TOOLTIP_DELAY);
    assert_eq!(cx.debug_bounds("tooltip"), Some(first));
}

/// D'un morceau à l'autre, l'infobulle change de texte sur place, sans
/// disparaître ni laisser voir celle du jour.
#[gpui::test]
fn the_tooltip_follows_the_pointed_bar_part_in_place(cx: &mut TestAppContext) {
    let (_fixture, cx) = a_day_of_two_games(cx);
    let below = cx.debug_bounds("chart-part-0").unwrap();
    let above = cx.debug_bounds("chart-part-1").unwrap();
    hover(cx, above.center());
    wait(cx, motion::TOOLTIP_DELAY);
    let orbite = cx.debug_bounds("tooltip").expect("infobulle affichée");

    // Entre les deux morceaux, elle reste celle d'un morceau.
    hover(cx, point(below.center().x, below.top() - px(1.)));
    let gap = cx.debug_bounds("tooltip").expect("infobulle affichée");
    assert_eq!(gap.size.height, orbite.size.height);

    hover(cx, below.center());
    let alderia = cx.debug_bounds("tooltip").expect("infobulle affichée");
    assert!(alderia.size.width > orbite.size.width);
    assert_eq!(alderia.top_right(), orbite.top_right());
    wait(cx, motion::TOOLTIP_DELAY * 2);
    assert_eq!(cx.debug_bounds("tooltip"), Some(alderia));

    // Sous la barre, le nom du jour rend le texte du jour entier.
    hover(cx, point(below.center().x, below.bottom() + px(12.)));
    let day = cx.debug_bounds("tooltip").expect("infobulle affichée");
    assert!(day.size.width > alderia.size.width);
    assert_eq!(day.top_right(), alderia.top_right());
}
