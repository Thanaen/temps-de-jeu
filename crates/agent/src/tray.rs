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
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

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
    pub fn new(lang: Lang) -> Texts {
        let catalog = match lang {
            Lang::Fr => FR,
            Lang::En => EN,
        };
        let message = |id| message(catalog, id).unwrap_or(id).to_owned();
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
            game: playing(NAME_MAX).unwrap_or_else(|| texts.idle.clone()),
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
}

impl Tray {
    /// Pose l'icône et son menu, ou rend `None` (dit sur la sortie d'erreur)
    /// là où le bureau n'a pas de zone de notification. Sous Windows et
    /// macOS, à appeler depuis la boucle d'événements de `tao`, une fois
    /// lancée.
    pub fn new(texts: Texts, doorbell: Doorbell) -> Option<Tray> {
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
        // Sous Linux, le clic principal ouvre l'app et le menu vient du clic
        // secondaire ; ailleurs le clic ouvre le menu. Un gestionnaire est
        // posé partout : sans lui, les survols s'entassent dans une file que
        // personne ne lit.
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            if cfg!(target_os = "linux") && matches!(event, TrayIconEvent::Click { .. }) {
                open_app();
            }
        }));
        let builder = TrayIconBuilder::new()
            .with_id("temps-de-jeu")
            .with_tooltip(&texts.app_name)
            .with_menu(Box::new(menu));
        let icon = match glyph(false) {
            Ok(icon) => icon,
            Err(e) => {
                report(format!("icône : {e}"));
                return None;
            }
        };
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
            let set = glyph(lines.playing)
                .map_err(|e| e.to_string())
                .and_then(|icon| {
                    #[cfg(target_os = "macos")]
                    let set = self.icon.set_icon_templated(Some(icon));
                    #[cfg(not(target_os = "macos"))]
                    let set = self.icon.set_icon(Some(icon));
                    set.map_err(|e| e.to_string())
                });
            if let Err(e) = set {
                report(format!("icône : {e}"));
            }
        }
        self.shown = Some(lines);
    }
}

/// Ouvre la fenêtre de l'app, depuis l'exécutable de l'agent.
fn open_app() {
    let opened = std::env::current_exe()
        .and_then(|exe| tdj_platform::spawn::spawn_detached(&exe, std::iter::empty::<&str>()));
    if let Err(e) = opened {
        report(format!("ouverture de l'app : {e}"));
    }
}

/// Couleurs RVBA de l'icône. Sous macOS, l'image est un gabarit : seule son
/// opacité compte, la barre des menus la colore.
#[cfg(target_os = "macos")]
const DIAL: [u8; 4] = [0, 0, 0, 255];
#[cfg(target_os = "macos")]
const LIVE: [u8; 4] = [0, 0, 0, 255];
/// Le thème de la barre est inconnu : un gris et l'orange du présent, entre
/// les tokens des deux thèmes, gardent 3:1 sur une barre claire comme sombre
/// (#F3F3F3 et #1F1F1F).
#[cfg(not(target_os = "macos"))]
const DIAL: [u8; 4] = [0x74, 0x7D, 0x87, 255];
#[cfg(not(target_os = "macos"))]
const LIVE: [u8; 4] = [0xD9, 0x56, 0x0A, 255];

fn glyph(playing: bool) -> Result<Icon, tray_icon::BadIcon> {
    Icon::from_rgba(dial_pixels(ICON_SIZE, playing), ICON_SIZE, ICON_SIZE)
}

/// Un cadran : un anneau et une aiguille. Pendant une session, l'aiguille
/// laisse place au point « En cours », plein, dans la couleur du présent : la
/// forme change, pas seulement la couleur (gabarit monochrome sous macOS).
pub fn dial_pixels(size: u32, playing: bool) -> Vec<u8> {
    let s = size as f32;
    let center = s / 2.;
    let ring_radius = s * 0.40;
    let stroke = s * 0.11;
    // Aiguille vers deux heures ; sa pointe s'arrête à plus d'un trait de
    // l'anneau, pour ne pas s'y souder à 16 px.
    let angle = std::f32::consts::FRAC_PI_6;
    let length = ring_radius - stroke * 1.9;
    let tip = (center + length * angle.cos(), center - length * angle.sin());

    let mut pixels = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let from_center = ((p.0 - center).powi(2) + (p.1 - center).powi(2)).sqrt();
            let ring = coverage((from_center - ring_radius).abs() - stroke / 2.);
            let mut pixel = [0f32; 4];
            over(&mut pixel, DIAL, ring);
            if playing {
                over(&mut pixel, LIVE, coverage(from_center - s * 0.19));
            } else {
                let hand = coverage(segment_distance(p, (center, center), tip) - stroke / 2.)
                    .max(coverage(from_center - s * 0.09));
                over(&mut pixel, DIAL, hand);
            }
            let at = ((y * size + x) * 4) as usize;
            for (out, value) in pixels[at..at + 4].iter_mut().zip(pixel) {
                *out = (value * 255.).round() as u8;
            }
        }
    }
    pixels
}

/// Part d'un pixel couverte par une forme, d'après la distance signée de
/// son centre au bord : un demi-pixel d'anticrénelage de chaque côté.
fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0., 1.)
}

fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (ab, ap) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / (ab.0 * ab.0 + ab.1 * ab.1)).clamp(0., 1.);
    ((ap.0 - t * ab.0).powi(2) + (ap.1 - t * ab.1).powi(2)).sqrt()
}

/// Compose `color`, à l'opacité `alpha`, par-dessus `pixel` (couleurs non
/// prémultipliées, de 0 à 1).
fn over(pixel: &mut [f32; 4], color: [u8; 4], alpha: f32) {
    let a = alpha * f32::from(color[3]) / 255.;
    let out_a = a + pixel[3] * (1. - a);
    if out_a <= 0. {
        return;
    }
    for c in 0..3 {
        let src = f32::from(color[c]) / 255.;
        pixel[c] = (src * a + pixel[c] * pixel[3] * (1. - a)) / out_a;
    }
    pixel[3] = out_a;
}

#[cfg(test)]
mod tests;
