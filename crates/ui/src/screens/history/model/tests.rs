use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, date};
use tdj_core::model::{GameId, SessionId};
use tdj_core::platform::Weekday;
use tdj_core::protocol::CurrentSession;
use tdj_core::stats::{Baseline, Compare, Period, PeriodKind, Previous};
use tdj_store::{DaySession, DayTotal, GameTotal, OpenSession};

use super::*;
use crate::feed::LiveNow;

const MIN: Duration = Duration::from_secs(60);

fn minutes(n: u64) -> Duration {
    MIN * n as u32
}

const SATURDAY: Date = date(2026, 12, 5);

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
        friends: Vec::new(),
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
        update_ready: false,
    }
}

fn open(started_at: Timestamp, game: i64, name: &str, date: Date, active: u64) -> OpenSession {
    OpenSession {
        started_at,
        game: GameId(game),
        name: name.into(),
        date,
        active: minutes(active),
    }
}

fn total(id: i64, name: &str, active: u64) -> GameTotal {
    GameTotal {
        id: GameId(id),
        name: name.into(),
        active: minutes(active),
    }
}

const FRIDAY: Date = date(2026, 12, 4);

/// Vendredi 23 h : le début d'Astérie dans `two_games_open`.
fn friday_night() -> Timestamp {
    "2026-12-04T23:00:00Z".parse().unwrap()
}

/// Samedi 10 h : le début de Brume dans `two_games_open`.
fn saturday_morning() -> Timestamp {
    "2026-12-05T10:00:00Z".parse().unwrap()
}

/// Astérie ouvert depuis vendredi 23 h (40 min en base), Brume depuis
/// samedi 10 h (125 min en base : tout le temps de samedi).
fn two_games_open() -> HistoryPeriod {
    HistoryPeriod {
        games: vec![total(1, "Astérie", 410), total(2, "Brume", 125)],
        sessions: vec![DaySession {
            game: GameId(2),
            name: "Brume".into(),
            ..day_session(3, "2026-12-05T10:00:00", 125, true)
        }],
        open: vec![
            open(friday_night(), 1, "Astérie", FRIDAY, 40),
            open(saturday_morning(), 2, "Brume", SATURDAY, 125),
        ],
        ..december()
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
            name: "Astérie".into(),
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
    // Sans session en cours, le direct n'ajoute rien : le total du jour de
    // l'agent est alors celui de sa base.
    let idle = LiveNow {
        current: None,
        today_active_ms: 140 * 60_000,
        ..live.clone()
    };
    let view = HistoryView::compose(&period, Some(&idle), View::Month, SATURDAY, SATURDAY);
    assert_eq!(view.total, minutes(535));
}

/// Un jeu ouvert depuis la veille et un autre depuis aujourd'hui : chacun
/// fait avancer son jour, sa ligne et son jeu.
#[test]
fn a_game_opened_today_moves_today_beside_a_session_past_midnight() {
    let (friday, start, morning) = (FRIDAY, friday_night(), saturday_morning());
    let period = two_games_open();
    // La session d'hier est la session en cours (46 min, 40 en base) ; le
    // total du jour de l'agent compte 3 min de plus que la base. 535 en base
    // + 6 hier + 3 aujourd'hui.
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
    // Le jeu d'aujourd'hui, ouvert depuis moins d'un point de contrôle, n'a
    // encore rien en base : il entre dans la liste.
    let fresh = HistoryPeriod {
        days: vec![DayTotal {
            date: friday,
            active: minutes(280),
        }],
        games: vec![total(1, "Astérie", 410)],
        open: vec![
            open(start, 1, "Astérie", friday, 40),
            open(morning, 2, "Brume", SATURDAY, 0),
        ],
        ..december()
    };
    let mut live = playing(start, SATURDAY, friday, 3);
    live.current.as_mut().unwrap().active_ms = 46 * 60_000;
    let view = HistoryView::compose(&fresh, Some(&live), View::Month, SATURDAY, SATURDAY);
    let games: Vec<_> = view
        .games
        .iter()
        .map(|g| (g.name.as_str(), g.active))
        .collect();
    assert_eq!(games, [("Astérie", minutes(416)), ("Brume", minutes(3))]);
    // Deux autres sessions ouvertes aujourd'hui : le jour avance, mais on
    // ne sait pas à quel jeu compter les 3 min.
    let mut live = playing(start, SATURDAY, friday, 128);
    live.current.as_mut().unwrap().active_ms = 46 * 60_000;
    let crowded = HistoryPeriod {
        open: vec![
            open(start, 1, "Astérie", friday, 40),
            open(morning, 2, "Brume", SATURDAY, 100),
            open(
                "2026-12-05T11:00:00Z".parse().unwrap(),
                3,
                "Corail",
                SATURDAY,
                25,
            ),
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

/// Après un changement de fuseau, l'interface ne date plus une session comme
/// la base. Le jour de la base décide, comme pour le total de l'agent.
#[test]
fn the_day_a_session_started_is_the_stored_one() {
    let (friday, start, morning) = (FRIDAY, friday_night(), saturday_morning());
    let period = two_games_open();
    // La session d'hier, que l'interface croit d'aujourd'hui : les 3 min
    // d'aujourd'hui vont à Brume, les 6 d'hier à Astérie.
    let mut live = playing(start, SATURDAY, SATURDAY, 128);
    live.current.as_mut().unwrap().active_ms = 46 * 60_000;
    let view = HistoryView::compose(&period, Some(&live), View::Month, SATURDAY, SATURDAY);
    assert_eq!(view.total, minutes(544));
    assert_eq!(shown(&view)[3..5], [Some(286), Some(128)]);
    assert_eq!(view.rows[0].active, minutes(128));
    let games: Vec<_> = view.games.iter().map(|g| (g.id, g.active)).collect();
    assert_eq!(
        games,
        [(GameId(1), minutes(416)), (GameId(2), minutes(128))]
    );
    // La session d'aujourd'hui, que l'interface croit d'hier : sa ligne et
    // son jeu avancent avec le jour.
    let mut live = playing(morning, SATURDAY, friday, 128);
    let current = live.current.as_mut().unwrap();
    current.game_id = GameId(2);
    current.name = "Brume".into();
    current.active_ms = 128 * 60_000;
    let view = HistoryView::compose(&period, Some(&live), View::Month, SATURDAY, SATURDAY);
    assert_eq!(view.total, minutes(538));
    assert!(view.rows[0].ongoing);
    assert_eq!(view.rows[0].active, minutes(128));
    let games: Vec<_> = view.games.iter().map(|g| (g.id, g.active)).collect();
    assert_eq!(
        games,
        [(GameId(1), minutes(410)), (GameId(2), minutes(128))]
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
