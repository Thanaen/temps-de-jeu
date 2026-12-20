use std::time::Duration;

use jiff::civil::{Date, DateTime, date};
use tdj_core::platform::Weekday;
use tdj_core::week::Week;

use super::*;

use crate::test_history::*;

/// La semaine du 23 novembre, arrêtée à `until`.
fn previous_week(until: Option<DateTime>) -> Baseline {
    Baseline {
        period: Period::week(this_week().weeks_before(1)),
        until,
    }
}

impl History {
    fn days(&self, week: Week) -> Vec<(String, u64)> {
        self.read
            .daily_totals(week.first(), week.last())
            .unwrap()
            .into_iter()
            .map(|d| (d.date.to_string(), half_hours(d.active)))
            .collect()
    }

    fn week_games(&self) -> Vec<GameTotal> {
        let week = this_week();
        self.read.game_totals(week.first(), week.last()).unwrap()
    }

    fn day_total(&self, day: Date) -> Option<Duration> {
        let week = Week::containing(day, Weekday::Monday);
        let days = self.read.daily_totals(week.first(), week.last()).unwrap();
        days.into_iter().find(|d| d.date == day).map(|d| d.active)
    }
}

#[test]
fn days_sum_the_active_time_of_their_sessions() {
    let history = history();
    // Demi-heures : 1 h le lundi, 30 min le jeudi, 3 h le vendredi.
    assert_eq!(
        history.days(this_week()),
        [
            ("2026-11-30".to_owned(), 2),
            ("2026-12-03".to_owned(), 1),
            ("2026-12-04".to_owned(), 6),
        ]
    );
    assert_eq!(history.day_total(date(2026, 12, 3)), Some(hours(1) / 2));
    assert_eq!(history.day_total(date(2026, 12, 5)), None);
}

#[test]
fn games_are_ranked_by_time_then_name() {
    let history = history();
    let week = history.week_games();
    let names: Vec<_> = week
        .iter()
        .map(|g| (g.name.as_str(), half_hours(g.active)))
        .collect();
    assert_eq!(
        names,
        [("Astérie", 6), ("Orbite basse", 2), ("Prototype Lumen", 1)]
    );
    assert_eq!(week[0].id, history.asterie);
    // La somme de la liste est le total des jours (DESIGN.md, règle 16).
    let by_game: Duration = week.iter().map(|g| g.active).sum();
    let by_day: Duration = history
        .read
        .daily_totals(this_week().first(), this_week().last())
        .unwrap()
        .iter()
        .map(|d| d.active)
        .sum();
    assert_eq!(by_game, by_day);
    // Deux jeux à égalité se rangent par nom.
    history.play(history.orbite, "2026-12-01", -4 * 24 * HOUR, 0, HOUR);
    history.play(history.asterie, "2026-12-02", -3 * 24 * HOUR, 0, 0);
    let names: Vec<_> = history.week_games().into_iter().map(|g| g.name).collect();
    assert_eq!(names, ["Astérie", "Orbite basse", "Prototype Lumen"]);
}

#[test]
fn a_merged_game_counts_for_its_target() {
    let history = history();
    history.sql(
        "UPDATE game SET merged_into = ?2 WHERE id = ?1",
        [history.prototype.0, history.asterie.0],
    );
    let week = history.week_games();
    assert_eq!(week.len(), 2);
    assert_eq!(
        (week[0].id, week[0].active),
        (history.asterie, hours(3) + hours(1) / 2)
    );
    // Séparé : il retrouve ses sessions (FR-025).
    history.sql(
        "UPDATE game SET merged_into = NULL WHERE id = ?1",
        [history.prototype.0],
    );
    assert_eq!(history.week_games().len(), 3);
}

#[test]
fn what_is_being_erased_or_unrecognized_is_not_counted() {
    let history = history();
    let unknown = history
        .store
        .find_or_create_program("u", "u", None)
        .unwrap()
        .id;
    history.session(unknown, "2026-12-04", SATURDAY - HOUR, 0, 5 * HOUR);
    let friday = date(2026, 12, 4);
    assert_eq!(history.day_total(friday), Some(hours(3)));
    history.sql(
        "UPDATE game SET purge_after = 9 WHERE id = ?1",
        [history.orbite.0],
    );
    assert_eq!(history.day_total(friday), Some(hours(2)));
    history.sql(
        "UPDATE session SET purge_after = 9 WHERE local_date = '2026-12-04'",
        [],
    );
    assert_eq!(history.day_total(friday), None);
    // Un jeu fusionné dans un jeu en cours d'effacement n'est plus compté.
    history.sql(
        "UPDATE game SET merged_into = ?2 WHERE id = ?1",
        [history.prototype.0, history.orbite.0],
    );
    let thursday = date(2026, 12, 3);
    assert!(
        history
            .read
            .game_totals(thursday, thursday)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_session_over_midnight_belongs_to_the_day_it_started() {
    let history = history();
    // Commencée le 1er décembre à 23 h 30 (UTC+1), 2 h de jeu.
    history.play(
        history.orbite,
        "2026-12-01",
        -4 * 24 * HOUR + 22 * HOUR + HOUR / 2,
        60,
        2 * HOUR,
    );
    assert_eq!(history.day_total(date(2026, 12, 1)), Some(hours(2)));
    assert_eq!(history.day_total(date(2026, 12, 2)), None);
}

/// Vendredi 27 novembre à minuit, en UTC : le jour de coupure de la semaine
/// d'avant quand on est le vendredi 4 décembre.
const FRIDAY_27: i64 = SATURDAY - 8 * 24 * HOUR;

fn friday_27(hour: i64) -> i64 {
    FRIDAY_27 - SATURDAY + hour * HOUR
}

fn friday_evening() -> DateTime {
    date(2026, 12, 4).at(20, 30, 0, 0)
}

/// Le suivi commence plus tôt, le dimanche 22 novembre : la semaine
/// d'avant (du lundi 23) est suivie en entier, sans que son temps change.
fn tracked_since_sunday_22(history: &History) {
    history.play(
        history.orbite,
        "2026-11-22",
        -13 * 24 * HOUR + 10 * HOUR,
        0,
        HOUR,
    );
}

#[test]
fn the_same_stage_of_the_previous_week_stops_at_the_same_day_and_hour() {
    let history = history();
    // « À ce stade » : vendredi 4 décembre à 20 h 30, donc, une semaine
    // plus tôt, le vendredi 27 novembre à 20 h 30. La semaine d'avant a
    // déjà le mardi 24 à 22 h (3 h) et le samedi 28 à 9 h (1 h).
    history.play(history.asterie, "2026-11-27", friday_27(19), 0, HOUR);
    history.play(history.asterie, "2026-11-27", friday_27(22), 0, 4 * HOUR);
    let stage = |until: DateTime| {
        history
            .read
            .baseline_total(previous_week(Some(until)))
            .unwrap()
    };
    let cutoff = date(2026, 11, 27).at(20, 30, 0, 0);
    // Le mardi (3 h) et le vendredi de 19 h à 20 h (1 h) ; ni le soir, ni samedi.
    assert_eq!(stage(cutoff), hours(4));
    assert_eq!(stage(date(2026, 11, 29).at(0, 0, 0, 0)), hours(9));
    // Le décalage local compte : la même session, vue en UTC+2, a
    // commencé deux heures plus tard sur l'horloge murale.
    history.sql(
        "UPDATE session SET utc_offset_min = 120 WHERE local_date = '2026-11-24'",
        [],
    );
    assert_eq!(stage(cutoff), hours(4));
    history.sql(
        "UPDATE session SET utc_offset_min = 120 WHERE local_date = '2026-11-27'",
        [],
    );
    // 19 h devient 21 h : après 20 h 30, la session du soir sort du compte.
    assert_eq!(stage(cutoff), hours(3));
}

#[test]
fn a_session_in_progress_at_the_cutoff_counts_only_up_to_it() {
    let history = history();
    tracked_since_sunday_22(&history);
    // Commencée à 20 h le vendredi 27, 2 h de jeu : à 20 h 30, 30 min seulement.
    history.play(history.asterie, "2026-11-27", friday_27(20), 0, 2 * HOUR);
    let stats = history
        .read
        .week_stats(friday_evening(), Weekday::Monday)
        .unwrap();
    // Le mardi 24 (3 h) et la demi-heure de la session à cheval.
    assert_eq!(
        stats.previous.map(|p| p.total),
        Some(hours(3) + hours(1) / 2)
    );
}

#[test]
fn the_active_time_of_a_session_at_the_cutoff_is_spread_over_its_length() {
    let history = history();
    let program = history
        .store
        .find_or_create_program("exe-lent", "exe", Some(history.orbite))
        .unwrap()
        .id;
    // Ouverte 4 h à partir de 19 h 30 le vendredi 27, dont 1 h de jeu
    // actif : à 20 h 30, un quart de la session est passé, donc 15 min.
    history.session_lasting(
        program,
        "2026-11-27",
        FRIDAY_27 + 19 * HOUR + HOUR / 2,
        0,
        HOUR,
        4 * HOUR,
    );
    let stage = history
        .read
        .baseline_total(previous_week(Some(date(2026, 11, 27).at(20, 30, 0, 0))))
        .unwrap();
    // Le mardi 24 (3 h) et le quart d'heure.
    assert_eq!(stage, hours(3) + hours(1) / 4);
}

#[test]
fn nothing_is_compared_with_a_week_that_was_not_tracked_from_its_first_day() {
    let history = history();
    let stage = |now: DateTime| {
        history
            .read
            .week_stats(now, Weekday::Monday)
            .unwrap()
            .previous
            .map(|p| p.total)
    };
    // Le suivi a commencé le mardi 24 novembre : le lundi 23 n'a pas été
    // mesuré, la semaine du 23 n'est donc pas comparée, même le vendredi.
    assert_eq!(stage(friday_evening()), None);
    // Avant le début du suivi : rien non plus.
    assert_eq!(stage(date(2026, 11, 26).at(21, 0, 0, 0)), None);
    // Suivi dès le lundi 23 : la semaine se compare, même avant la
    // première session de cette semaine-là.
    history.play(
        history.orbite,
        "2026-11-23",
        -12 * 24 * HOUR + 8 * HOUR,
        0,
        HOUR / 2,
    );
    assert_eq!(stage(date(2026, 11, 30).at(7, 0, 0, 0)), Some(hours(0)));
    assert_eq!(stage(friday_evening()), Some(hours(3) + hours(1) / 2));
}

#[test]
fn tracking_starts_at_the_first_counted_session() {
    let history = history();
    let start = |history: &History| history.read.tracking_start().unwrap();
    assert_eq!(start(&history), Some(date(2026, 11, 24).at(22, 0, 0, 0)));
    history.sql(
        "UPDATE session SET purge_after = 9 WHERE local_date = '2026-11-24'",
        [],
    );
    assert_eq!(start(&history), Some(date(2026, 11, 28).at(9, 0, 0, 0)));
    history.sql("UPDATE session SET purge_after = 9", []);
    assert_eq!(start(&history), None);
}

#[test]
fn the_week_is_read_whole_and_adds_up() {
    let history = history();
    tracked_since_sunday_22(&history);
    let stats = history
        .read
        .week_stats(friday_evening(), Weekday::Monday)
        .unwrap();
    assert_eq!(stats.today, date(2026, 12, 4));
    assert_eq!(stats.week, this_week());
    let by_game: Duration = stats.week_games.iter().map(|g| g.active).sum();
    let by_day: Duration = stats.days.iter().map(|d| d.active).sum();
    assert_eq!(by_game, by_day);
    assert_eq!(stats.today_games.len(), 2);
    assert_eq!(stats.previous.map(|p| p.total), Some(hours(3)));
    let empty = WeekStats::empty(friday_evening(), Weekday::Monday);
    assert_eq!((empty.today, empty.week), (stats.today, stats.week));
    assert!(empty.days.is_empty() && empty.previous.is_none());
}

/// Garde-fou des agrégats (docs/perf/agregats.md) : le travail de l'accueil
/// ne grandit pas avec la longueur de l'historique.
#[test]
fn the_home_screen_does_not_read_the_whole_history() {
    let steps = |days| {
        let (_dir, mut read) = long_history(days);
        vm_steps(&mut read, |read| {
            let stats = read.week_stats(friday_evening(), Weekday::Monday).unwrap();
            assert!(stats.tracking_start.is_some());
        })
    };
    let (short, long) = (steps(200), steps(2000));
    assert!(
        long < short * 2,
        "{short} pas sur 200 jours, {long} sur 2 000"
    );
}

/// Chaque barre se découpe par jeu, du plus joué au moins joué, et ses
/// morceaux font le total du jour (#115, DESIGN.md, règle 16).
#[test]
fn each_day_splits_by_game_and_adds_up_to_the_day() {
    let history = history();
    let week = this_week();
    let games = history
        .read
        .daily_game_totals(week.first(), week.last())
        .unwrap();
    let parts: Vec<_> = games
        .iter()
        .map(|g| (g.date.to_string(), g.id, half_hours(g.active)))
        .collect();
    assert_eq!(
        parts,
        [
            ("2026-11-30".to_owned(), history.asterie, 2),
            ("2026-12-03".to_owned(), history.prototype, 1),
            ("2026-12-04".to_owned(), history.asterie, 4),
            ("2026-12-04".to_owned(), history.orbite, 2),
        ]
    );
    for day in history
        .read
        .daily_totals(week.first(), week.last())
        .unwrap()
    {
        let sum: Duration = games
            .iter()
            .filter(|g| g.date == day.date)
            .map(|g| g.active)
            .sum();
        assert_eq!(sum, day.active, "{}", day.date);
    }
}

/// L'accueil lit les sessions ouvertes, pour faire avancer le jour où chacune
/// compte. Celle d'une partie commencée avant la semaine y est aussi : son
/// jour dit qu'elle n'est pas d'aujourd'hui, même si le fuseau a changé.
#[test]
fn the_week_lists_the_open_sessions() {
    let history = history();
    history.sql(
        "UPDATE session SET is_open = 1 WHERE origin_game_id = ?1
           AND local_date IN ('2026-11-28', '2026-12-04')",
        [history.asterie.0],
    );
    let stats = history
        .read
        .week_stats(friday_evening(), Weekday::Monday)
        .unwrap();
    let open: Vec<_> = stats
        .open
        .iter()
        .map(|o| (o.game, o.name.as_str(), o.date.to_string()))
        .collect();
    assert_eq!(
        open,
        [
            (history.asterie, "Astérie", "2026-11-28".to_owned()),
            (history.asterie, "Astérie", "2026-12-04".to_owned()),
        ]
    );
}
