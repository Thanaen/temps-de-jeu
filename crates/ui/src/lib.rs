//! Interface GPUI de Temps de Jeu.
//!
//! L'interface se compose d'une coquille ([`Shell`] : onglets, icône
//! Réglages, zone qui défile) et, dans chaque onglet, d'un écran. La langue
//! et le réglage « réduire les animations » viennent du système ([`Env`]).
//!
//! Le thème vient tel quel de `docs/design/theme.rs`, généré depuis les
//! tokens des maquettes : un seul fichier fait foi pour le code et le design.

#[path = "../../../docs/design/theme.rs"]
pub mod theme;

pub mod agent_client;
pub mod env;
mod fonts;
pub mod i18n;
mod scrollbar;
mod shell;

use gpui::{
    App, AppContext as _, Bounds, Size, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

pub use env::Env;
pub use shell::{Shell, Tab};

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
        let env = Env::detect();
        cx.set_global(env);
        Shell::bind_keys(cx);
        let min = Size {
            width: theme::size::WINDOW_MIN_WIDTH,
            height: theme::size::WINDOW_MIN_HEIGHT,
        };
        let title = i18n::I18n::new(env.lang).text(i18n::msg::APP_NAME);
        let bounds = Bounds::centered(None, size(px(1080.), px(760.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(min),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                app_id: Some("temps-de-jeu".into()),
                ..Default::default()
            },
            |_, cx| cx.new(Shell::new),
        )
        .expect("ouverture de la fenêtre principale");
        cx.activate(true);
    });
}
