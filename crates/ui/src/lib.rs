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
mod ahead;
pub mod appearance;
mod banners;
mod button;
mod chart;
mod clock;
mod commands;
mod cover;
mod data;
mod duration;
pub mod env;
pub mod feed;
mod focus;
mod fonts;
mod friends;
pub mod i18n;
mod icon;
mod instance;
mod link;
mod menu;
mod message;
mod name;
mod placement;
mod rank;
pub mod screens;
pub mod scroll;
mod search;
mod segmented;
mod shell;
mod strip;
mod tab;
mod text;
mod tint;
mod toggle;
mod tooltip;

use std::path::PathBuf;

use async_channel::Receiver;
use gpui::{
    App, AppContext as _, Bounds, Global, Size, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, px, size,
};

use commands::Commands;
use feed::{Feed, FeedEvent, FeedHandle};
use tdj_platform::popover::{Anchor, PopoverArgs, SHOWN};

pub use env::Env;
pub use shell::Shell;
pub use tab::{Screen, Tab};

/// La version de l'app, dite à l'agent et au bas des Réglages.
const VERSION: &str = tdj_core::VERSION;

/// Pose les globaux dont la coquille a besoin et raccorde le clavier. Le
/// thème est le sombre, faute de réglage pour en choisir un autre. `events`
/// apporte l'état en direct de l'agent, `database` est la base que les écrans
/// lisent en lecture seule, `commands` ce qui porte les commandes à l'agent.
fn install(
    cx: &mut App,
    env: Env,
    events: Receiver<FeedEvent>,
    database: Option<PathBuf>,
    commands: Commands,
) {
    // Le champ de recherche vient de gpui-base : ses raccourcis et son thème,
    // dont on ne garde qu'un curseur fixe (design-system.md, section 4).
    gpui_base::init(cx);
    gpui_base::Theme::global_mut(cx).cursor_blink = gpui_base::input::CursorBlink::steady();
    cx.set_global(env);
    cx.set_global(i18n::I18n::new(env.lang).with_hour_cycle(env.hour_cycle));
    cx.set_global(appearance::Appearance::dark());
    cx.set_global(clock::Clock::system());
    let covers = database.clone();
    cx.set_global(data::Database::new(database));
    cx.set_global(commands);
    let feed = Feed::start(events, cx);
    cover::Covers::install(covers.as_deref(), &feed, cx);
    cx.set_global(FeedHandle(feed));
    Shell::bind_keys(cx);
}

/// Ouvre la fenêtre principale de l'app. En parallèle, rejoint l'agent ou le
/// lance avec `launch_agent` s'il ne tourne pas (T016) : ouvrir l'app relance
/// le suivi même quand le démarrage automatique est coupé (FR-016). Si une
/// autre interface tient déjà la fenêtre, elle la montre : celle-ci relance
/// seulement l'agent s'il ne répond pas, et rend la main.
pub fn run(launch_agent: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
    let instance::Claim::Open { shows } = instance::claim() else {
        eprintln!("temps-de-jeu : fenêtre déjà ouverte, ramenée au premier plan");
        agent_client::wake(launch_agent, VERSION);
        return;
    };
    let (events_tx, events) = async_channel::unbounded();
    std::thread::spawn(move || {
        agent_client::run(launch_agent, VERSION, &events_tx);
    });
    let database = tdj_store::database_path().ok();
    let app = gpui_platform::application();
    // macOS : clic sur l'icône du Dock, ou l'app rouverte depuis le Finder.
    app.on_reopen(show_main_window);
    app.run(move |cx: &mut App| {
        fonts::register(cx);
        install(
            cx,
            Env::detect(),
            events,
            database,
            Commands::agent(VERSION),
        );
        let main = open_main_window(cx);
        cx.set_global(MainWindow(main));
        cx.activate(true);
        cx.spawn(async move |cx| {
            while let Ok(request) = shows.recv().await {
                cx.update(show_main_window);
                request.done();
            }
        })
        .detach();
    });
}

struct MainWindow(WindowHandle<Shell>);

impl Global for MainWindow {}

/// Ramène la fenêtre principale au premier plan, restaurée si elle était
/// réduite, ou la rouvre si elle est fermée (macOS garde l'app sans fenêtre).
fn show_main_window(cx: &mut App) {
    let Some(main) = cx.try_global::<MainWindow>().map(|main| main.0) else {
        return;
    };
    if main
        .update(cx, |_, window, _| window.activate_window())
        .is_err()
    {
        let main = open_main_window(cx);
        cx.set_global(MainWindow(main));
    }
    cx.activate(true);
}

/// Le logo dans la barre de titre et la barre des tâches sous X11. Windows
/// lit l'icône de l'exécutable ; Wayland et macOS, celle de l'app
/// installée.
fn window_icon() -> std::sync::Arc<image::RgbaImage> {
    const SIZE: u32 = 64;
    let pixels = tdj_core::logo::Render::full(SIZE).rgba();
    std::sync::Arc::new(
        image::RgbaImage::from_raw(SIZE, SIZE, pixels).expect("image du logo complète"),
    )
}

#[cfg(test)]
#[test]
fn the_logo_uses_the_dark_theme_colours() {
    use tdj_core::logo;
    let rgba =
        |color: gpui::Rgba| [color.r, color.g, color.b, color.a].map(|c| (c * 255.).round() as u8);
    let dark = theme::Colors::dark();
    assert_eq!(logo::TILE, rgba(dark.bg_surface));
    assert_eq!(logo::EDGE, rgba(dark.border_strong));
    assert_eq!(logo::INK, rgba(dark.text_primary));
    assert_eq!(logo::ACCENT, rgba(dark.accent));
}

fn open_main_window(cx: &mut App) -> WindowHandle<Shell> {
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
            icon: Some(window_icon()),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| Shell::new(window, cx)),
    )
    .expect("ouverture de la fenêtre principale")
}

/// Le popover de la zone de notification (T049), lancé par l'agent au clic
/// sur l'icône. Il suit l'agent sans jamais le lancer, et se ferme quand il
/// perd le focus, à Échap, après une action, ou quand son entrée standard se
/// ferme : l'agent la tient ouverte tant qu'il veut le popover. Lancé à la
/// main, il lui faut donc une entrée qui reste ouverte.
pub fn run_popover(args: PopoverArgs) {
    let (events_tx, events) = async_channel::unbounded();
    std::thread::spawn(move || {
        // L'agent a lancé le popover : s'il ne répond pas, il s'est arrêté
        // entre-temps, et ce n'est pas au popover de le relancer.
        let no_launch = || Err(std::io::Error::other("le popover ne relance pas l'agent"));
        agent_client::run(no_launch, VERSION, &events_tx);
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
        install(
            cx,
            Env::detect(),
            events,
            database,
            Commands::agent(VERSION),
        );
        screens::popover::Popover::bind_keys(cx);
        cx.spawn(async move |cx| {
            let _ = closed.recv().await;
            cx.update(|cx| cx.quit());
        })
        .detach();
        let height = if args.playing {
            screens::popover::HEIGHT_PLAYING
        } else {
            screens::popover::HEIGHT_RESTING
        };
        let area = size(screens::popover::WIDTH, height);
        let displays = cx.displays();
        let (display, anchor) = match args.anchor {
            // Windows : l'écran qui contient l'icône, dans le repère du bureau.
            Some(Anchor::Desktop(icon)) => {
                let icon = placement::bounds(icon);
                let display = displays
                    .iter()
                    .find(|display| display.bounds().contains(&icon.center()))
                    .cloned();
                (display, Some(icon))
            }
            // macOS : l'écran nommé, l'icône dans son repère.
            Some(Anchor::OnDisplay { display, icon }) => {
                let id = gpui::DisplayId::new(u64::from(display));
                let display = displays.iter().find(|d| d.id() == id).cloned();
                (display, Some(placement::bounds(icon)))
            }
            None => (None, None),
        };
        let display = display.or_else(|| cx.primary_display());
        let visible = display.as_ref().map_or(
            Bounds::new(gpui::point(px(0.), px(0.)), size(px(1280.), px(800.))),
            |display| display.visible_bounds(),
        );
        let anchor = anchor.unwrap_or_else(|| placement::corner(visible));
        let placement = placement::place(anchor, area, visible);
        let actions = screens::popover::Actions {
            open_app: Box::new(|| {
                if let Err(e) = tdj_platform::spawn::open_app() {
                    eprintln!("temps-de-jeu : ouverture de l'app : {e}");
                }
            }),
            stop_tracking: Box::new(|| {
                if let Err(e) = agent_client::stop_agent(VERSION) {
                    eprintln!("temps-de-jeu : arrêt du suivi : {e}");
                }
            }),
        };
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(placement.origin, area))),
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
                    let _ = writeln!(out, "{SHOWN}").and_then(|()| out.flush());
                });
                cx.new(|cx| {
                    screens::popover::Popover::new(actions, height, placement.above, window, cx)
                })
            },
        )
        .expect("ouverture du popover");
        cx.activate(true);
    });
}
