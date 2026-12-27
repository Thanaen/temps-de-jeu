use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use tdj_core::format::Lang;
use tdj_core::model::{GameId, Launcher, SessionId};
use tdj_core::platform::Weekday;
use tdj_core::protocol::CurrentSession;
use tdj_store::{DayTotal, GameDetail, GameSession};

use super::model::*;
use crate::feed::LiveNow;
use crate::i18n::I18n;

fn minutes(m: u64) -> Duration {
    Duration::from_secs(m * 60)
}

fn date(text: &str) -> Date {
    text.parse().unwrap()
}

/// Une session de `active` minutes, commencée à `start` (heure murale = UTC).
fn session(id: i64, start: &str, active: u64, is_open: bool) -> GameSession {
    let started: DateTime = start.parse().unwrap();
    let started_at: Timestamp = format!("{start}Z").parse().unwrap();
    GameSession {
        id: SessionId(id),
        started_at,
        started,
        ended: started + minutes(active),
        active: minutes(active),
        launched: minutes(active + 5),
        is_open,
        friends: Vec::new(),
    }
}

/// Une fiche dont les jours et les totaux suivent les sessions, la plus
/// récente en premier.
fn detail(sessions: Vec<GameSession>) -> GameDetail {
    let mut days: Vec<DayTotal> = Vec::new();
    for s in sessions.iter().rev() {
        match days.iter_mut().find(|d| d.date == s.started.date()) {
            Some(day) => day.active += s.active,
            None => days.push(DayTotal {
                date: s.started.date(),
                active: s.active,
            }),
        }
    }
    GameDetail {
        id: GameId(1),
        name: "Astérie".into(),
        launchers: vec![Launcher::Steam],
        active: sessions.iter().map(|s| s.active).sum(),
        launched: sessions.iter().map(|s| s.launched).sum(),
        before_tracking: Vec::new(),
        days,
        sessions,
        friends: Vec::new(),
        absorbed: Vec::new(),
        has_programs: true,
    }
}

fn live(started_at: Timestamp, active: u64, game: i64) -> LiveNow {
    LiveNow {
        current: Some(CurrentSession {
            game_id: GameId(game),
            name: "Astérie".into(),
            session_started_at: started_at.as_millisecond(),
            active_ms: minutes(active).as_millis() as i64,
        }),
        today_active_ms: 0,
        on: None,
        session_started_on: None,
        unrecognized_pending: 0,
        degraded: false,
        autostart_disabled: false,
        update_available: None,
        update_ready: false,
    }
}

#[test]
fn the_meta_line_names_the_launcher_the_first_day_and_the_last_session() {
    let i18n = I18n::new(Lang::Fr);
    let today = date("2026-12-11");
    let game = detail(vec![
        session(3, "2026-12-11T20:00", 30, false),
        session(2, "2026-11-30T20:00", 30, false),
        session(1, "2026-10-12T20:00", 30, false),
    ]);
    let view = SheetView::new(&game, None);
    assert_eq!(
        meta(&view, today, &i18n),
        [
            "Steam",
            "suivi depuis le 12\u{a0}oct.\u{a0}2026",
            "dernière session aujourd’hui"
        ]
    );
    // Une seule session : « une session, le 30 nov. ».
    let once = detail(vec![session(1, "2026-11-30T20:00", 30, false)]);
    assert_eq!(
        meta(&SheetView::new(&once, None), today, &i18n),
        ["Steam", "une session, le 30\u{a0}nov."]
    );
    // Sans session ni launcher, rien.
    let mut none = detail(Vec::new());
    none.launchers.clear();
    assert!(meta(&SheetView::new(&none, None), today, &i18n).is_empty());
}

#[test]
fn the_weeks_fill_from_the_right_and_write_the_month_once() {
    let i18n = I18n::new(Lang::Fr);
    // Jeudi 10 décembre 2026 ; première session le lundi 16 novembre.
    let game = detail(vec![
        session(3, "2026-12-09T20:00", 60, false),
        session(2, "2026-11-29T23:30", 90, false),
        session(1, "2026-11-16T20:00", 30, false),
    ]);
    let view = SheetView::new(&game, None);
    let columns = week_columns(&view, date("2026-12-10"), Weekday::Monday, &i18n);
    assert_eq!(columns.len(), WEEK_SLOTS);
    // Quatre semaines vides au début : d'avant le suivi, ni barre ni nom.
    assert!(
        columns[..4]
            .iter()
            .all(|c| c.active.is_none() && c.label.is_empty())
    );
    let labels: Vec<_> = columns[4..].iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["16\u{a0}nov.", "23", "30", "7\u{a0}déc."]);
    let active: Vec<_> = columns[4..].iter().map(|c| c.active).collect();
    // La session du dimanche 29 qui passe minuit compte pour sa semaine.
    assert_eq!(
        active,
        [
            Some(minutes(30)),
            Some(minutes(90)),
            Some(Duration::ZERO),
            Some(minutes(60))
        ]
    );
    assert!(columns[7].current && !columns[6].current);
    assert_eq!(columns[7].name, "semaine du 7 décembre");
}

#[test]
fn the_days_of_the_current_week_stop_at_today_and_at_the_first_session() {
    let i18n = I18n::new(Lang::Fr);
    let game = detail(vec![session(1, "2026-12-08T20:00", 45, false)]);
    let view = SheetView::new(&game, None);
    let columns = day_columns(&view, date("2026-12-10"), Weekday::Monday, &i18n);
    let active: Vec<_> = columns.iter().map(|c| c.active).collect();
    assert_eq!(
        active,
        [
            None,
            Some(minutes(45)),
            Some(Duration::ZERO),
            Some(Duration::ZERO),
            None,
            None,
            None
        ]
    );
    assert!(columns[3].current);
}

#[test]
fn the_session_in_progress_advances_with_the_live_state() {
    let open = session(2, "2026-12-10T20:00", 10, true);
    let game = detail(vec![
        open.clone(),
        session(1, "2026-12-09T20:00", 30, false),
    ]);
    let now = live(open.started_at, 25, 1);
    let view = SheetView::new(&game, Some(&now));
    assert_eq!(view.active(), minutes(55));
    assert_eq!(view.session_active(0), minutes(25));
    assert_eq!(view.session_active(1), minutes(30));
    assert_eq!(view.average(), Some(minutes(55) / 2));
    assert!(view.launched() >= view.active());
    let i18n = I18n::new(Lang::Fr);
    let days = day_columns(&view, date("2026-12-10"), Weekday::Monday, &i18n);
    assert_eq!(days[3].active, Some(minutes(25)));
    assert!(view.is_ongoing(0) && !view.is_ongoing(1));
    // Sans le direct (agent arrêté), une session restée ouverte n'est pas
    // « en cours ».
    assert!(!SheetView::new(&game, None).is_ongoing(0));
    // Un autre jeu en cours, ou une session pas encore écrite : rien ne bouge.
    let other = live(open.started_at, 25, 2);
    assert_eq!(SheetView::new(&game, Some(&other)).active(), minutes(40));
    let later = live(open.started_at.checked_add(minutes(1)).unwrap(), 25, 1);
    assert_eq!(SheetView::new(&game, Some(&later)).active(), minutes(40));
}

#[test]
fn a_session_is_read_without_abbreviations() {
    let i18n = I18n::new(Lang::Fr);
    let today = date("2026-12-11");
    assert_eq!(session_day_spoken(today, today, &i18n), "aujourd’hui");
    assert_eq!(
        session_day_spoken(date("2026-12-04"), today, &i18n),
        "vendredi 4\u{a0}décembre"
    );
    assert_eq!(
        session_day_spoken(date("2025-10-24"), today, &i18n),
        "vendredi 24\u{a0}octobre\u{a0}2025"
    );
}

#[test]
fn a_session_line_starts_with_its_day_capitalized() {
    let i18n = I18n::new(Lang::Fr);
    let today = date("2026-12-11");
    assert_eq!(session_day(today, today, &i18n), "Aujourd’hui");
    assert_eq!(session_day(date("2026-12-10"), today, &i18n), "Hier");
    assert_eq!(
        session_day(date("2026-12-04"), today, &i18n),
        "Ven. 4\u{a0}déc."
    );
    assert_eq!(
        session_day(date("2025-10-24"), today, &i18n),
        "Ven. 24\u{a0}oct.\u{a0}2025"
    );
}

#[test]
fn the_live_session_is_found_even_when_it_is_not_the_latest() {
    // Un jeu fusionné et le sien ouverts ensemble : le direct mesure le plus ancien.
    let newer = session(3, "2026-12-10T20:30", 5, true);
    let older = session(2, "2026-12-10T20:00", 10, true);
    let game = detail(vec![newer, older.clone()]);
    let now = live(older.started_at, 25, 1);
    let view = SheetView::new(&game, Some(&now));
    assert!(view.is_ongoing(1) && !view.is_ongoing(0));
    assert_eq!(view.session_active(1), minutes(25));
    assert_eq!(view.session_active(0), minutes(5));
    assert_eq!(view.active(), minutes(30));
}

#[test]
fn the_session_list_grows_by_pages() {
    assert_eq!(expand(5, 5), None);
    assert_eq!(expand(31, 5), Some(Expand::All(31)));
    assert_eq!(expand(31, 31), Some(Expand::Collapse));
    assert_eq!(expand(120, 5), Some(Expand::More(SESSION_PAGE)));
    assert_eq!(expand(120, 55), Some(Expand::More(SESSION_PAGE)));
    assert_eq!(expand(120, 105), Some(Expand::All(120)));
    assert_eq!(expand(120, 120), Some(Expand::Collapse));
}

mod bench;
