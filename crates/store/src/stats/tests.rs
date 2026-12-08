use std::time::Duration;

use jiff::civil::{Date, DateTime, date};
use rusqlite::params;
use tdj_core::identity::Title;
use tdj_core::model::{Detection, Launcher, Precision, ProgramId, SourceKind};
use tdj_core::platform::Weekday;
use tdj_core::week::Week;

use super::*;
use crate::{NewSession, Store};

const STEAM: SourceKind = SourceKind::Launcher(Launcher::Steam);
const HOUR: i64 = 3_600_000;
/// Le samedi 5 décembre 2026 à minuit, en UTC.
const SATURDAY: i64 = 1_796_428_800_000;

/// La semaine du lundi 30 novembre 2026.
fn this_week() -> Week {
    Week::containing(date(2026, 12, 5), Weekday::Monday)
}

fn hours(n: i64) -> Duration {
    Duration::from_millis((n * HOUR) as u64)
}

fn half_hours(duration: Duration) -> u64 {
    duration.as_secs() / 1_800
}

/// Un historique connu : trois jeux (dont un fusionné dans un autre), un
/// programme non reconnu, une session supprimée, sur deux semaines.
struct History {
    _dir: tempfile::TempDir,
    store: Store,
    read: ReadStore,
    asterie: GameId,
    orbite: GameId,
    prototype: GameId,
}

fn history() -> History {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    let mut store = Store::open(&path).unwrap();
    let mut game = |name: &str, id: &str| {
        store
            .game_for_title(
                &Title {
                    name: name.into(),
                    source: STEAM,
                    external_id: id.into(),
                },
                0,
            )
            .unwrap()
    };
    let asterie = game("Astérie", "1");
    let orbite = game("Orbite basse", "2");
    let prototype = game("Prototype Lumen", "3");
    let history = History {
        read: ReadStore::open(&path).unwrap(),
        _dir: dir,
        store,
        asterie,
        orbite,
        prototype,
    };
    // Semaine du 30 novembre (lundi) : Astérie 1 h le lundi et 2 h le
    // vendredi, Orbite basse 1 h le vendredi, le prototype 30 min le jeudi.
    history.play(asterie, "2026-11-30", -5 * 24 * HOUR + 21 * HOUR, 0, HOUR);
    history.play(asterie, "2026-12-04", -24 * HOUR + 20 * HOUR, 0, 2 * HOUR);
    history.play(orbite, "2026-12-04", -24 * HOUR + 18 * HOUR, 0, HOUR);
    history.play(
        prototype,
        "2026-12-03",
        -2 * 24 * HOUR + 10 * HOUR,
        0,
        HOUR / 2,
    );
    // Semaine d'avant : Astérie 3 h le mardi 24, 1 h le samedi 28.
    history.play(
        asterie,
        "2026-11-24",
        -11 * 24 * HOUR + 22 * HOUR,
        0,
        3 * HOUR,
    );
    history.play(asterie, "2026-11-28", -7 * 24 * HOUR + 9 * HOUR, 0, HOUR);
    history
}

impl History {
    /// Une session de `active_ms` qui a commencé `SATURDAY + offset_ms`.
    fn play(&self, game: GameId, date: &str, offset_ms: i64, utc_offset_min: i32, active_ms: i64) {
        let program = self
            .store
            .find_or_create_program(&format!("exe-{}", game.0), "exe", Some(game))
            .unwrap()
            .id;
        self.session(
            program,
            date,
            SATURDAY + offset_ms,
            utc_offset_min,
            active_ms,
        );
    }

    /// Une session de `active_ms` sans pause : elle dure autant.
    fn session(
        &self,
        program: ProgramId,
        date: &str,
        at: i64,
        utc_offset_min: i32,
        active_ms: i64,
    ) {
        self.session_lasting(program, date, at, utc_offset_min, active_ms, active_ms);
    }

    fn session_lasting(
        &self,
        program: ProgramId,
        date: &str,
        at: i64,
        utc_offset_min: i32,
        active_ms: i64,
        length_ms: i64,
    ) {
        let id = self
            .store
            .open_session(&NewSession {
                program_id: program,
                started_at_ms: at,
                local_date: date,
                utc_offset_min,
                detection: Detection::Catalog,
                precision: Precision::Full,
            })
            .unwrap();
        self.store
            .connection()
            .execute(
                "UPDATE session SET active_ms = ?2, launched_ms = ?3, ended_at = started_at + ?3,
                                    is_open = 0 WHERE id = ?1",
                params![id.0, active_ms, length_ms],
            )
            .unwrap();
    }

    fn sql(&self, sql: &str, args: impl rusqlite::Params) {
        self.store.connection().execute(sql, args).unwrap();
    }

    fn days(&self, week: Week) -> Vec<(String, u64)> {
        self.read
            .daily_totals(week)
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
        let days = self.read.daily_totals(week).unwrap();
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
        .daily_totals(this_week())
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
            .stage_total(this_week().weeks_before(1), until)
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
    assert_eq!(stats.previous_stage, Some(hours(3) + hours(1) / 2));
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
        .stage_total(
            this_week().weeks_before(1),
            date(2026, 11, 27).at(20, 30, 0, 0),
        )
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
            .previous_stage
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
    assert_eq!(stats.previous_stage, Some(hours(3)));
    let empty = WeekStats::empty(friday_evening(), Weekday::Monday);
    assert_eq!((empty.today, empty.week), (stats.today, stats.week));
    assert!(empty.days.is_empty() && empty.previous_stage.is_none());
}
