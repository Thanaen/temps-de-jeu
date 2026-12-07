//! Interface GPUI de Temps de Jeu.
//!
//! Le thème vient tel quel de `docs/design/theme.rs`, généré depuis les
//! tokens des maquettes : un seul fichier fait foi pour le code et le design.

#[path = "../../../docs/design/theme.rs"]
pub mod theme;

pub mod agent_client;
mod fonts;
mod root;

use gpui::{App, AppContext as _, Bounds, Size, WindowBounds, WindowOptions, px, size};

pub use root::Root;

/// Ouvre la fenêtre principale de l'app. En parallèle, rejoint l'agent ou le
/// lance avec `launch_agent` s'il ne tourne pas (T016) : ouvrir l'app relance
/// le suivi même quand le démarrage automatique est coupé (FR-016).
pub fn run(launch_agent: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
    std::thread::spawn(move || {
        let link = tdj_store::data_dir().map(|dir| {
            let endpoint = tdj_platform::ipc::Endpoint::for_current_user(&dir);
            agent_client::connect_or_launch(
                &endpoint,
                env!("CARGO_PKG_VERSION"),
                launch_agent,
                agent_client::LAUNCH_WAIT,
            )
        });
        match link {
            // La connexion servira à l'état en direct (lot L13) ; pour
            // l'instant, savoir que l'agent tourne suffit.
            Ok(Ok(_link)) => {}
            Ok(Err(e)) => eprintln!("temps-de-jeu : {e}"),
            Err(e) => eprintln!("temps-de-jeu : {e}"),
        }
    });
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
