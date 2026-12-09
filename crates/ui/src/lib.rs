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
mod data;
mod duration;
pub mod env;
pub mod feed;
mod focus;
mod fonts;
pub mod i18n;
mod icon;
mod link;
mod monogram;
mod name;
mod placeholder;
mod placement;
pub mod screens;
pub mod scroll;
mod shell;
mod strip;
mod tab;
mod text;
mod tooltip;

use std::path::PathBuf;

use async_channel::Receiver;
use gpui::{
    App, AppContext as _, Bounds, Pixels, Size, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, px, size,
};

use feed::{Feed, FeedEvent, FeedHandle};

pub use env::Env;
pub use placement::parse_anchor;
pub use shell::Shell;
pub use tab::{Screen, Tab};

/// Pose les globaux dont la coquille a besoin et raccorde le clavier. Le
/// thème est le sombre, faute de réglage pour en choisir un autre. `events`
/// apporte l'état en direct de l'agent, `database` est la base que les écrans
/// lisent en lecture seule.
fn install(cx: &mut App, env: Env, events: Receiver<FeedEvent>, database: Option<PathBuf>) {
    cx.set_global(env);
    cx.set_global(i18n::I18n::new(env.lang));
    cx.set_global(appearance::Appearance::dark());
    cx.set_global(clock::Clock::system());
    cx.set_global(data::Database::new(database));
    let feed = Feed::start(events, cx);
    cx.set_global(FeedHandle(feed));
    Shell::bind_keys(cx);
}

/// Ouvre la fenêtre principale de l'app. En parallèle, rejoint l'agent ou le
/// lance avec `launch_agent` s'il ne tourne pas (T016) : ouvrir l'app relance
/// le suivi même quand le démarrage automatique est coupé (FR-016).
pub fn run(launch_agent: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
    let (events_tx, events) = async_channel::unbounded();
    std::thread::spawn(move || {
        agent_client::run(launch_agent, env!("CARGO_PKG_VERSION"), &events_tx);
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

/// Ce que le popover écrit sur sa sortie quand il est à l'écran : l'agent
/// qui l'a lancé mesure ainsi son délai d'apparition (research.md R2).
pub const POPOVER_SHOWN: &str = "shown";

/// Le popover de la zone de notification (T049), lancé par l'agent au clic
/// sur l'icône avec `anchor`, l'icône en pixels logiques, et `playing`, une
/// session en cours, pour s'ouvrir tout de suite à la bonne hauteur. Il suit
/// l'agent sans jamais le lancer, et se ferme quand il perd le focus, à
/// Échap, après une action, ou quand son entrée standard se ferme : l'agent
/// la tient ouverte tant qu'il veut le popover.
pub fn run_popover(
    anchor: Option<Bounds<Pixels>>,
    playing: bool,
    open_app: impl Fn() -> std::io::Result<()> + 'static,
) {
    let (events_tx, events) = async_channel::unbounded();
    std::thread::spawn(move || {
        // L'agent a lancé le popover : s'il ne répond pas, il s'est arrêté
        // entre-temps, et ce n'est pas au popover de le relancer.
        let no_launch = || Err(std::io::Error::other("le popover ne relance pas l'agent"));
        agent_client::run(no_launch, env!("CARGO_PKG_VERSION"), &events_tx);
    });
    let (closed_tx, closed) = async_channel::bounded::<()>(1);
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        let _ = closed_tx.send_blocking(());
    });
    let database = tdj_store::database_path().ok();
    gpui_platform::application().run(move |cx: &mut App| {
        // Ni Dock ni barre des menus pour un popover (macOS).
        cx.set_activation_policy(gpui::ActivationPolicy::Accessory);
        fonts::register(cx);
        install(cx, Env::detect(), events, database);
        screens::popover::Popover::bind_keys(cx);
        cx.spawn(async move |cx| {
            let _ = closed.recv().await;
            cx.update(|cx| cx.quit());
        })
        .detach();
        let shape = if playing {
            screens::popover::Shape::Playing
        } else {
            screens::popover::Shape::Resting
        };
        let area = size(screens::popover::WIDTH, shape.height());
        let displays = cx.displays();
        let display = anchor
            .and_then(|anchor| {
                displays
                    .iter()
                    .find(|display| display.bounds().contains(&anchor.center()))
                    .cloned()
            })
            .or_else(|| cx.primary_display());
        let visible = display.as_ref().map_or(
            Bounds::new(gpui::point(px(0.), px(0.)), size(px(1280.), px(800.))),
            |display| display.visible_bounds(),
        );
        let anchor = anchor.unwrap_or_else(|| placement::corner(visible));
        let bounds = Bounds::new(placement::place(anchor, area, visible), area);
        let above = bounds.bottom() <= anchor.top();
        let actions = screens::popover::Actions {
            open_app: Box::new(move || {
                if let Err(e) = open_app() {
                    eprintln!("temps-de-jeu : ouverture de l'app : {e}");
                }
            }),
            stop_tracking: Box::new(|| {
                if let Err(e) = agent_client::stop_agent(env!("CARGO_PKG_VERSION")) {
                    eprintln!("temps-de-jeu : arrêt du suivi : {e}");
                }
            }),
        };
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                display_id: display.map(|display| display.id()),
                window_background: WindowBackgroundAppearance::Transparent,
                app_id: Some("temps-de-jeu".into()),
                ..Default::default()
            },
            |window, cx| {
                window.on_next_frame(|_, _| {
                    use std::io::Write as _;
                    let mut out = std::io::stdout();
                    let _ = writeln!(out, "{POPOVER_SHOWN}").and_then(|()| out.flush());
                });
                cx.new(|cx| screens::popover::Popover::new(actions, shape, above, window, cx))
            },
        )
        .expect("ouverture du popover");
        cx.activate(true);
    });
}
