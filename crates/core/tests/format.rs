//! Durées découpées et nombres écrits comme le veut `DESIGN.md` (T039). La
//! durée écrite, avec ses mots, est testée avec les catalogues (`tdj-ui`).

use std::time::Duration;

use tdj_core::format::{DurationParts, Lang, NBSP, number, search_key, sort_key};

fn minutes(n: u64) -> Duration {
    Duration::from_secs(n * 60)
}

/// Remplace les espaces insécables par `~` pour que les attentes les montrent.
fn visible(text: &str) -> String {
    text.replace(NBSP, "~")
}

#[test]
fn durations_are_cut_in_hours_and_minutes() {
    assert_eq!(
        DurationParts::of(minutes(125)),
        DurationParts::HoursMinutes {
            hours: 2,
            minutes: 5
        }
    );
    assert_eq!(DurationParts::of(minutes(41)), DurationParts::Minutes(41));
    assert_eq!(
        DurationParts::of(minutes(60)),
        DurationParts::HoursMinutes {
            hours: 1,
            minutes: 0
        }
    );
    assert_eq!(DurationParts::of(minutes(59)), DurationParts::Minutes(59));
}

#[test]
fn seconds_are_never_shown_and_never_round_up() {
    assert_eq!(
        DurationParts::of(Duration::from_secs(41 * 60 + 59)),
        DurationParts::Minutes(41)
    );
    assert_eq!(
        DurationParts::of(Duration::from_secs(60 * 60 - 1)),
        DurationParts::Minutes(59)
    );
}

#[test]
fn zero_is_distinct_from_under_a_minute() {
    assert_eq!(DurationParts::of(Duration::ZERO), DurationParts::Zero);
    assert_eq!(
        DurationParts::of(Duration::from_millis(1)),
        DurationParts::UnderMinute
    );
    assert_eq!(
        DurationParts::of(Duration::from_secs(59)),
        DurationParts::UnderMinute
    );
    assert_eq!(
        DurationParts::of(Duration::from_secs(60)),
        DurationParts::Minutes(1)
    );
}

#[test]
fn numbers_use_the_separator_of_the_language() {
    assert_eq!(visible(&number(0, Lang::Fr)), "0");
    assert_eq!(visible(&number(999, Lang::Fr)), "999");
    assert_eq!(visible(&number(1_000, Lang::Fr)), "1~000");
    assert_eq!(visible(&number(1_234_567, Lang::Fr)), "1~234~567");
    assert_eq!(number(1_234_567, Lang::En), "1,234,567");
    assert!(number(12_345, Lang::Fr).contains('\u{00A0}'));
    assert!(!number(12_345, Lang::Fr).contains(' '));
}

#[test]
fn the_os_language_picks_french_only_for_fr() {
    for tag in ["fr", "fr-FR", "fr_CA", "fr_BE.UTF-8", "FR"] {
        assert_eq!(Lang::from_tag(tag), Lang::Fr, "{tag}");
    }
    for tag in ["en-US", "de-DE", "frr", "", "C"] {
        assert_eq!(Lang::from_tag(tag), Lang::En, "{tag}");
    }
}

#[test]
fn a_name_compares_without_case_accents_or_ligatures() {
    assert_eq!(
        search_key("Œuvre Éternelle"),
        search_key("oeuvre eternelle")
    );
    assert_eq!(search_key("Straße"), "strasse");
    assert_eq!(search_key("Ærø ﬁnal"), "aero final");
    assert_eq!(search_key("Ångström"), "angstrom");
    assert_eq!(search_key("Łódź"), "lodz");
    assert_eq!(search_key("ゼルダ"), "ゼルダ");
    assert_eq!(search_key("ΑΒΓ"), "αβγ");
    assert!(search_key("Écho") < search_key("Fable"));
}

/// Une liste par nom : accents, ligatures et majuscules n'y comptent pas,
/// et les nombres s'y suivent dans l'ordre des nombres.
#[test]
fn names_sort_like_a_person_reads_them() {
    let mut names = [
        "outil-10.exe",
        "Zeta.exe",
        "Écho.exe",
        "outil-9.exe",
        "Œuvre.exe",
        "echo2.exe",
        "outil-009b.exe",
        "edge.exe",
    ];
    names.sort_by_key(|name| sort_key(name));
    assert_eq!(
        names,
        [
            "Écho.exe",
            "echo2.exe",
            "edge.exe",
            "Œuvre.exe",
            "outil-9.exe",
            "outil-009b.exe",
            "outil-10.exe",
            "Zeta.exe",
        ]
    );
}
