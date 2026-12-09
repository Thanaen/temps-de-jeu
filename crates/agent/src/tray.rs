//! Icône de la zone de notification, ou de la barre des menus sous macOS
//! (T048, FR-014, research.md R10). Son menu montre le jeu en cours et le
//! temps du jour, ouvre l'app et quitte en arrêtant le suivi.
//!
//! `tray-icon` sert les trois OS ; sous Linux il parle StatusNotifierItem par
//! D-Bus (`ksni`), sans GTK. Sans zone de notification, ou sans bus de
//! session, l'agent suit sans icône. Les textes sont ceux des catalogues de
//! l'interface, lus tels quels : un mot n'a qu'une source.

use std::sync::Arc;
use std::time::Duration;

use tdj_core::format::{Lang, duration_text};
use tdj_core::protocol::Live;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::inbox::{Doorbell, Input};
use crate::report;

const FR: &str = include_str!("../../ui/locales/fr/main.ftl");
const EN: &str = include_str!("../../ui/locales/en/main.ftl");

const OPEN: &str = "open";
const QUIT: &str = "quit";

/// Au-delà, le nom du jeu se coupe dans le menu : une durée ne se coupe
/// jamais (DESIGN.md, « Données extrêmes »).
const NAME_MAX: usize = 32;
/// L'infobulle de l'icône donne le nom entier, dans la limite de 127
/// caractères de Windows.
const TOOLTIP_NAME_MAX: usize = 80;

/// Côté d'icône dessiné : la zone de notification le réduit selon l'écran.
const ICON_SIZE: u32 = 32;

/// Les textes du menu, dans la langue de l'app.
#[derive(Debug, Clone)]
pub struct Texts {
    lang: Lang,
    app_name: String,
    today: String,
    idle: String,
    playing: String,
    less_than: String,
    named_duration: String,
    open: String,
    quit: String,
}

impl Texts {
    /// Les catalogues sont dans l'exécutable : un test vérifie que chaque
    /// message lu y tient sur une ligne, dans les deux langues.
    pub fn new(lang: Lang) -> Texts {
        let catalog = match lang {
            Lang::Fr => FR,
            Lang::En => EN,
        };
        let message = |id| {
            message(catalog, id)
                .unwrap_or_else(|| panic!("{id} absent du catalogue"))
                .to_owned()
        };
        Texts {
            lang,
            app_name: message("app-name"),
            today: message("home-today"),
            idle: message("tray-idle"),
            playing: message("tray-playing"),
            less_than: message("duration-less-than"),
            named_duration: message("named-duration"),
            open: message("tray-open"),
            quit: message("tray-quit"),
        }
    }

    fn duration(&self, ms: i64) -> String {
        duration_text(
            Duration::from_millis(ms.max(0).unsigned_abs()),
            self.lang,
            &self.less_than,
        )
    }

    /// `pattern` avec `{ $name }` et `{ $duration }` remplis.
    fn fill(&self, pattern: &str, name: &str, ms: i64) -> String {
        pattern
            .replace("{ $name }", name)
            .replace("{ $duration }", &self.duration(ms))
    }
}

/// La valeur d'un message d'une ligne d'un catalogue Fluent : `id = valeur`.
fn message<'a>(catalog: &'a str, id: &str) -> Option<&'a str> {
    catalog.lines().find_map(|line| {
        let (key, value) = line.split_once(" = ")?;
        (key == id).then_some(value)
    })
}

/// Ce que le menu affiche, recalculé à chaque sondage et posé seulement
/// quand il change : une fois par minute au plus pendant une session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines {
    pub game: String,
    pub today: String,
    /// L'infobulle de l'icône : le nom de l'app, et le jeu en cours en entier
    /// (un menu natif n'a pas d'infobulle pour le nom coupé).
    pub tooltip: String,
    pub playing: bool,
}

impl Lines {
    pub fn of(live: &Live, texts: &Texts) -> Lines {
        let playing = |max| {
            live.current.as_ref().map(|current| {
                texts.fill(&texts.playing, &cut(&current.name, max), current.active_ms)
            })
        };
        Lines {
            // Un « & » seul serait pris pour une touche d'accès par les menus
            // natifs : « Ratchet & Clank » perdrait le sien.
            game: playing(NAME_MAX)
                .map(|game| game.replace('&', "&&"))
                .unwrap_or_else(|| texts.idle.clone()),
            tooltip: match playing(TOOLTIP_NAME_MAX) {
                Some(game) => format!("{}\n{game}", texts.app_name),
                None => texts.app_name.clone(),
            },
            today: texts.fill(&texts.named_duration, &texts.today, live.today_active_ms),
            playing: live.current.is_some(),
        }
    }
}

/// Coupe d'une ellipse un nom de plus de `max` caractères.
fn cut(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_owned();
    }
    let kept: String = name.chars().take(max - 1).collect();
    format!("{}…", kept.trim_end())
}

pub struct Tray {
    icon: TrayIcon,
    game: MenuItem,
    today: MenuItem,
    texts: Texts,
    shown: Option<Lines>,
    #[cfg(any(windows, target_os = "macos"))]
    left: Left,
}

/// Sous Windows et macOS, ce que montre le clic principal : le popover, ou
/// le menu natif quand le popover est trop lent ou que VoiceOver est actif.
#[cfg(any(windows, target_os = "macos"))]
struct Left {
    /// Lu par le gestionnaire de clics : le menu natif s'ouvre seul.
    menu: Arc<std::sync::atomic::AtomicBool>,
    slow: bool,
    voice_over: bool,
}

impl Tray {
    /// Pose l'icône et son menu, ou rend `None` (dit sur la sortie d'erreur)
    /// là où le bureau n'a pas de zone de notification. Sous Windows et
    /// macOS, à appeler depuis la boucle d'événements de `tao`, une fois
    /// lancée.
    pub fn new(
        texts: Texts,
        doorbell: Doorbell,
        #[cfg(any(windows, target_os = "macos"))] clicks: Doorbell<crate::popover::Event>,
    ) -> Option<Tray> {
        let game = MenuItem::new(&texts.idle, false, None);
        let today = MenuItem::new(&texts.today, false, None);
        let open = MenuItem::with_id(OPEN, &texts.open, true, None);
        let quit = MenuItem::with_id(QUIT, &texts.quit, true, None);
        let menu = Menu::new();
        let built = menu.append_items(&[
            &game,
            &today,
            &PredefinedMenuItem::separator(),
            &open,
            &quit,
        ]);
        if let Err(e) = built {
            report(format!("menu de l'icône : {e}"));
            return None;
        }
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            match event.id.as_ref() {
                OPEN => open_app(),
                QUIT => {
                    doorbell.post(Input::Quit);
                }
                _ => {}
            }
        })));
        // Sous Linux, le clic principal ouvre l'app ; sous Windows et macOS,
        // il ouvre le popover, au relâcher comme les icônes de Windows, à
        // l'appui comme les menus de macOS, Contrôle-clic mis à part. Le
        // menu vient du clic secondaire, et du principal quand `left.menu`.
        // Un gestionnaire est posé partout : sans lui, les survols
        // s'entassent dans une file que personne ne lit.
        #[cfg(target_os = "linux")]
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } = event
            {
                open_app();
            }
        }));
        #[cfg(any(windows, target_os = "macos"))]
        let left = Left {
            menu: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            slow: false,
            voice_over: false,
        };
        #[cfg(any(windows, target_os = "macos"))]
        let menu_on_left = Arc::clone(&left.menu);
        #[cfg(any(windows, target_os = "macos"))]
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            use std::sync::atomic::Ordering;
            let press = if cfg!(windows) {
                tray_icon::MouseButtonState::Up
            } else {
                tray_icon::MouseButtonState::Down
            };
            #[cfg(target_os = "macos")]
            let secondary = tdj_platform::macos::control_pressed();
            #[cfg(windows)]
            let secondary = false;
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state,
                rect,
                ..
            } = event
                && button_state == press
                && !secondary
                && !menu_on_left.load(Ordering::Relaxed)
            {
                clicks.post(crate::popover::Event::Click(rect));
            }
        }));
        let builder = TrayIconBuilder::new()
            .with_id("temps-de-jeu")
            .with_tooltip(&texts.app_name)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false);
        // Sous Linux, le titre nomme l'icône dans les réglages de l'hôte ;
        // sous macOS, il s'écrirait à côté d'elle dans la barre des menus.
        #[cfg(target_os = "linux")]
        let builder = builder.with_title(&texts.app_name);
        let icon = glyph(false);
        #[cfg(target_os = "macos")]
        let builder = builder.with_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(icon);
        match builder.build() {
            Ok(icon) => Some(Tray {
                icon,
                game,
                today,
                texts,
                shown: None,
                #[cfg(any(windows, target_os = "macos"))]
                left,
            }),
            Err(e) => {
                report(format!("pas de zone de notification : {e}"));
                None
            }
        }
    }

    /// Met le menu, et l'icône si une session commence ou finit, à jour de
    /// l'état en direct.
    pub fn show(&mut self, live: &Live) {
        let lines = Lines::of(live, &self.texts);
        let shown = self.shown.as_ref();
        if shown.is_some_and(|shown| *shown == lines) {
            return;
        }
        if shown.is_none_or(|shown| shown.game != lines.game) {
            self.game.set_text(&lines.game);
        }
        if shown.is_none_or(|shown| shown.today != lines.today) {
            self.today.set_text(&lines.today);
        }
        if shown.is_none_or(|shown| shown.tooltip != lines.tooltip)
            && let Err(e) = self.icon.set_tooltip(Some(&lines.tooltip))
        {
            report(format!("infobulle de l'icône : {e}"));
        }
        if shown.is_none_or(|shown| shown.playing != lines.playing) {
            let icon = glyph(lines.playing);
            #[cfg(target_os = "macos")]
            let set = self.icon.set_icon_templated(Some(icon));
            #[cfg(not(target_os = "macos"))]
            let set = self.icon.set_icon(Some(icon));
            if let Err(e) = set {
                report(format!("icône : {e}"));
            }
        }
        self.shown = Some(lines);
    }

    /// Le clic principal montre le menu natif tant que `slow` : le popover
    /// est trop lent à s'ouvrir, ou ne s'ouvre pas.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn set_slow(&mut self, slow: bool) {
        if slow != self.left.slow {
            self.left.slow = slow;
            self.sync_left();
        }
    }

    /// VoiceOver presse l'icône sans clic : seul le menu natif lui répond.
    /// Relu à chaque sondage, VoiceOver pouvant s'allumer à tout moment.
    #[cfg(target_os = "macos")]
    pub fn follow_voice_over(&mut self) {
        let on = tdj_platform::macos::voice_over_enabled();
        if on != self.left.voice_over {
            self.left.voice_over = on;
            self.sync_left();
        }
    }

    /// L'icône dans le repère de son écran : le popover s'y ouvre.
    #[cfg(target_os = "macos")]
    pub fn anchor(&self) -> Option<tdj_platform::popover::Anchor> {
        let item = self.icon.ns_status_item()?;
        tdj_platform::macos::status_item_anchor(&item)
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn sync_left(&self) {
        let menu = self.left.slow || self.left.voice_over;
        self.left
            .menu
            .store(menu, std::sync::atomic::Ordering::Relaxed);
        self.icon.set_show_menu_on_left_click(menu);
    }
}

/// Ouvre la fenêtre de l'app, depuis l'exécutable de l'agent.
pub fn open_app() {
    if let Err(e) = tdj_platform::spawn::open_app() {
        report(format!("ouverture de l'app : {e}"));
    }
}

/// L'icône dessinée, toujours de la taille annoncée.
fn glyph(playing: bool) -> Icon {
    Icon::from_rgba(dial::pixels(ICON_SIZE, playing), ICON_SIZE, ICON_SIZE)
        .expect("une image de ICON_SIZE de côté")
}

mod dial;
#[cfg(test)]
mod tests;
