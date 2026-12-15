//! Garde-fous du banc de sobriété (SC-006, docs/perf/sobriete.md) : sur une
//! heure simulée, fenêtre fermée, des comptages et non un chronomètre.
//!
//! Avec un jeu ouvert, FR-007 impose un point de contrôle par minute ; chacun
//! coûte un commit et une trame du journal (`a_checkpoint_adds_a_single_wal_frame`
//! dans tdj-store). C'est le plancher : rien d'autre ne doit écrire. Sans jeu,
//! l'agent n'écrit rien du tout.

mod hour;

use hour::Scenario;

/// Le nombre de processus ne change aucun comptage ; peu suffisent ici.
const BACKGROUND: u32 = 50;

#[test]
fn an_hour_of_play_polls_every_five_seconds_and_writes_once_a_minute() {
    let hour = hour::simulate(Scenario::Game, BACKGROUND);
    assert_eq!(hour.polls, 720, "un sondage toutes les 5 s : {hour:?}");
    assert_eq!(hour.writing_polls, 60, "un point par minute : {hour:?}");
    assert_eq!(hour.wal_frames, 60, "une trame par point : {hour:?}");
}

#[test]
fn an_idle_hour_polls_every_ten_seconds_and_writes_nothing() {
    let hour = hour::simulate(Scenario::Idle, BACKGROUND);
    assert_eq!(hour.polls, 360, "un sondage toutes les 10 s : {hour:?}");
    assert_eq!(hour.writing_polls, 0, "{hour:?}");
    assert_eq!(hour.wal_frames, 0, "{hour:?}");
}
