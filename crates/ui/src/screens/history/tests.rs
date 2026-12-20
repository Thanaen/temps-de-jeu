use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, date};
use jiff::tz::TimeZone;
use tdj_core::format::Lang;
use tdj_core::identity::Title;
use tdj_core::model::{Detection, GameId, Launcher, Precision, SessionId, SourceKind};
use tdj_core::platform::{HourCycle, Weekday};
use tdj_core::protocol::{CurrentSession, Outcome};
use tdj_core::stats::{Baseline, Compare, Period, PeriodKind, Previous};
use tdj_store::{DaySession, DayTotal, GameTotal, NewSession, OpenSession, Store};

use super::model::{HistoryView, Range, View, heat, neighbor};
use super::*;
use crate::commands::Commands;
use crate::feed::{FeedEvent, FeedHandle, LiveNow};

const MIN: Duration = Duration::from_secs(60);

fn minutes(n: u64) -> Duration {
    MIN * n as u32
}

const SATURDAY: Date = date(2026, 12, 5);

// ── Le modèle ─────────────────────────────────────────────────────────────

fn period(first: Date, last: Date, days: &[(Date, u64)]) -> HistoryPeriod {
    HistoryPeriod {
        first,
        last,
        tracking_start: Some(date(2026, 10, 12).at(10, 0, 0, 0)),
        days: days
            .iter()
            .map(|(date, m)| DayTotal {
                date: *date,
                active: minutes(*m),
            })
            .collect(),
        games: vec![GameTotal {
            id: GameId(1),
            name: "Astérie".into(),
            active: minutes(days.iter().map(|(_, m)| m).sum()),
        }],
        sessions: Vec::new(),
        previous: None,
        open: Vec::new(),
    }
}

fn december() -> HistoryPeriod {
    period(
        date(2026, 12, 1),
        date(2026, 12, 31),
        &[
            (date(2026, 12, 2), 130),
            (date(2026, 12, 4), 280),
            (SATURDAY, 125),
        ],
    )
}

fn day_session(id: i64, start: &str, active: u64, is_open: bool) -> DaySession {
    let started: DateTime = start.parse().unwrap();
    DaySession {
        id: SessionId(id),
        game: GameId(1),
        name: "Astérie".into(),
        started_at: format!("{start}Z").parse().unwrap(),
        started,
        ended: started + minutes(active),
        active: minutes(active),
        is_open,
    }
}

fn playing(started_at: Timestamp, on: Date, started_on: Date, today_minutes: u64) -> LiveNow {
    LiveNow {
        current: Some(CurrentSession {
            game_id: GameId(1),
            name: "Astérie".into(),
            session_started_at: started_at.as_millisecond(),
            active_ms: 0,
        }),
        today_active_ms: (today_minutes * 60_000) as i64,
        on: Some(on),
        session_started_on: Some(started_on),
        unrecognized_pending: 0,
        degraded: false,
        autostart_disabled: false,
        update_available: None,
    }
}

fn shown(view: &HistoryView<'_>) -> Vec<Option<u64>> {
    view.slots
        .iter()
        .map(|s| s.active.map(|a| a.as_secs() / 60))
        .collect()
}

#[test]
fn a_month_has_a_value_from_the_tracking_start_to_today_only() {
    let period = december();
    let view = HistoryView::compose(&period, None, View::Month, SATURDAY, SATURDAY);
    assert_eq!(view.total, minutes(535));
    let values = shown(&view);
    assert_eq!(values.len(), 31);
    assert_eq!(
        values[..6],
        [Some(0), Some(130), Some(0), Some(280), Some(125), None]
    );
    assert!(values[5..].iter().all(Option::is_none), "à venir : rien");
    assert!(view.slots[4].selected && view.slots[4].current);
    assert_eq!(view.selected_total, minutes(125));
    // Les jours d'avant le début du suivi n'ont pas de valeur non plus.
    let mut late = december();
    late.tracking_start = Some(date(2026, 12, 4).at(18, 0, 0, 0));
    let view = HistoryView::compose(&late, None, View::Month, SATURDAY, SATURDAY);
    assert_eq!(shown(&view)[..5], [None, None, None, Some(280), Some(125)]);
}

#[test]
fn the_shades_are_relative_to_the_biggest_day_with_a_two_hour_floor() {
    assert_eq!(heat(Duration::ZERO, minutes(280)), 0);
    assert_eq!(heat(Duration::from_secs(20), minutes(280)), 1);
    assert_eq!(heat(minutes(280), minutes(280)), 4);
    assert_eq!(heat(minutes(130), minutes(280)), 2);
    // Un petit mois : 30 min sur une échelle de 2 h, pas la teinte la plus forte.
    assert_eq!(heat(minutes(30), minutes(30)), 1);
}

#[test]
fn the_period_arrows_stop_at_the_tracking_start_and_at_the_current_period() {
    let range = Range::new(Some(date(2026, 10, 12).at(10, 0, 0, 0)), SATURDAY);
    let step = |view, day, by| neighbor(view, day, by, range, Weekday::Monday);
    // Mois en cours : rien après ; le mois d'avant garde le même jour.
    assert_eq!(step(View::Month, SATURDAY, 1), None);
    assert_eq!(step(View::Month, SATURDAY, -1), Some(date(2026, 11, 5)));
    // Le 31 devient le dernier jour d'un mois plus court, puis revient à
    // aujourd'hui au plus tard.
    assert_eq!(
        step(View::Month, date(2026, 10, 31), 1),
        Some(date(2026, 11, 30))
    );
    assert_eq!(step(View::Month, date(2026, 11, 30), 1), Some(SATURDAY));
    // Le mois du début du suivi : rien avant, et le jour d'avant le suivi
    // devient le premier jour suivi.
    assert_eq!(step(View::Month, date(2026, 10, 20), -1), None);
    assert_eq!(
        step(View::Month, date(2026, 11, 3), -1),
        Some(date(2026, 10, 12))
    );
    assert_eq!(step(View::Week, SATURDAY, -1), Some(date(2026, 11, 28)));
    assert_eq!(step(View::Week, SATURDAY, 1), None);
    assert_eq!(step(View::Year, SATURDAY, -1), None);
    // Sans session, seul aujourd'hui existe : les deux flèches sont éteintes.
    let empty = Range::new(None, SATURDAY);
    assert_eq!(
        neighbor(View::Week, SATURDAY, -1, empty, Weekday::Monday),
        None
    );
}

#[test]
fn the_session_in_progress_moves_today_its_row_and_its_game() {
    let start: Timestamp = "2026-12-05T20:00:00Z".parse().unwrap();
    let period = HistoryPeriod {
        sessions: vec![
            day_session(1, "2026-12-05T14:00:00", 65, false),
            day_session(2, "2026-12-05T20:00:00", 60, true),
        ],
        ..december()
    };
    // La base a 125 min aujourd'hui, l'agent en annonce 131.
    let live = playing(start, SATURDAY, SATURDAY, 131);
    let view = HistoryView::compose(&period, Some(&live), View::Month, SATURDAY, SATURDAY);
    assert_eq!(view.total, minutes(541));
    assert_eq!(view.slots[4].active, Some(minutes(131)));
    assert_eq!(view.selected_total, minutes(131));
    assert!(!view.rows[0].ongoing && view.rows[1].ongoing);
    assert_eq!(view.rows[1].active, minutes(66));
    // Les totaux se recoupent (DESIGN.md, règle 16).
    let rows: Duration = view.rows.iter().map(|r| r.active).sum();
    assert_eq!(rows, view.selected_total);
    assert_eq!(view.games[0].active, minutes(541));
    // Une session restée ouverte quand l'agent ne la mesure plus n'est pas
    // « en cours ».
    let view = HistoryView::compose(&period, None, View::Month, SATURDAY, SATURDAY);
    assert!(!view.rows[1].ongoing);
    assert_eq!(view.selected_total, minutes(125));
}

#[test]
fn the_gap_counts_the_session_in_progress() {
    let start: Timestamp = "2026-12-05T20:00:00Z".parse().unwrap();
    let november = Period::containing(PeriodKind::Month, date(2026, 11, 1), Weekday::Monday);
    let period = HistoryPeriod {
        previous: Some(Previous {
            baseline: Baseline {
                period: november,
                until: Some(date(2026, 11, 5).at(20, 30, 0, 0)),
            },
            total: minutes(538),
        }),
        ..december()
    };
    let alone = HistoryView::compose(&period, None, View::Month, SATURDAY, SATURDAY);
    assert_eq!(
        alone.compare.map(|g| g.compare),
        Some(Compare::Less(minutes(3)))
    );
    // L'agent annonce 6 minutes de plus que la base aujourd'hui.
    let live = playing(start, SATURDAY, SATURDAY, 131);
    let view = HistoryView::compose(&period, Some(&live), View::Month, SATURDAY, SATURDAY);
    assert_eq!(
        view.compare.map(|g| g.compare),
        Some(Compare::More(minutes(3)))
    );
    let untracked = december();
    let view = HistoryView::compose(&untracked, None, View::Month, SATURDAY, SATURDAY);
    assert_eq!(view.compare, None);
}

/// Passé minuit, la session d'hier compte pour hier (FR-054) : c'est hier
/// qui avance entre deux points de contrôle, sa ligne et son jeu avec.
#[test]
fn a_session_past_midnight_moves_its_own_day() {
    let friday = date(2026, 12, 4);
    let start: Timestamp = "2026-12-04T23:00:00Z".parse().unwrap();
    let period = HistoryPeriod {
        sessions: vec![
            day_session(1, "2026-12-04T14:00:00", 240, false),
            day_session(2, "2026-12-04T23:00:00", 40, true),
        ],
        open: vec![OpenSession {
            started_at: start,
            game: GameId(1),
            date: friday,
            active: minutes(40),
        }],
        ..december()
    };
    // Rien d'autre aujourd'hui ; la session mesure 46 min, la base en a 40.
    let mut live = playing(start, SATURDAY, friday, 0);
    live.current.as_mut().unwrap().active_ms = 46 * 60_000;
    let view = HistoryView::compose(&period, Some(&live), View::Month, friday, SATURDAY);
    assert_eq!(view.total, minutes(541));
    assert_eq!(shown(&view)[3..5], [Some(286), Some(125)]);
    assert_eq!(view.selected_total, minutes(286));
    assert!(!view.rows[0].ongoing && view.rows[1].ongoing);
    assert_eq!(view.rows[1].active, minutes(46));
    let rows: Duration = view.rows.iter().map(|r| r.active).sum();
    assert_eq!(rows, view.selected_total);
    assert_eq!(view.games[0].active, minutes(541));
    // Aujourd'hui choisi : hier avance quand même, aujourd'hui ne bouge pas.
    let today = HistoryPeriod {
        sessions: vec![day_session(3, "2026-12-05T14:00:00", 125, false)],
        ..period.clone()
    };
    let view = HistoryView::compose(&today, Some(&live), View::Month, SATURDAY, SATURDAY);
    assert_eq!(shown(&view)[3..5], [Some(286), Some(125)]);
    assert_eq!(view.selected_total, minutes(125));
    assert!(view.rows.iter().all(|r| !r.ongoing));
    // L'année : décembre avance aussi.
    let view = HistoryView::compose(&period, Some(&live), View::Year, friday, SATURDAY);
    assert_eq!(view.slots[11].active, Some(minutes(541)));
    // Un message de l'agent d'avant minuit dit la même chose.
    let late = LiveNow {
        on: Some(friday),
        ..live.clone()
    };
    let view = HistoryView::compose(&period, Some(&late), View::Month, friday, SATURDAY);
    assert_eq!(view.selected_total, minutes(286));
    // Une autre session restée ouverte (arrêt brutal) n'avance rien : la
    // base la clôt au prochain démarrage de l'agent.
    let other: Timestamp = "2026-12-04T22:00:00Z".parse().unwrap();
    let elsewhere = playing(other, SATURDAY, friday, 0);
    let view = HistoryView::compose(&period, Some(&elsewhere), View::Month, friday, SATURDAY);
    assert_eq!(view.total, minutes(535));
}

/// Un jeu ouvert depuis la veille et un autre depuis aujourd'hui : chacun
/// fait avancer son jour, sa ligne et son jeu.
#[test]
fn a_game_opened_today_moves_today_beside_a_session_past_midnight() {
    let friday = date(2026, 12, 4);
    let start: Timestamp = "2026-12-04T23:00:00Z".parse().unwrap();
    let morning: Timestamp = "2026-12-05T10:00:00Z".parse().unwrap();
    let brume = |active: u64| GameTotal {
        id: GameId(2),
        name: "Brume".into(),
        active: minutes(active),
    };
    let open = |started_at, game, date, active| OpenSession {
        started_at,
        game: GameId(game),
        date,
        active: minutes(active),
    };
    let mut today_session = day_session(3, "2026-12-05T10:00:00", 125, true);
    today_session.game = GameId(2);
    let period = HistoryPeriod {
        games: vec![
            GameTotal {
                active: minutes(410),
                ..december().games[0].clone()
            },
            brume(125),
        ],
        sessions: vec![today_session],
        open: vec![open(start, 1, friday, 40), open(morning, 2, SATURDAY, 125)],
        ..december()
    };
    // La session d'hier est la session en cours (46 min, 40 en base) ; le
    // total du jour de l'agent compte 3 min de plus que la base.
    let mut live = playing(start, SATURDAY, friday, 128);
    live.current.as_mut().unwrap().active_ms = 46 * 60_000;
    let view = HistoryView::compose(&period, Some(&live), View::Month, SATURDAY, SATURDAY);
    assert_eq!(view.total, minutes(544));
    assert_eq!(shown(&view)[3..5], [Some(286), Some(128)]);
    assert_eq!(view.selected_total, minutes(128));
    assert!(!view.rows[0].ongoing);
    assert_eq!(view.rows[0].active, minutes(128));
    let games: Vec<_> = view.games.iter().map(|g| (g.id, g.active)).collect();
    assert_eq!(
        games,
        [(GameId(1), minutes(416)), (GameId(2), minutes(128))]
    );
    let view = HistoryView::compose(&period, Some(&live), View::Year, SATURDAY, SATURDAY);
    assert_eq!(view.slots[11].active, Some(minutes(544)));
    // Deux autres sessions ouvertes aujourd'hui : le jour avance, mais on
    // ne sait pas à quel jeu compter les 3 min.
    let crowded = HistoryPeriod {
        open: vec![
            open(start, 1, friday, 40),
            open(morning, 2, SATURDAY, 100),
            open("2026-12-05T11:00:00Z".parse().unwrap(), 3, SATURDAY, 25),
        ],
        ..period.clone()
    };
    let view = HistoryView::compose(&crowded, Some(&live), View::Month, SATURDAY, SATURDAY);
    assert_eq!(view.total, minutes(544));
    assert_eq!(view.rows[0].active, minutes(125));
    let games: Vec<_> = view.games.iter().map(|g| (g.id, g.active)).collect();
    assert_eq!(
        games,
        [(GameId(1), minutes(416)), (GameId(2), minutes(125))]
    );
}

#[test]
fn a_year_has_twelve_months_measured_from_the_tracking_start() {
    let year = period(
        date(2026, 1, 1),
        date(2026, 12, 31),
        &[
            (date(2026, 10, 20), 60),
            (date(2026, 11, 2), 90),
            (SATURDAY, 30),
        ],
    );
    let view = HistoryView::compose(&year, None, View::Year, SATURDAY, SATURDAY);
    assert_eq!(
        shown(&view),
        [
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(60),
            Some(90),
            Some(30)
        ]
    );
    assert!(view.slots[11].current && !view.slots[10].current);
}

// ── L'écran ───────────────────────────────────────────────────────────────

const ENV: Env = Env {
    lang: Lang::Fr,
    first_weekday: Weekday::Monday,
    hour_cycle: HourCycle::H24,
    reduce_motion: false,
};

struct Fixture {
    history: Entity<History>,
    store: Store,
    events: async_channel::Sender<FeedEvent>,
    /// Les écrans que l'Historique a demandés.
    opened: Rc<RefCell<Vec<Screen>>>,
    _dir: tempfile::TempDir,
}

/// L'Historique sur une base vide, l'horloge arrêtée à `at` (UTC), avec une
/// session terminée à chaque `(début, minutes)`.
fn open<'a>(
    cx: &'a mut TestAppContext,
    at: &str,
    sessions: &[(&str, &str, i64)],
) -> (Fixture, &'a mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    let mut store = Store::open(&path).unwrap();
    for (name, start, minutes) in sessions {
        play(&mut store, name, start, *minutes);
    }
    let (events, inbox) = async_channel::unbounded();
    let commands = Commands::new(Arc::new(|_| Ok(Outcome::Done { undo: None })));
    cx.update(|cx| {
        crate::install(cx, ENV, inbox, Some(path), commands);
        cx.set_global(Clock::fixed(at.parse().unwrap(), TimeZone::UTC));
    });
    let (history, cx) = cx.add_window_view(|_, cx| {
        let feed = cx.global::<FeedHandle>().0.clone();
        History::new(feed, cx)
    });
    let opened = Rc::new(RefCell::new(Vec::new()));
    cx.update(|_, cx| {
        let opened = Rc::clone(&opened);
        cx.subscribe(&history, move |_, to: &Screen, _| {
            opened.borrow_mut().push(*to)
        })
        .detach();
    });
    cx.run_until_parked();
    let fixture = Fixture {
        history,
        store,
        events,
        opened,
        _dir: dir,
    };
    (fixture, cx)
}

/// Une session terminée de `minutes`, commencée à `start` (heure murale UTC).
fn play(store: &mut Store, name: &str, start: &str, minutes: i64) {
    let game = store
        .game_for_title(
            &Title {
                name: name.into(),
                source: SourceKind::Launcher(Launcher::Steam),
                external_id: name.into(),
            },
            0,
        )
        .unwrap();
    let program = store
        .find_or_create_program(name, "exe", Some(game))
        .unwrap()
        .id;
    let started: DateTime = start.parse().unwrap();
    let started_at_ms = TimeZone::UTC
        .to_timestamp(started)
        .unwrap()
        .as_millisecond();
    let id = store
        .open_session(&NewSession {
            program_id: program,
            started_at_ms,
            local_date: &started.date().to_string(),
            utc_offset_min: 0,
            detection: Detection::Catalog,
            precision: Precision::Full,
        })
        .unwrap();
    store
        .connection()
        .execute(
            "UPDATE session SET active_ms = ?2, launched_ms = ?2, ended_at = started_at + ?2,
             is_open = 0 WHERE id = ?1",
            rusqlite::params![id.0, minutes * 60_000],
        )
        .unwrap();
}

/// Ce que l'écran montre, sans l'état en direct.
#[derive(Debug, PartialEq, Eq)]
struct Shown {
    view: View,
    selected: Date,
    total: u64,
    /// Les valeurs du calendrier ou des barres, en minutes.
    slots: Vec<Option<u64>>,
    selected_total: u64,
    /// Nom et heures de chaque session du jour choisi.
    rows: Vec<(String, String, String)>,
    games: Vec<String>,
    /// L'écart avec la période d'avant, tel qu'écrit ; vide sans écart.
    compare: String,
    previous: bool,
    next: bool,
}

fn shown_screen(fixture: &Fixture, cx: &mut VisualTestContext) -> Shown {
    fixture.history.read_with(cx, |history, cx| {
        let loaded = history.loaded.as_ref().expect("lu");
        let view = HistoryView::compose(
            &loaded.period,
            None,
            history.view,
            history.selected,
            history.today,
        );
        let i18n = cx.global::<I18n>();
        let m = |d: Duration| d.as_secs() / 60;
        Shown {
            view: history.view,
            selected: history.selected,
            total: m(view.total),
            slots: view.slots.iter().map(|s| s.active.map(m)).collect(),
            selected_total: m(view.selected_total),
            rows: view
                .rows
                .iter()
                .map(|r| {
                    (
                        r.session.name.clone(),
                        i18n.clock_time(r.session.started),
                        i18n.clock_time(r.session.ended),
                    )
                })
                .collect(),
            games: view.games.iter().map(|g| g.name.clone()).collect(),
            compare: view
                .compare
                .map_or_else(String::new, |gap| i18n.compare(gap, false)),
            previous: history.neighbor(-1, cx).is_some(),
            next: history.neighbor(1, cx).is_some(),
        }
    })
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} absent de l'écran"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

const SATURDAY_EVENING: &str = "2026-12-05T21:36:00Z";

/// Tab jusqu'à `handle`, au plus huit fois : ce que fait la coquille à
/// chaque Tab.
fn tab_to(cx: &mut VisualTestContext, handle: &FocusHandle) -> bool {
    for _ in 0..8 {
        cx.update(|window, cx| window.focus_next(cx));
        if cx.update(|window, _| handle.is_focused(window)) {
            return true;
        }
    }
    false
}

fn a_few_weeks(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open(
        cx,
        SATURDAY_EVENING,
        &[
            ("Astérie", "2026-11-20T10:00:00", 50),
            ("Rouille & Braise", "2026-12-02T18:00:00", 130),
            ("Orbite basse", "2026-12-04T21:30:00", 88),
            ("Astérie", "2026-12-04T14:10:00", 112),
            ("Astérie", "2026-12-05T15:00:00", 125),
        ],
    )
}

#[gpui::test]
fn the_history_opens_on_this_month_with_today_chosen(cx: &mut TestAppContext) {
    let (fixture, cx) = a_few_weeks(cx);
    let shown = shown_screen(&fixture, cx);
    assert_eq!((shown.view, shown.selected), (View::Month, SATURDAY));
    assert_eq!(shown.total, 130 + 88 + 112 + 125);
    assert_eq!(
        shown.slots[..6],
        [Some(0), Some(130), Some(0), Some(200), Some(125), None]
    );
    assert_eq!(shown.selected_total, 125);
    assert_eq!(shown.rows.len(), 1);
    // Mois en cours : rien après ; le suivi a commencé en novembre.
    assert!(shown.previous && !shown.next);
    // Les jours à venir ne se cliquent pas : ils n'ont que leur numéro.
    click(cx, "history-day-20");
    assert_eq!(shown_screen(&fixture, cx).selected, SATURDAY);
}

#[gpui::test]
fn clicking_a_day_lists_its_sessions_in_the_order_they_started(cx: &mut TestAppContext) {
    let (fixture, cx) = a_few_weeks(cx);
    click(cx, "history-day-4");
    let shown = shown_screen(&fixture, cx);
    assert_eq!(shown.selected, date(2026, 12, 4));
    assert_eq!(shown.selected_total, 200);
    assert_eq!(
        shown.rows,
        [
            ("Astérie".into(), "14:10".into(), "16:02".into()),
            ("Orbite basse".into(), "21:30".into(), "22:58".into()),
        ]
    );
    // Une ligne ouvre la fiche du jeu.
    click(cx, "history-session-1");
    let orbite = fixture
        .store
        .connection()
        .query_row(
            "SELECT id FROM game WHERE detected_name = 'Orbite basse'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        *fixture.opened.borrow(),
        [Screen::Game(GameId(orbite), Tab::History)]
    );
}

#[gpui::test]
fn a_session_past_midnight_counts_on_the_day_it_started(cx: &mut TestAppContext) {
    let (fixture, cx) = open(
        cx,
        SATURDAY_EVENING,
        &[("Astérie", "2026-12-03T23:00:00", 150)],
    );
    let shown = shown_screen(&fixture, cx);
    assert_eq!(shown.slots[2..4], [Some(150), Some(0)]);
    click(cx, "history-day-3");
    let shown = shown_screen(&fixture, cx);
    assert_eq!(
        shown.rows,
        [("Astérie".into(), "23:00".into(), "01:30".into())]
    );
    click(cx, "history-day-4");
    assert!(shown_screen(&fixture, cx).rows.is_empty());
}

#[gpui::test]
fn the_period_arrows_move_by_one_month_and_stop_at_both_ends(cx: &mut TestAppContext) {
    let (fixture, cx) = a_few_weeks(cx);
    // Mois en cours : la flèche suivante ne fait rien.
    click(cx, "history-next");
    assert_eq!(shown_screen(&fixture, cx).selected, SATURDAY);
    click(cx, "history-previous");
    // Le 5 novembre est d'avant le suivi : le premier jour suivi le remplace.
    let november = shown_screen(&fixture, cx);
    assert_eq!(november.selected, date(2026, 11, 20));
    assert_eq!((november.total, november.selected_total), (50, 50));
    // Le mois du début du suivi : rien avant le 20, pas de flèche avant.
    assert_eq!(november.slots[18..21], [None, Some(50), Some(0)]);
    assert!(!november.previous && november.next);
    click(cx, "history-previous");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 11, 20));
    // Le 20 décembre est à venir : aujourd'hui le remplace.
    click(cx, "history-next");
    assert_eq!(shown_screen(&fixture, cx).selected, SATURDAY);
}

#[gpui::test]
fn switching_view_keeps_the_day_and_shows_bars_or_top_games(cx: &mut TestAppContext) {
    let (fixture, cx) = a_few_weeks(cx);
    click(cx, "history-day-4");
    // Au clavier : Tab jusqu'au segment actif (Mois), puis les flèches.
    let month = fixture
        .history
        .read_with(cx, |history, _| history.view_focus[1].clone());
    assert!(tab_to(cx, &month), "le segmenté se rejoint au clavier");
    cx.simulate_keystrokes("left");
    let week = shown_screen(&fixture, cx);
    assert_eq!((week.view, week.selected), (View::Week, date(2026, 12, 4)));
    assert_eq!(
        week.slots,
        [
            Some(0),
            Some(0),
            Some(130),
            Some(0),
            Some(200),
            Some(125),
            None
        ]
    );
    assert_eq!(week.rows.len(), 2);
    // Une barre se choisit d'un clic, puis aux flèches.
    click(cx, "history-week-chart-2");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 12, 2));
    cx.simulate_keystrokes("right");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 12, 3));
    let week_focus = fixture
        .history
        .read_with(cx, |history, _| history.view_focus[0].clone());
    cx.update(|window, cx| window.focus(&week_focus, cx));
    cx.simulate_keystrokes("right right");
    let year = shown_screen(&fixture, cx);
    assert_eq!((year.view, year.selected), (View::Year, date(2026, 12, 3)));
    assert_eq!(year.slots.len(), 12);
    assert_eq!(year.slots[10..], [Some(50), Some(455)]);
    assert_eq!(year.games, ["Astérie", "Rouille & Braise", "Orbite basse"]);
}

#[gpui::test]
fn the_calendar_follows_the_arrow_keys(cx: &mut TestAppContext) {
    let (fixture, cx) = a_few_weeks(cx);
    let focus = |cx: &mut VisualTestContext, day: usize| {
        fixture
            .history
            .read_with(cx, |history, _| history.day_focus[day - 1].clone())
    };
    let today = focus(cx, 5);
    assert!(
        tab_to(cx, &today),
        "le jour affiché est un arrêt de tabulation"
    );
    cx.simulate_keystrokes("left");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 12, 4));
    let fourth = focus(cx, 4);
    assert!(
        cx.update(|window, _| fourth.is_focused(window)),
        "le focus suit"
    );
    // Un jour à venir ne se choisit pas, ni un jour d'un autre mois.
    cx.simulate_keystrokes("down");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 12, 4));
    cx.simulate_keystrokes("up");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 12, 4));
    // En novembre, haut et bas passent d'une semaine à l'autre, jusqu'au
    // début du suivi.
    click(cx, "history-previous");
    let twentieth = focus(cx, 20);
    assert!(tab_to(cx, &twentieth));
    cx.simulate_keystrokes("down");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 11, 27));
    cx.simulate_keystrokes("up up");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 11, 20));
}

#[gpui::test]
fn an_empty_base_shows_the_same_screen_at_zero(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING, &[]);
    let shown = shown_screen(&fixture, cx);
    assert_eq!((shown.total, shown.selected_total), (0, 0));
    // Seul aujourd'hui existe, à zéro.
    assert_eq!(shown.slots.iter().flatten().count(), 1);
    assert_eq!(shown.slots[4], Some(0));
    assert!(shown.rows.is_empty() && !shown.previous && !shown.next);
    assert!(cx.debug_bounds("history-session-0").is_none());
    fixture
        .history
        .update(cx, |history, cx| history.show(View::Year, cx));
    assert!(shown_screen(&fixture, cx).games.is_empty());
}

#[gpui::test]
fn a_year_shows_five_games_then_unfolds_the_others(cx: &mut TestAppContext) {
    let names = ["A", "B", "C", "D", "E", "F", "G"];
    let sessions: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(n, name)| (*name, "2026-11-20T18:00:00", 70 - n as i64))
        .collect();
    let (fixture, cx) = open(cx, SATURDAY_EVENING, &sessions);
    fixture
        .history
        .update(cx, |history, cx| history.show(View::Year, cx));
    cx.run_until_parked();
    assert_eq!(shown_screen(&fixture, cx).games.len(), 7);
    assert!(cx.debug_bounds("rank-4").is_some());
    assert!(cx.debug_bounds("rank-5").is_none());
    let expander = |fixture: &Fixture, cx: &mut VisualTestContext| {
        fixture.history.read_with(cx, |history, cx| {
            let i18n = cx.global::<I18n>();
            (history.expanded, i18n.count_in_year(2, 2026))
        })
    };
    assert_eq!(
        expander(&fixture, cx),
        (false, "et 2 autres jeux en 2026".into())
    );
    click(cx, "history-expander");
    assert!(expander(&fixture, cx).0);
    assert!(cx.debug_bounds("rank-6").is_some());
    // Une autre période replie la liste.
    fixture
        .history
        .update(cx, |history, cx| history.show(View::Month, cx));
    assert!(!expander(&fixture, cx).0);
}

#[gpui::test]
fn a_new_session_is_read_on_data_changed(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING, &[]);
    play(&mut fixture.store, "Astérie", "2026-12-05T18:00:00", 40);
    fixture.events.try_send(FeedEvent::DataChanged).unwrap();
    cx.run_until_parked();
    let shown = shown_screen(&fixture, cx);
    assert_eq!((shown.total, shown.rows.len()), (40, 1));
}

/// Remplace les espaces insécables par `~` pour que les attentes les montrent.
fn visible(text: &str) -> String {
    text.replace(tdj_core::format::NBSP, "~")
}

#[gpui::test]
fn each_period_is_compared_with_the_one_before(cx: &mut TestAppContext) {
    let (fixture, cx) = open(
        cx,
        SATURDAY_EVENING,
        &[
            ("Astérie", "2026-10-01T10:00:00", 30),
            // De 20 h à 22 h le 5 novembre : à 21 h 36, 96 minutes comptent.
            ("Astérie", "2026-11-05T20:00:00", 120),
            ("Astérie", "2026-11-20T10:00:00", 50),
            ("Astérie", "2026-12-05T15:00:00", 125),
        ],
    );
    let december = shown_screen(&fixture, cx);
    assert_eq!(december.total, 125);
    assert_eq!(
        visible(&december.compare),
        "29~min~de plus qu’en novembre à ce stade"
    );
    assert!(
        cx.debug_bounds("history-compare").is_some(),
        "la ligne est dessinée"
    );
    // Le mois fini se compare à tout octobre.
    click(cx, "history-previous");
    let november = shown_screen(&fixture, cx);
    assert_eq!(november.total, 170);
    assert_eq!(visible(&november.compare), "2~h~20~de plus qu’en octobre");
    // La semaine du 2 novembre, finie : celle d'avant n'a rien.
    fixture
        .history
        .update(cx, |history, cx| history.show(View::Week, cx));
    let week = shown_screen(&fixture, cx);
    assert_eq!(
        visible(&week.compare),
        "2~h~00~de plus que la semaine précédente"
    );
    // 2025 n'a pas été suivie : pas d'écart, la place reste.
    fixture
        .history
        .update(cx, |history, cx| history.show(View::Year, cx));
    assert_eq!(shown_screen(&fixture, cx).compare, "");
    assert!(cx.debug_bounds("history-compare").is_none());
}

#[gpui::test]
fn the_current_period_is_compared_again_each_minute(cx: &mut TestAppContext) {
    let (fixture, cx) = open(
        cx,
        SATURDAY_EVENING,
        &[
            ("Astérie", "2026-11-01T10:00:00", 29),
            ("Astérie", "2026-11-05T20:00:00", 120),
            ("Astérie", "2026-12-05T15:00:00", 125),
        ],
    );
    // À 21 h 36 : 29 + 96 minutes en novembre à ce stade, autant qu'en
    // décembre.
    assert_eq!(
        visible(&shown_screen(&fixture, cx).compare),
        "Autant qu’en novembre à ce stade"
    );
    cx.update(|_, cx| {
        cx.set_global(Clock::fixed(
            "2026-12-05T21:50:00Z".parse().unwrap(),
            TimeZone::UTC,
        ));
    });
    fixture
        .history
        .update(cx, |history, cx| history.refresh(cx));
    // À 21 h 50 : 29 + 110 minutes.
    assert_eq!(
        visible(&shown_screen(&fixture, cx).compare),
        "14~min~de moins qu’en novembre à ce stade"
    );
}

#[gpui::test]
fn a_period_that_ends_is_compared_with_the_whole_one_before(cx: &mut TestAppContext) {
    let (fixture, cx) = open(
        cx,
        "2026-12-31T23:59:00Z",
        &[
            ("Astérie", "2026-11-01T10:00:00", 29),
            // De 23 h à 0 h 36 : à 23 h 59, 59 minutes comptent.
            ("Astérie", "2026-11-30T23:00:00", 96),
            ("Astérie", "2026-12-15T15:00:00", 125),
        ],
    );
    click(cx, "history-day-15");
    // Le 31 à 23 h 59 : novembre jusqu'au 30 à 23 h 59, 29 + 59 minutes.
    assert_eq!(
        visible(&shown_screen(&fixture, cx).compare),
        "37~min~de plus qu’en novembre à ce stade"
    );
    cx.update(|_, cx| {
        cx.set_global(Clock::fixed(
            "2027-01-01T00:00:00Z".parse().unwrap(),
            TimeZone::UTC,
        ));
    });
    fixture.history.update(cx, |history, cx| {
        assert!(history.refresh(cx), "minuit relit décembre, devenu fini");
    });
    let december = shown_screen(&fixture, cx);
    assert_eq!(december.selected, date(2026, 12, 15));
    // Tout novembre : 29 + 96 minutes.
    assert_eq!(visible(&december.compare), "Autant qu’en novembre");
}

/// Un samedi chargé : vingt sessions, plus qu'il n'en tient à la hauteur
/// minimale de la fenêtre, après une soirée de vendredi.
fn a_busy_saturday(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let starts: Vec<String> = (0..20)
        .map(|n| format!("2026-12-05T{:02}:{:02}:00", n / 2, (n % 2) * 30))
        .collect();
    let mut sessions: Vec<_> = starts
        .iter()
        .map(|start| ("Astérie", start.as_str(), 20))
        .collect();
    sessions.push(("Orbite basse", "2026-12-04T21:30:00", 88));
    let (fixture, cx) = open(cx, SATURDAY_EVENING, &sessions);
    cx.simulate_resize(gpui::size(gpui::px(820.), gpui::px(660.)));
    cx.run_until_parked();
    (fixture, cx)
}

fn scroll_list(cx: &mut VisualTestContext) {
    let list = cx
        .debug_bounds("history-session-0")
        .expect("la liste est à l'écran");
    cx.simulate_event(gpui::ScrollEvent {
        position: list.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-300.))),
        ..Default::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn only_the_session_list_scrolls(cx: &mut TestAppContext) {
    let (fixture, cx) = a_busy_saturday(cx);
    let day = cx.debug_bounds("history-day-1").unwrap();
    let first = cx.debug_bounds("history-session-0").unwrap();
    scroll_list(cx);
    let offset = fixture
        .history
        .read_with(cx, |history, _| history.scroll_y());
    assert!(offset < gpui::px(0.), "la liste n'a pas défilé");
    // Le calendrier n'a pas bougé ; la première session est montée.
    assert_eq!(cx.debug_bounds("history-day-1").unwrap(), day);
    let moved = cx.debug_bounds("history-session-0").unwrap();
    assert_eq!(moved.origin.y, first.origin.y + offset);
}

#[gpui::test]
fn choosing_another_day_brings_the_list_back_to_the_top(cx: &mut TestAppContext) {
    let (fixture, cx) = a_busy_saturday(cx);
    scroll_list(cx);
    let offset = |cx: &mut VisualTestContext| {
        fixture
            .history
            .read_with(cx, |history, _| history.scroll_y())
    };
    assert!(offset(cx) < gpui::px(0.));
    click(cx, "history-day-4");
    assert_eq!(shown_screen(&fixture, cx).selected, date(2026, 12, 4));
    assert_eq!(offset(cx), gpui::px(0.));
}

#[gpui::test]
fn the_week_bars_leave_the_list_where_the_calendar_left_it(cx: &mut TestAppContext) {
    let (fixture, cx) = a_busy_saturday(cx);
    let month = cx.debug_bounds("history-session-0").unwrap();
    fixture
        .history
        .update(cx, |history, cx| history.show(View::Week, cx));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("history-session-0").unwrap(), month);
}

/// L'année dépliée dépasse la fenêtre : Tab jusqu'au bouton « Réduire »
/// fait défiler la liste pour le montrer.
#[gpui::test]
fn tab_to_the_year_expander_brings_it_into_view(cx: &mut TestAppContext) {
    // Les noms vivent dans le premier vecteur, que le second emprunte.
    let sessions: Vec<(String, i64)> = (0..30)
        .map(|n| (format!("Jeu {n:02}"), 90 - n as i64))
        .collect();
    let sessions: Vec<_> = sessions
        .iter()
        .map(|(name, minutes)| (name.as_str(), "2026-11-20T18:00:00", *minutes))
        .collect();
    let (fixture, cx) = open(cx, SATURDAY_EVENING, &sessions);
    cx.simulate_resize(gpui::size(gpui::px(820.), gpui::px(660.)));
    fixture
        .history
        .update(cx, |history, cx| history.show(View::Year, cx));
    cx.run_until_parked();
    click(cx, "history-expander");
    let window = cx.update(|window, _| window.viewport_size());
    let below = |cx: &mut VisualTestContext| {
        cx.debug_bounds("history-expander").unwrap().bottom() > window.height
    };
    assert!(below(cx), "déplier à la souris ne fait pas défiler");
    let expander = fixture
        .history
        .read_with(cx, |history, _| history.expander_focus.clone());
    // Le clic a donné le focus au bouton : on le lui retire pour que Tab l'y
    // ramène.
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert!(tab_to(cx, &expander));
    cx.run_until_parked();
    assert!(!below(cx), "le bouton est revenu à l'écran");
}
