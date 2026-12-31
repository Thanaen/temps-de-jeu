use std::collections::BTreeSet;

use fluent_bundle::FluentResource;
use fluent_syntax::ast::Entry;

use tdj_core::format::NBSP;
use tdj_core::platform::HourCycle;

use super::*;

/// Identifiants des messages d'un catalogue, lus dans son arbre syntaxique.
fn catalog_ids(source: &str) -> BTreeSet<String> {
    let resource: FluentResource = parse("test", source);
    resource
        .entries()
        .filter_map(|entry| match entry {
            Entry::Message(message) => Some(message.id.name.to_owned()),
            _ => None,
        })
        .collect()
}

fn declared_ids() -> BTreeSet<String> {
    let texts = Text::ALL.iter().map(|m| m.id());
    let counted = Counted::ALL.iter().map(|m| m.id());
    let calendar = Calendar::ALL.iter().map(|m| m.id());
    let counted_year = CountedYear::ALL.iter().map(|m| m.id());
    let counted_date = CountedDate::ALL.iter().map(|m| m.id());
    let comparison = CompareMessage::ALL.iter().map(|m| m.id());
    let templates = Template::IDS.iter().copied();
    texts
        .chain(counted)
        .chain(calendar)
        .chain(counted_year)
        .chain(counted_date)
        .chain(comparison)
        .chain(templates)
        .map(str::to_owned)
        .collect()
}

/// Un exemplaire de chaque texte à paramètres.
fn templates() -> Vec<Template<'static>> {
    vec![
        Template::LiveSince { time: "20:12" },
        Template::LiveSinceDate {
            date: "13\u{a0}oct.",
            time: "10:16",
        },
        Template::LiveAria {
            game: "Astérie",
            duration: "1 heure",
            since: "depuis 20:12",
        },
        Template::UpdateAvailable { version: "0.2.0" },
        Template::UpdateInstall { version: "0.2.0" },
        Template::ChartDay {
            date: "lundi 30 novembre",
            duration: "1 h 00",
        },
        Template::ChartDayToday {
            date: "lundi 30 novembre",
            duration: "1 h 00",
        },
        Template::ChartDayParts {
            day: "lundi 30 novembre : 1 h 00",
            parts: "Astérie : 40 min et Orbite basse : 20 min",
        },
        Template::ChartDayOne {
            day: "lundi 30 novembre : 1 h 00",
            name: "Astérie",
        },
        Template::ListAnd {
            items: "Astérie, Orbite basse",
            last: "2 autres jeux",
        },
        Template::ListSemicolon {
            items: "lundi 30 novembre : 1 h 00, sur Astérie",
            next: "mardi 1 décembre : 20 min",
        },
        Template::NamedDuration {
            name: "Astérie",
            duration: "1 h 00",
        },
        Template::TrayPlaying {
            name: "Astérie",
            duration: "1 h 00",
        },
        Template::GamesBefore { duration: "118 h" },
        Template::GamesRowAria {
            name: "Astérie",
            duration: "42 heures",
            last: "hier",
        },
        Template::GamesRowAriaBefore {
            name: "Astérie",
            duration: "42 heures",
            last: "hier",
            before: "118 heures",
        },
        Template::GamesFound {
            shown: "2",
            total: "9\u{a0}jeux",
        },
        Template::GamesNoMatch { query: "donjon" },
        Template::DateWithYear {
            date: "24\u{a0}oct.",
            year: "2025",
        },
        Template::ChartWeekCurrent {
            date: "semaine du 30\u{a0}novembre",
            duration: "5\u{a0}h\u{a0}10",
        },
        Template::WeekOf {
            date: "30\u{a0}novembre",
        },
        Template::DayOn {
            date: "22\u{a0}nov.",
        },
        Template::GameSince {
            date: "12\u{a0}oct. 2026",
        },
        Template::GameLast {
            when: "aujourd’hui",
        },
        Template::GameOneSession { when: "hier" },
        Template::GameBefore { launcher: "Steam" },
        Template::GameBeforeTip { launcher: "Steam" },
        Template::SessionDay {
            weekday: "ven.",
            date: "4\u{a0}déc.",
        },
        Template::SessionAria {
            day: "vendredi 4\u{a0}décembre",
            from: "20:40",
            to: "23:41",
            duration: "3\u{a0}heures",
        },
        Template::SessionAriaOngoing {
            day: "aujourd’hui",
            from: "20:12",
            duration: "41\u{a0}minutes",
        },
        Template::SessionWith {
            names: "Ada et Noé",
        },
        Template::SessionAlsoPlaying {
            names: "Ada et Noé",
        },
        Template::SessionWithAria {
            session: "samedi 5 décembre",
            with: "avec Ada et Noé",
        },
        Template::FriendAria {
            name: "Ada",
            detail: "2 sessions ensemble",
            duration: "3 heures",
        },
        Template::ChartMonthCurrent {
            date: "novembre",
            duration: "48 h 37",
        },
        Template::HistoryCalendar {
            month: "novembre 2026",
        },
        Template::HistoryDayFuture {
            date: "lundi 30 novembre",
        },
        Template::HistoryDayUntracked {
            date: "lundi 30 novembre",
        },
        Template::HistorySessionAria {
            name: "Astérie",
            from: "21:30",
            to: "23:02",
            duration: "1 heure 32 minutes",
        },
        Template::HistorySessionAriaOngoing {
            name: "Astérie",
            from: "21:30",
            duration: "41\u{a0}minutes",
        },
        Template::HistoryNoGamesYear { year: "2025" },
        Template::HistoryNoGamesYearCurrent { year: "2026" },
        Template::HistoryTrackingSince {
            date: "12 octobre 2026",
        },
        Template::ProgramObserved {
            duration: "2\u{a0}h\u{a0}05",
        },
        Template::ProgramIsGameAria {
            name: "blender.exe",
        },
        Template::ProgramNotGameAria {
            name: "blender.exe",
        },
        Template::ProgramDismissed {
            name: "blender.exe",
        },
        Template::ProgramMarkedGame {
            name: "blender.exe",
        },
        Template::ProgramRefused {
            name: "blender.exe",
        },
        Template::ProgramStillDismissed {
            name: "blender.exe",
        },
        Template::ProgramRestoreAria { name: "obs64.exe" },
        Template::ProgramRestored { name: "obs64.exe" },
        Template::ProgramRestoreRefused { name: "obs64.exe" },
        Template::SettingsDismissedAria {
            count: "3\u{a0}programmes",
        },
        Template::SettingsExportDoneJson {
            folder: "Documents",
            file: "temps-de-jeu.json",
        },
        Template::SettingsExportDoneCsv {
            folder: "Documents",
            count: "3",
        },
        Template::SettingsExportFailed {
            folder: "Documents",
        },
        Template::GameCorrectAria { name: "Astérie" },
        Template::GameRenameAria { name: "Astérie" },
        Template::GameSplit {
            name: "Prototype Lumen",
        },
        Template::GameSplitTitle { name: "Astérie" },
        Template::GameMergeTitle { name: "Astérie" },
        Template::GameMergeAria { name: "Astérie" },
        Template::SessionActionsAria {
            session: "samedi, de 20:00 à 21:00, 1 heure",
        },
        Template::GameDeleted { name: "Astérie" },
        Template::GameDeletedPlaying { name: "Astérie" },
        Template::GameDismissed { name: "Astérie" },
        Template::GameMerged {
            source: "Prototype Lumen",
            target: "Astérie",
        },
        Template::GameSplitDone {
            name: "Prototype Lumen",
            target: "Astérie",
        },
        Template::GameRenameRefused { name: "Astérie" },
        Template::GameMergeRefused {
            source: "Prototype Lumen",
            target: "Astérie",
        },
        Template::GameSplitRefused {
            name: "Prototype Lumen",
            target: "Astérie",
        },
        Template::GameDeleteRefused { name: "Astérie" },
        Template::GameDismissRefused { name: "Astérie" },
        Template::GameStillDeleted { name: "Astérie" },
        Template::GameStillDismissed { name: "Astérie" },
        Template::GameMergedForGood {
            source: "Prototype Lumen",
            target: "Astérie",
        },
        Template::GameStillMerged {
            name: "Prototype Lumen",
            target: "Astérie",
        },
        Template::GameStillSplit {
            name: "Prototype Lumen",
            target: "Astérie",
        },
    ]
}

#[test]
fn both_catalogs_hold_exactly_the_declared_messages() {
    assert_eq!(catalog_ids(FR), declared_ids());
    assert_eq!(catalog_ids(EN), declared_ids());
    let ids: Vec<_> = templates().into_iter().map(Template::id).collect();
    assert_eq!(
        ids,
        Template::IDS,
        "un texte à paramètres n'a pas d'exemplaire"
    );
}

#[test]
fn every_message_formats_without_error_in_both_languages() {
    for lang in [Lang::Fr, Lang::En] {
        let i18n = I18n::new(lang);
        for message in Text::ALL {
            // `format` vérifie l'absence d'erreur (`debug_assert!`).
            assert!(!i18n.text(*message).is_empty(), "{message:?} en {lang:?}");
        }
        let day = jiff::civil::date(2026, 12, 1);
        assert!(!i18n.date_long(day).is_empty());
        assert!(!i18n.date_short(day).is_empty());
        assert!(!i18n.weekday_short(day).is_empty());
        for message in templates() {
            assert!(
                !i18n.template(message).is_empty(),
                "{message:?} en {lang:?}"
            );
        }
        for message in Counted::ALL {
            let text = i18n.count(*message, 2);
            assert!(!text.is_empty(), "{message:?} en {lang:?}");
        }
        assert!(!i18n.count_in_year(2, 2026).is_empty());
        assert!(!i18n.program_seen(2, day, day).is_empty());
    }
}

#[test]
fn short_dates_are_written_in_the_language_of_the_app() {
    let fr = I18n::new(Lang::Fr);
    let en = I18n::new(Lang::En);
    let day = jiff::civil::date(2026, 10, 13);
    assert_eq!(fr.date_short(day), "13\u{a0}oct.");
    assert_eq!(en.date_short(day), "Oct 13");
    assert_eq!(
        fr.date_short(jiff::civil::date(2026, 1, 1)),
        "1er\u{a0}janv."
    );
    assert_eq!(
        fr.template(Template::LiveSinceDate {
            date: "13\u{a0}oct.",
            time: "10:16"
        }),
        "depuis le\u{a0}13\u{a0}oct., 10:16"
    );
}

#[test]
fn the_day_of_a_last_session_is_written_from_today() {
    let fr = I18n::new(Lang::Fr);
    let en = I18n::new(Lang::En);
    // Le samedi 5 décembre 2026.
    let today = jiff::civil::date(2026, 12, 5);
    let ago = |days: i64| today - jiff::ToSpan::days(days);
    assert_eq!(fr.day_from(today, today), "aujourd’hui");
    assert_eq!(fr.day_from(ago(1), today), "hier");
    assert_eq!(fr.day_from(ago(2), today), "jeudi");
    assert_eq!(fr.day_from(ago(6), today), "dimanche");
    assert_eq!(fr.day_from(ago(7), today), "28\u{a0}nov.");
    assert_eq!(
        fr.day_from(jiff::civil::date(2025, 10, 24), today),
        "24\u{a0}oct.\u{a0}2025"
    );
    assert_eq!(en.day_from(ago(1), today), "Yesterday");
    assert_eq!(en.day_from(ago(3), today), "Wednesday");
    assert_eq!(
        en.day_from(jiff::civil::date(2025, 10, 24), today),
        "Oct 24, 2025"
    );
    // Une session datée après aujourd'hui (horloge reculée) : sa date.
    assert_eq!(
        fr.day_from(today + jiff::ToSpan::days(1), today),
        "6\u{a0}déc."
    );
}

#[test]
fn clock_times_follow_the_hour_cycle_of_the_system() {
    let at = |hour, minute| jiff::civil::date(2026, 10, 13).at(hour, minute, 0, 0);
    for lang in [Lang::Fr, Lang::En] {
        let h24 = I18n::new(lang);
        assert_eq!(h24.clock_time(at(20, 12)), "20:12");
        assert_eq!(h24.clock_time(at(0, 5)), "00:05");
        let h12 = I18n::new(lang).with_hour_cycle(HourCycle::H12);
        assert_eq!(h12.clock_time(at(20, 12)), "8:12\u{a0}PM");
        assert_eq!(h12.clock_time(at(0, 5)), "12:05\u{a0}AM");
        assert_eq!(h12.clock_time(at(12, 0)), "12:00\u{a0}PM");
        assert_eq!(h12.clock_time(at(9, 41)), "9:41\u{a0}AM");
    }
}

#[test]
fn unrecognized_programs_waiting_agree_in_both_languages() {
    let en = I18n::new(Lang::En);
    assert_eq!(
        en.count(Counted::UnrecognizedWaiting, 1),
        "1\u{a0}unrecognized program needs an answer"
    );
    assert_eq!(
        en.count(Counted::UnrecognizedWaiting, 3),
        "3\u{a0}unrecognized programs need an answer"
    );
}

#[test]
fn durations_are_written_in_hours_and_minutes() {
    let fr = I18n::new(Lang::Fr);
    let en = I18n::new(Lang::En);
    let said = |i18n: &I18n, secs: u64| i18n.duration(Duration::from_secs(secs)).replace(NBSP, "~");
    assert_eq!(said(&fr, 125 * 60), "2~h~05");
    assert_eq!(said(&fr, 41 * 60), "41~min");
    assert_eq!(said(&fr, 60 * 60), "1~h~00");
    assert_eq!(said(&fr, 0), "0~min");
    assert_eq!(said(&fr, 41 * 60 + 59), "41~min");
    // Seul « moins de » vient du catalogue.
    assert_eq!(said(&fr, 1), "moins de 1~min");
    assert_eq!(said(&en, 59), "less than 1~min");
    assert_eq!(said(&fr, (20_000 * 60 + 5) * 60), "20~000~h~05");
    assert_eq!(said(&en, (1_234 * 60 + 30) * 60), "1,234~h~30");
}

#[test]
fn french_counts_zero_and_one_as_singular() {
    let fr = I18n::new(Lang::Fr);
    assert_eq!(fr.count(Counted::GamesCount, 0), "0\u{a0}jeu");
    assert_eq!(fr.count(Counted::GamesCount, 1), "1\u{a0}jeu");
    assert_eq!(fr.count(Counted::GamesCount, 2), "2\u{a0}jeux");
    assert_eq!(fr.count(Counted::GamesCount, 1_240), "1\u{a0}240\u{a0}jeux");
}

#[test]
fn english_counts_only_one_as_singular() {
    let en = I18n::new(Lang::En);
    assert_eq!(en.count(Counted::GamesCount, 0), "0\u{a0}games");
    assert_eq!(en.count(Counted::GamesCount, 1), "1\u{a0}game");
    assert_eq!(en.count(Counted::GamesCount, 1_240), "1,240\u{a0}games");
}

fn minutes(n: u64) -> Duration {
    Duration::from_secs(n * 60)
}

#[test]
fn spoken_durations_agree_in_number_in_french() {
    let fr = I18n::new(Lang::Fr);
    let said = |n| fr.duration_spoken(minutes(n)).replace('\u{a0}', "~");
    assert_eq!(said(84), "1~heure 24~minutes");
    assert_eq!(said(120), "2~heures");
    assert_eq!(said(121), "2~heures 1~minute");
    assert_eq!(said(1), "1~minute");
    assert_eq!(said(0), "0~minute");
    assert_eq!(
        fr.duration_spoken(Duration::from_secs(20)),
        "moins d’une minute"
    );
}

#[test]
fn spoken_durations_agree_in_number_in_english() {
    let en = I18n::new(Lang::En);
    let said = |n| en.duration_spoken(minutes(n)).replace('\u{a0}', "~");
    assert_eq!(said(84), "1~hour 24~minutes");
    assert_eq!(said(0), "0~minutes");
    assert_eq!(said(1), "1~minute");
    assert_eq!(said(60 * 1_234), "1,234~hours");
    assert_eq!(
        en.duration_spoken(Duration::from_secs(20)),
        "less than a minute"
    );
}

#[test]
fn months_and_week_days_are_written_for_the_history() {
    let fr = I18n::new(Lang::Fr);
    let en = I18n::new(Lang::En);
    let first = jiff::civil::date(2026, 12, 1);
    assert_eq!(fr.month_year(first), "décembre 2026");
    assert_eq!(en.month_year(first), "December 2026");
    assert_eq!(
        (fr.month_name(first), fr.month_initial(first)),
        ("décembre".into(), "D".into())
    );
    assert_eq!(fr.weekday_day(first), "mar. 1er");
    assert_eq!(fr.weekday_day(jiff::civil::date(2026, 11, 30)), "lun. 30");
    assert_eq!(en.weekday_day(first), "Tue 1");
}

#[test]
fn the_games_beyond_the_top_of_a_year_are_counted_with_the_year() {
    let fr = I18n::new(Lang::Fr);
    assert_eq!(fr.count_in_year(1, 2026), "et 1 autre jeu en 2026");
    assert_eq!(fr.count_in_year(12, 2025), "et 12 autres jeux en 2025");
    let en = I18n::new(Lang::En);
    assert_eq!(en.count_in_year(3, 2026), "and 3 other games in 2026");
}

#[test]
fn the_first_sighting_of_a_program_is_dated_with_its_year_when_it_is_another() {
    let fr = I18n::new(Lang::Fr);
    let en = I18n::new(Lang::En);
    let today = jiff::civil::date(2026, 12, 5);
    let first = jiff::civil::date(2026, 11, 28);
    assert_eq!(
        fr.program_seen(4, first, today),
        "vu 4\u{a0}fois depuis le 28\u{a0}nov."
    );
    assert_eq!(
        fr.program_seen(1, first, today),
        "vu une fois, le 28\u{a0}nov."
    );
    assert_eq!(
        fr.program_seen(2, jiff::civil::date(2025, 12, 1), today),
        "vu 2\u{a0}fois depuis le 1er\u{a0}déc.\u{a0}2025"
    );
    assert_eq!(
        en.program_seen(4, first, today),
        "seen 4\u{a0}times since Nov 28"
    );
    assert_eq!(en.program_seen(1, first, today), "seen once, on Nov 28");
}

#[test]
fn a_gap_names_the_period_before() {
    use tdj_core::platform::Weekday;
    use tdj_core::stats::{Baseline, Compare, Gap, Period, PeriodKind};

    let day = jiff::civil::date(2026, 11, 5);
    // La période d'avant, arrêtée ou non.
    let gap = |compare, kind, stage: bool| Gap {
        compare,
        against: Baseline {
            period: Period::containing(kind, day, Weekday::Monday),
            until: stage.then(|| day.at(20, 30, 0, 0)),
        },
    };
    let more = Compare::More(Duration::from_secs(145 * 60));
    let less = Compare::Less(Duration::from_secs(41 * 60));
    let fr = I18n::new(Lang::Fr);
    let en = I18n::new(Lang::En);
    let write = |i18n: &I18n, gap| i18n.compare(gap, false).replace(NBSP, "~");
    // L'accueil : la semaine en cours.
    assert_eq!(
        write(&fr, gap(more, PeriodKind::Week, true)),
        "2~h~25~de plus que la semaine dernière à ce stade"
    );
    assert_eq!(
        write(&fr, gap(less, PeriodKind::Week, true)),
        "41~min~de moins que la semaine dernière à ce stade"
    );
    assert_eq!(
        write(&fr, gap(Compare::Same, PeriodKind::Week, true)),
        "Autant que la semaine dernière à ce stade"
    );
    assert_eq!(
        write(&en, gap(more, PeriodKind::Week, true)),
        "2~h~25 more than last week at this point"
    );
    assert_eq!(
        write(&en, gap(less, PeriodKind::Week, true)),
        "41~min less than last week at this point"
    );
    assert_eq!(
        write(&en, gap(Compare::Same, PeriodKind::Week, true)),
        "Same as last week at this point"
    );
    // L'Historique : chaque période nomme celle d'avant.
    assert_eq!(
        write(&fr, gap(Compare::Same, PeriodKind::Week, false)),
        "Autant que la semaine précédente"
    );
    assert_eq!(
        write(&fr, gap(more, PeriodKind::Month, false)),
        "2~h~25~de plus qu’en novembre"
    );
    assert_eq!(
        write(&fr, gap(less, PeriodKind::Year, true)),
        "41~min~de moins qu’en 2026 à ce stade"
    );
    assert_eq!(
        write(&en, gap(Compare::Same, PeriodKind::Month, true)),
        "Same as in November at this point"
    );
    assert_eq!(
        write(&en, gap(more, PeriodKind::Year, false)),
        "2~h~25 more than in 2026"
    );
    // Lu par un lecteur d'écran : la durée en toutes lettres.
    assert_eq!(
        fr.compare(gap(more, PeriodKind::Month, true), true)
            .replace(NBSP, "~"),
        "2~heures 25~minutes~de plus qu’en novembre à ce stade"
    );
}
