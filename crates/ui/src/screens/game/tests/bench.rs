//! Banc de la fiche d'un jeu dépliée (docs/perf/fiche-longue.md) : le coût
//! d'une image selon le nombre de clics sur le bouton qui déplie la liste
//! des sessions. Ignoré par défaut :
//! `cargo test --release -p tdj-ui --lib screens::game::tests::bench -- --ignored --nocapture`.
//! `TDJ_BENCH_SESSIONS` (1 000) et `TDJ_BENCH_FRAMES` (30) règlent la taille.
//! `bench_correct_menu` (docs/perf/menu-corriger.md) mesure le menu Corriger
//! et « Fusionner avec… » ; `TDJ_BENCH_GAMES` (1 000) règle la bibliothèque.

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

/// La médiane de `frames` exécutions de `run`, en millisecondes.
fn median(frames: usize, mut run: impl FnMut()) -> f64 {
    let mut times: Vec<f64> = (0..frames)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1_000.
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[frames / 2]
}

#[gpui::test]
#[ignore = "banc"]
fn bench_correct_menu(cx: &mut TestAppContext) {
    let games = setting("TDJ_BENCH_GAMES", 1_000);
    let frames = setting("TDJ_BENCH_FRAMES", 30);
    let last: Date = "2026-12-04".parse().unwrap();
    let days: Vec<String> = (0..20i64).map(|i| (last - i.days()).to_string()).collect();
    let played: Vec<(&str, i64)> = days.iter().map(|day| (day.as_str(), 45)).collect();
    let mut game = None;
    let (fixture, cx) = Fixture::open(cx, Screen::Tab(Tab::Games), |store| {
        // Un `fsync` par session prendrait des minutes.
        store
            .connection()
            .execute_batch("PRAGMA synchronous = OFF")
            .unwrap();
        for index in 0..games {
            game = Some(marked_game(store, &format!("Astérie {index}"), &played));
        }
    });
    fixture.open_screen(cx, Screen::Game(game.unwrap(), Tab::Games));
    let sheet = fixture.game(cx);
    println!("{games} jeux, {} sessions", games * played.len());
    let menu = median(frames, || {
        sheet.update_in(cx, |sheet, window, cx| {
            sheet.close_popup(window, cx);
            sheet.toggle_game_menu(window, cx);
        });
        cx.run_until_parked();
    });
    println!("ouvrir le menu Corriger : médiane {menu:.2} ms");
    sheet.update_in(cx, |sheet, window, cx| sheet.open_merge(window, cx));
    cx.run_until_parked();
    let arrow = median(frames, || {
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    });
    println!("une flèche dans « Fusionner avec… » : médiane {arrow:.2} ms");
}
