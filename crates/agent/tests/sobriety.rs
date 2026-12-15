//! Garde-fous du banc de sobriété (SC-006, docs/perf/sobriete.md) : sur une
//! heure simulée, fenêtre fermée, des comptages et non un chronomètre.
//!
//! Avec un jeu ouvert, FR-007 impose un point de contrôle par minute ; chacun
//! coûte un commit et une trame du journal (`a_checkpoint_adds_a_single_wal_frame`
//! dans tdj-store). C'est le plancher : rien d'autre ne doit écrire. Sans jeu,
//! l'agent n'écrit rien du tout. Dans les deux cas, les catalogues des
//! launchers sont relus toutes les 15 minutes, pas plus.

mod hour;

use hour::Scenario;

/// Des programmes qui ne sont pas des jeux : ils ne doivent coûter ni
/// sondage ni écriture de plus.
const BACKGROUND: u32 = 50;

#[test]
fn an_hour_of_play_polls_every_five_seconds_and_writes_once_a_minute() {
    let report = hour::play(Scenario::Game, BACKGROUND);
    assert_eq!(report.polls, 720, "un sondage toutes les 5 s : {report:?}");
    assert_eq!(report.writing_polls, 60, "un point par minute : {report:?}");
    assert_eq!(report.wal_frames, 60, "une trame par point : {report:?}");
    assert_eq!(report.catalog_reads, 4, "toutes les 15 min : {report:?}");
}

#[test]
fn an_idle_hour_polls_every_ten_seconds_and_writes_nothing() {
    let report = hour::play(Scenario::Idle, BACKGROUND);
    assert_eq!(report.polls, 360, "un sondage toutes les 10 s : {report:?}");
    assert_eq!(report.writing_polls, 0, "{report:?}");
    assert_eq!(report.wal_frames, 0, "{report:?}");
    assert_eq!(report.catalog_reads, 4, "toutes les 15 min : {report:?}");
}
