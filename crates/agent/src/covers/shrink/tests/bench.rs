//! Banc des jaquettes (docs/perf/jaquettes.md) :
//!
//! ```text
//! TDJ_BENCH_COVERS=<dossier d'images> cargo test --release -p tdj-agent --lib \
//!     covers::shrink::tests::bench -- --ignored --nocapture
//! ```
//!
//! Pour chaque image : place sur le disque, octets que l'interface décode,
//! temps de décodage et de réduction (médiane de `TDJ_BENCH_RUNS`
//! exécutions, 5 par défaut).

use std::hint::black_box;
use std::ops::AddAssign;
use std::time::{Duration, Instant};

use super::*;

fn runs() -> usize {
    std::env::var("TDJ_BENCH_RUNS")
        .ok()
        .and_then(|runs| runs.parse().ok())
        .unwrap_or(5)
}

fn median(mut run: impl FnMut() -> Duration) -> Duration {
    let mut times: Vec<Duration> = (0..runs()).map(|_| run()).collect();
    times.sort();
    times[times.len() / 2]
}

/// Ce qu'une version de la jaquette coûte.
#[derive(Default, Clone, Copy)]
struct Side {
    disk: u64,
    decoded: u64,
    decode: Duration,
}

impl AddAssign for Side {
    fn add_assign(&mut self, other: Side) {
        self.disk += other.disk;
        self.decoded += other.decoded;
        self.decode += other.decode;
    }
}

/// Le décodage de l'interface : l'image entière, en RGBA.
fn measure(bytes: &[u8]) -> Side {
    Side {
        disk: bytes.len() as u64,
        decoded: decoded_bytes(bytes),
        decode: median(|| {
            let start = Instant::now();
            black_box(image::load_from_memory(bytes).unwrap().into_rgba8());
            start.elapsed()
        }),
    }
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

#[test]
#[ignore = "banc, lancé à la main"]
fn bench() {
    let dir = std::env::var("TDJ_BENCH_COVERS").expect("TDJ_BENCH_COVERS : dossier d'images");
    let mut covers: Vec<(String, Cover)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let cover = Cover::from_bytes(std::fs::read(entry.path()).ok()?)?;
            Some((entry.file_name().to_string_lossy().into_owned(), cover))
        })
        .collect();
    covers.sort_by(|a, b| a.0.cmp(&b.0));
    let (mut before, mut after, mut shrinking) = (Side::default(), Side::default(), Duration::ZERO);
    for (name, original) in &covers {
        let mut shrunk = original.clone();
        cover(&mut shrunk);
        let (old, new) = (measure(&original.bytes), measure(&shrunk.bytes));
        let cost = median(|| {
            let start = Instant::now();
            black_box(cover(&mut original.clone()));
            start.elapsed()
        });
        println!(
            "{name:24} disque {:>7} → {:>6} o   décodé {:>7} → {:>6} o   \
             décodage {:>5.2} → {:>4.2} ms   réduction {:>5.2} ms",
            old.disk,
            new.disk,
            old.decoded,
            new.decoded,
            ms(old.decode),
            ms(new.decode),
            ms(cost),
        );
        before += old;
        after += new;
        shrinking += cost;
    }
    let ratio = |a: u64, b: u64| a as f64 / b as f64;
    println!(
        "{} jaquettes : disque {} → {} o (÷{:.1}), décodées {} → {} o (÷{:.1}), \
         décodage {:.1} → {:.1} ms (÷{:.1}), réduction une fois {:.1} ms",
        covers.len(),
        before.disk,
        after.disk,
        ratio(before.disk, after.disk),
        before.decoded,
        after.decoded,
        ratio(before.decoded, after.decoded),
        ms(before.decode),
        ms(after.decode),
        before.decode.as_secs_f64() / after.decode.as_secs_f64(),
        ms(shrinking),
    );
}
