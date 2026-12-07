//! Interface GPUI de Temps de Jeu.
//!
//! Le thème vient tel quel de `docs/design/theme.rs`, généré depuis les
//! tokens des maquettes : un seul fichier fait foi pour le code et le design.

#[path = "../../../docs/design/theme.rs"]
pub mod theme;

mod fonts;
mod root;

use gpui::{App, AppContext as _, Bounds, Size, WindowBounds, WindowOptions, px, size};

pub use root::Root;

/// Ouvre la fenêtre principale de l'app.
pub fn run() {
    gpui_platform::application().run(|cx: &mut App| {
        fonts::register(cx);
        let min = Size {
            width: theme::size::WINDOW_MIN_WIDTH,
            height: theme::size::WINDOW_MIN_HEIGHT,
        };
        let bounds = Bounds::centered(None, size(px(1080.), px(760.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(min),
                app_id: Some("temps-de-jeu".into()),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Root::new()),
        )
        .expect("ouverture de la fenêtre principale");
        cx.activate(true);
    });
}
