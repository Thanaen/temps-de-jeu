//! Banc de la fiche d'un jeu dépliée (docs/perf/fiche-longue.md) : le coût
//! d'une image selon le nombre de clics sur le bouton qui déplie la liste
//! des sessions. Ignoré par défaut :
//! `cargo test --release -p tdj-ui --lib screens::game::tests::bench -- --ignored --nocapture`.
//! `TDJ_BENCH_SESSIONS` (1 000) et `TDJ_BENCH_FRAMES` (30) règlent la taille.

use std::time::Instant;

use gpui::{TestAppContext, VisualTestContext};
use jiff::ToSpan;
use jiff::civil::Date;

use crate::screens::testing::{Fixture, marked_game, redraw};
use crate::tab::{Screen, Tab};

/// Les paliers, en clics depuis la fiche ouverte.
const CLICKS: [usize; 4] = [0, 1, 5, 20];

fn setting(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[gpui::test]
#[ignore = "banc"]
fn bench_long_sheet(cx: &mut TestAppContext) {
    let sessions = setting("TDJ_BENCH_SESSIONS", 1_000);
    let frames = setting("TDJ_BENCH_FRAMES", 30);
    let last: Date = "2026-12-04".parse().unwrap();
    let days: Vec<String> = (0..sessions as i64)
        .map(|i| (last - i.days()).to_string())
        .collect();
    let played: Vec<(&str, i64)> = days.iter().map(|day| (day.as_str(), 45)).collect();
    let mut game = None;
    let (fixture, cx) = Fixture::open(cx, Screen::Tab(Tab::Games), |store| {
        game = Some(marked_game(store, "Astérie", &played));
    });
    fixture.open_screen(cx, Screen::Game(game.unwrap(), Tab::Games));
    let sheet = fixture.game(cx);
    println!("{sessions} sessions, {frames} images par palier");
    let shown = |cx: &mut VisualTestContext| sheet.read_with(cx, |sheet, _| sheet.shown);
    let mut clicked = 0;
    for clicks in CLICKS {
        while clicked < clicks && shown(cx) < sessions {
            let expander = sheet.read_with(cx, |sheet, _| sheet.expander_focus.clone());
            fixture.press_button(cx, &expander);
            clicked += 1;
        }
        let displayed = shown(cx).min(sessions);
        redraw(cx);
        let mut times: Vec<f64> = (0..frames)
            .map(|_| {
                let start = Instant::now();
                redraw(cx);
                start.elapsed().as_secs_f64() * 1_000.
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "{clicked:>2} clics, {displayed:>5} sessions affichées : médiane {:.2} ms (min {:.2}, max {:.2})",
            times[frames / 2],
            times[0],
            times[frames - 1]
        );
        // Tout est affiché : un clic de plus replierait la liste à 5 sessions.
        if displayed == sessions {
            break;
        }
    }
}
