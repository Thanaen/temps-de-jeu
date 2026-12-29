//! Banc des agrégats lus par l'interface et l'agent (docs/perf/agregats.md) :
//! accueil (`week_stats`), liste Jeux (`library`), fiche (`game_detail`),
//! Historique (`history_period`, un mois et une année), export (lecture,
//! puis CSV et JSON, docs/perf/export.md), total du jour de l'agent
//! (`today_active_ms`) et effacements (suppression, purge, « Tout
//! effacer », docs/perf/effacements.md), sur un historique synthétique et
//! reproductible.
//!
//! `cargo run --release -p tdj-store --example bench-stats -- [années] [jeux]
//! [sessions par jour] [répétitions] [% de sessions avec des amis]`. Rend,
//! par requête, la médiane, le minimum et le maximum en microsecondes, puis
//! la taille de chaque fichier exporté en Kio.

use std::time::{Duration, Instant};

use jiff::civil::Date;
use rusqlite::params;
use tdj_core::platform::Weekday;
use tdj_core::stats::{Period, PeriodKind};
use tdj_core::undo::purge_deadline;
use tdj_store::{Format, GameId, HistoryDetail, ReadStore, SessionId, Store};

/// Générateur congruentiel : le même historique à chaque exécution.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % below
    }
}

fn arg(n: usize, default: u64) -> u64 {
    std::env::args()
        .nth(n)
        .and_then(|a| a.parse().ok())
        .unwrap_or(default)
}

fn main() {
    let years = arg(1, 5);
    let games = arg(2, 300);
    let per_day = arg(3, 6);
    let runs = arg(4, 31).max(1) as usize;
    let friends = arg(5, 0).min(100);
    let dir = std::env::temp_dir().join(format!("tdj-bench-stats-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bench.db");
    let today = Date::new(2026, 12, 10).unwrap();
    let sessions = fill(&path, years, games, per_day, today);
    let seen = add_friends(&path, friends);

    let read = ReadStore::open(&path).unwrap();
    let now = today.at(21, 30, 0, 0);
    println!(
        "historique : {years} ans, {games} jeux, {sessions} sessions, {seen} lignes d'amis ; {runs} exécutions"
    );
    println!(
        "{:<18} {:>10} {:>10} {:>10}",
        "requête", "médiane µs", "min µs", "max µs"
    );
    measure("week_stats", runs, || {
        read.week_stats(now, Weekday::Monday).unwrap();
    });
    measure("library", runs, || {
        read.library().unwrap();
    });
    measure("game_detail", runs, || {
        read.game_detail(GameId(1)).unwrap();
    });
    measure("history (mois)", runs, || {
        let month = Period::containing(PeriodKind::Month, today, Weekday::Monday);
        read.history_period(month, now, HistoryDetail::Day(today))
            .unwrap();
    });
    measure("history (année)", runs, || {
        let year = Period::containing(PeriodKind::Year, today, Weekday::Monday);
        read.history_period(year, now, HistoryDetail::Games)
            .unwrap();
    });
    // L'export : la lecture se fait sur le fil de l'interface, la mise en
    // forme hors de lui (docs/perf/export.md).
    measure("export (lecture)", runs, || {
        read.export().unwrap();
    });
    let export = read.export().unwrap();
    let at = now
        .to_zoned_datetime(jiff::tz::TimeZone::fixed(jiff::tz::offset(1)))
        .unwrap();
    measure("export csv", runs, || {
        export.files(Format::Csv, &at);
    });
    measure("export json", runs, || {
        export.files(Format::Json, &at);
    });
    for format in [Format::Csv, Format::Json] {
        for (name, text) in export.files(format, &at) {
            println!("{name} : {} Kio", text.len() / 1024);
        }
    }
    let writer = Store::open(&path).unwrap();
    measure("today_active_ms", runs, || {
        writer.today_active_ms(&today.to_string()).unwrap();
    });
    drop(writer);
    // Rien n'écrit plus dans la base : son journal est vide, et la copier
    // suffit à copier son contenu.
    drop(read);
    // Les effacements écrivent : chaque exécution part d'une copie de la
    // base (docs/perf/effacements.md). Le jeu 1 est l'un des plus joués.
    let at_ms = at.timestamp().as_millisecond();
    let after = purge_deadline(at_ms) + 1;
    let erase = Erase { runs, base: &path };
    erase.measure(
        "delete_game",
        |_| {},
        |store| {
            store.delete_game(GameId(1), at_ms).unwrap();
        },
    );
    erase.measure(
        "purge (jeu)",
        |store| drop(store.delete_game(GameId(1), at_ms).unwrap()),
        |store| drop(store.purge_expired(after).unwrap()),
    );
    erase.measure(
        "purge (session)",
        |store| drop(store.delete_session(SessionId(1), at_ms).unwrap()),
        |store| drop(store.purge_expired(after).unwrap()),
    );
    erase.measure("wipe_all", |_| {}, |store| store.wipe_all().unwrap());
    erase.measure(
        "scrub",
        |store| store.wipe_all().unwrap(),
        |store| {
            store.scrub().unwrap();
        },
    );
    // `TDJ_BENCH_KEEP=1` garde la base, pour lire les plans de requête.
    if std::env::var_os("TDJ_BENCH_KEEP").is_some() {
        println!("base gardée : {}", path.display());
    } else {
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Un historique de `years` ans finissant à `today` : `per_day` sessions par
/// jour en moyenne, réparties sur `games` jeux (quelques-uns très joués).
fn fill(path: &std::path::Path, years: u64, games: u64, per_day: u64, today: Date) -> u64 {
    // Crée le schéma, puis remplit sans passer par le Store : il fait un
    // `fsync` par commit, bien trop lent pour des dizaines de milliers de
    // sessions.
    drop(Store::open(path).unwrap());
    let mut conn = rusqlite::Connection::open(path).unwrap();
    let tx = conn.transaction().unwrap();
    for g in 1..=games as i64 {
        tx.execute(
            "INSERT INTO game (id, detected_name, created_at) VALUES (?1, ?2, 0)",
            params![g, format!("Jeu {g}")],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO program (id, identity, display_name, state, game_id)
             VALUES (?1, ?2, ?3, 'game', ?1)",
            params![g, format!("c:/jeux/{g}/jeu.exe"), format!("jeu{g}")],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, 'steam', ?2)",
            params![g, (1000 + g).to_string()],
        )
        .unwrap();
    }
    let mut rng = Lcg(42);
    let mut count = 0;
    let days = years * 365;
    let mut insert = tx
        .prepare(
            "INSERT INTO session (program_id, origin_game_id, started_at, ended_at, local_date,
                 utc_offset_min, active_ms, launched_ms, detection, precision, is_open)
             VALUES (?1, ?1, ?2, ?3, ?4, 60, ?5, ?6, 'launcher:steam', 'full', 0)",
        )
        .unwrap();
    for back in (0..days).rev() {
        let date = today
            .checked_sub(jiff::Span::new().days(back as i64))
            .unwrap();
        let midnight = jiff::tz::TimeZone::fixed(jiff::tz::offset(1))
            .to_timestamp(date.at(0, 0, 0, 0))
            .unwrap()
            .as_millisecond();
        for _ in 0..rng.next(per_day * 2 + 1) {
            // Un quart des sessions sur dix jeux favoris.
            let pick = if rng.next(4) == 0 {
                rng.next(10.min(games))
            } else {
                rng.next(games)
            };
            let game = 1 + pick as i64;
            let start = midnight + rng.next(20 * 3_600_000) as i64;
            let launched = 60_000 + rng.next(3 * 3_600_000) as i64;
            let active = launched * (50 + rng.next(50) as i64) / 100;
            insert
                .execute(params![
                    game,
                    start,
                    start + launched,
                    date.to_string(),
                    active,
                    launched
                ])
                .unwrap();
            count += 1;
        }
    }
    drop(insert);
    tx.commit().unwrap();
    count
}

/// Des amis vus sur `percent` % des sessions, un à trois parmi quarante, comme
/// le relevé du build perso (docs/perf/amis.md). Rend le nombre de lignes
/// `session_friend`.
fn add_friends(path: &std::path::Path, percent: u64) -> u64 {
    if percent == 0 {
        return 0;
    }
    let mut conn = rusqlite::Connection::open(path).unwrap();
    let tx = conn.transaction().unwrap();
    for f in 1..=40 {
        tx.execute(
            "INSERT INTO friend (id, launcher, external_id, name) VALUES (?1, 'steam', ?2, ?3)",
            params![
                f,
                (76_561_190_000_000_000_i64 + f).to_string(),
                format!("Ami {f}")
            ],
        )
        .unwrap();
    }
    let sessions: Vec<i64> = tx
        .prepare("SELECT id FROM session ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut rng = Lcg(7);
    let mut count = 0;
    for session in sessions {
        if rng.next(100) >= percent {
            continue;
        }
        let first = 1 + rng.next(40) as i64;
        for n in 0..1 + rng.next(3) as i64 {
            let together = rng.next(3) as i64 * 600_000;
            tx.execute(
                "INSERT INTO session_friend (session_id, friend_id, together_ms, possible_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    session,
                    1 + (first + n) % 40,
                    together,
                    300_000 - together.min(300_000)
                ],
            )
            .unwrap();
            count += 1;
        }
    }
    tx.commit().unwrap();
    count
}

/// Les mesures des effacements, sur des copies de la base `base`.
struct Erase<'a> {
    runs: usize,
    base: &'a std::path::Path,
}

impl Erase<'_> {
    /// Mesure `op` sur une copie fraîche de la base, préparée par `setup`
    /// hors du chronomètre, à chaque exécution.
    fn measure(
        &self,
        name: &str,
        mut setup: impl FnMut(&mut Store),
        mut op: impl FnMut(&mut Store),
    ) {
        let copy = self.base.with_file_name("copy.db");
        let mut run = || {
            for suffix in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", copy.display()));
            }
            std::fs::copy(self.base, &copy).unwrap();
            // Sinon le premier `fsync` de l'opération écrit aussi la copie.
            let file = std::fs::OpenOptions::new().write(true).open(&copy).unwrap();
            file.sync_all().unwrap();
            let mut store = Store::open(&copy).unwrap();
            setup(&mut store);
            let start = Instant::now();
            op(&mut store);
            start.elapsed()
        };
        run();
        report(name, (0..self.runs).map(|_| run()).collect());
    }
}

fn measure(name: &str, runs: usize, mut query: impl FnMut()) {
    query();
    let times = (0..runs)
        .map(|_| {
            let start = Instant::now();
            query();
            start.elapsed()
        })
        .collect();
    report(name, times);
}

/// Une ligne du tableau : médiane, minimum et maximum en microsecondes.
fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let runs = times.len();
    println!(
        "{:<18} {:>10} {:>10} {:>10}",
        name,
        times[runs / 2].as_micros(),
        times[0].as_micros(),
        times[runs - 1].as_micros(),
    );
}
