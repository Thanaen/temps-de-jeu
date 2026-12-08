//! Interface GPUI de Temps de Jeu.
//!
//! L'interface se compose d'une coquille ([`Shell`] : onglets et icône
//! Réglages) et, dans chaque onglet, d'un écran qui appelle lui-même sa zone
//! qui défile ([`scroll::ScrollArea`]). Ce que les écrans lisent partout est
//! en global GPUI : [`Env`] (langue, premier jour de la semaine, réduire les
//! animations, lus au système), [`i18n::I18n`] (textes) et
//! [`appearance::Appearance`] (couleurs). Changer de langue ou de thème, c'est
//! `set_global`.
//!
//! Le thème vient tel quel de `docs/design/theme.rs`, généré depuis les
//! tokens des maquettes : un seul fichier fait foi pour le code et le design.

#[path = "../../../docs/design/theme.rs"]
pub mod theme;

pub mod agent_client;
pub mod appearance;
mod banners;
mod chart;
mod clock;
mod duration;
pub mod env;
pub mod feed;
mod focus;
mod fonts;
pub mod i18n;
mod icon;
mod monogram;
mod name;
mod placeholder;
pub mod screens;
pub mod scroll;
mod shell;
mod strip;
mod tab;
mod tooltip;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use gpui::{
    App, AppContext as _, Bounds, Size, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use tdj_core::protocol::AgentMessage;

use feed::{Feed, FeedEvent, FeedHandle};

pub use env::Env;
pub use shell::Shell;
pub use tab::Tab;

/// Pose les globaux dont la coquille a besoin et raccorde le clavier. Le
/// thème est le sombre, faute de réglage pour en choisir un autre. `events`
/// apporte l'état en direct de l'agent, `database` est la base que l'accueil
/// lit en lecture seule.
fn install(cx: &mut App, env: Env, events: Receiver<FeedEvent>, database: Option<PathBuf>) {
    cx.set_global(env);
    cx.set_global(i18n::I18n::new(env.lang));
    cx.set_global(appearance::Appearance::dark());
    let feed = Feed::start(events, cx);
    cx.set_global(FeedHandle(feed));
    cx.set_global(screens::home::Database(database));
    Shell::bind_keys(cx);
}

/// Ouvre la fenêtre principale de l'app. En parallèle, rejoint l'agent ou le
/// lance avec `launch_agent` s'il ne tourne pas (T016) : ouvrir l'app relance
/// le suivi même quand le démarrage automatique est coupé (FR-016).
pub fn run(launch_agent: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
    let (events_tx, events) = mpsc::channel();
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
            Ok(Ok(link)) => {
                // L'écriture reste ouverte : la fermer couperait la connexion.
                let (mut inbox, _outbox) = link.connection.split();
                while let Ok(Some(message)) = inbox.recv::<AgentMessage>() {
                    if let Some(event) = FeedEvent::of(message)
                        && events_tx.send(event).is_err()
                    {
                        return;
                    }
                }
            }
            Ok(Err(e)) => eprintln!("temps-de-jeu : {e}"),
            Err(e) => eprintln!("temps-de-jeu : {e}"),
        }
        // Le socket est fermé ou n'a jamais ouvert : plus personne ne mesure.
        let _ = events_tx.send(FeedEvent::Closed);
    });
    let database = tdj_store::database_path().ok();
    gpui_platform::application().run(move |cx: &mut App| {
        fonts::register(cx);
        install(cx, Env::detect(), events, database);
        let min = Size {
            width: theme::size::WINDOW_MIN_WIDTH,
            height: theme::size::WINDOW_MIN_HEIGHT,
        };
        let title = cx.global::<i18n::I18n>().text(i18n::Text::AppName);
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
            |window, cx| cx.new(|cx| Shell::new(window, cx)),
        )
        .expect("ouverture de la fenêtre principale");
        cx.activate(true);
    });
}
