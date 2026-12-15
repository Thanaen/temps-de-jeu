//! Thème « Cadran » de Temps de Jeu.
//! Généré par export-tokens.mjs depuis les tokens des maquettes : ne pas modifier à la main.
//! Compilé tel quel par le crate `tdj-ui` (module `theme`) : les deux restent un seul fichier.

use gpui::{Pixels, Rgba, px, rgb, rgba};

pub struct Colors {
    pub bg_app: Rgba,
    pub bg_surface: Rgba,
    pub bg_raised: Rgba,
    pub bg_hover: Rgba,
    pub border_subtle: Rgba,
    pub border_strong: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_tertiary: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_text: Rgba,
    pub on_accent: Rgba,
    pub data_bar: Rgba,
    pub data_bar_muted: Rgba,
    pub data_track: Rgba,
    pub heat_0: Rgba,
    pub heat_1: Rgba,
    pub heat_2: Rgba,
    pub heat_3: Rgba,
    pub heat_4: Rgba,
    pub danger: Rgba,
    pub focus_ring: Rgba,
    pub shadow: Rgba,
    pub veil: Rgba,
}

impl Colors {
    pub fn dark() -> Self {
        Self {
            bg_app: rgb(0x0D0F11),
            bg_surface: rgb(0x14171A),
            bg_raised: rgb(0x1B1F23),
            bg_hover: rgb(0x20252A),
            border_subtle: rgb(0x23282E),
            border_strong: rgb(0x39414A),
            text_primary: rgb(0xF3F5F6),
            text_secondary: rgb(0xA9B1B9),
            text_tertiary: rgb(0x868F99),
            accent: rgb(0xFF7A1A),
            accent_hover: rgb(0xFF8F3D),
            accent_text: rgb(0xFF8A33),
            on_accent: rgb(0x140A02),
            data_bar: rgb(0x66717D),
            data_bar_muted: rgb(0x3A424A),
            data_track: rgb(0x23282E),
            heat_0: rgb(0x0D0F11),
            heat_1: rgb(0x333B43),
            heat_2: rgb(0x4F5A65),
            heat_3: rgb(0x7B8793),
            heat_4: rgb(0xB4BDC6),
            danger: rgb(0xFF7B6E),
            focus_ring: rgb(0xF3F5F6),
            shadow: rgba(0x00000073),
            veil: rgba(0x00000099),
        }
    }

    pub fn light() -> Self {
        Self {
            bg_app: rgb(0xF5F6F7),
            bg_surface: rgb(0xFFFFFF),
            bg_raised: rgb(0xFFFFFF),
            bg_hover: rgb(0xECEEF0),
            border_subtle: rgb(0xE1E4E8),
            border_strong: rgb(0xC3C9D0),
            text_primary: rgb(0x101316),
            text_secondary: rgb(0x4A535D),
            text_tertiary: rgb(0x626B75),
            accent: rgb(0xC74A07),
            accent_hover: rgb(0xB04105),
            accent_text: rgb(0xB4430A),
            on_accent: rgb(0xFFFFFF),
            data_bar: rgb(0x7F8892),
            data_bar_muted: rgb(0xC3C9D0),
            data_track: rgb(0xE1E4E8),
            heat_0: rgb(0xF5F6F7),
            heat_1: rgb(0xC9CFD6),
            heat_2: rgb(0xA3ACB6),
            heat_3: rgb(0x76818D),
            heat_4: rgb(0x48525D),
            danger: rgb(0xC6281C),
            focus_ring: rgb(0x101316),
            shadow: rgba(0x10131624),
            veil: rgba(0x10131666),
        }
    }

    /// Teinte du calendrier : 0 = aucun temps de jeu (case creuse), 1 à 4 = quatre paliers égaux
    /// jusqu'à la plus grosse journée de la période, avec une échelle d'au moins 2 h.
    pub fn heat(&self, level: usize) -> Rgba {
        [
            self.heat_0,
            self.heat_1,
            self.heat_2,
            self.heat_3,
            self.heat_4,
        ][level.min(4)]
    }
}

pub fn heat_level(minutes: f32, period_max_minutes: f32) -> usize {
    if minutes <= 0.0 {
        return 0;
    }
    ((4.0 * minutes / period_max_minutes.max(120.0)).ceil() as usize).clamp(1, 4)
}

pub mod font {
    pub const TEXT: &str = "Instrument Sans";
    pub const NUMERIC: &str = "Azeret Mono";
    /// Montée et descente (fraction du corps), pour aligner les lignes de base à la main :
    /// ligne de base au-dessus du bas de la boîte = corps * ((interligne - montée - descente) / 2 + descente).
    pub const TEXT_ASCENT: f32 = 0.970;
    pub const TEXT_DESCENT: f32 = 0.250;
    pub const NUMERIC_ASCENT: f32 = 0.937;
    pub const NUMERIC_DESCENT: f32 = 0.230;
}

pub mod type_size {
    use super::*;
    pub const HERO: Pixels = px(88.);
    pub const DISPLAY: Pixels = px(40.);
    pub const H1: Pixels = px(24.);
    pub const TITLE: Pixels = px(20.);
    pub const LEAD: Pixels = px(16.);
    pub const BODY: Pixels = px(14.);
    pub const SMALL: Pixels = px(13.);
    pub const CAPTION: Pixels = px(12.);
    pub const LINE_HEIGHT_TEXT: f32 = 1.35;
}

pub mod space {
    use super::*;
    pub const S1: Pixels = px(4.);
    pub const S2: Pixels = px(8.);
    pub const S3: Pixels = px(12.);
    pub const S4: Pixels = px(16.);
    pub const S5: Pixels = px(20.);
    pub const S6: Pixels = px(24.);
    pub const S8: Pixels = px(32.);
    pub const S10: Pixels = px(40.);
    pub const S12: Pixels = px(48.);
    pub const S16: Pixels = px(64.);
}

pub mod radius {
    use super::*;
    pub const SM: Pixels = px(2.);
    pub const MD: Pixels = px(6.);
    pub const LG: Pixels = px(10.);
    pub const COVER: Pixels = px(4.);
    pub const FULL: Pixels = px(999.);
}

pub mod size {
    use super::*;
    pub const CONTROL_HEIGHT: Pixels = px(32.);
    pub const TAB_BAR_HEIGHT: Pixels = px(52.);
    pub const LIVE_STRIP_HEIGHT: Pixels = px(60.);
    pub const PAGE_MARGIN: Pixels = px(32.);
    pub const COLUMN_GUTTER: Pixels = px(48.);
    pub const CONTENT_MAX_WIDTH: Pixels = px(1200.);
    pub const WINDOW_MIN_WIDTH: Pixels = px(820.);
    pub const WINDOW_MIN_HEIGHT: Pixels = px(660.);
    pub const HOME_FIVE_GAMES_MIN_HEIGHT: Pixels = px(740.);
    pub const ROW_PROGRAM: Pixels = px(72.);
    pub const ROW_SESSION_SHEET: Pixels = px(52.);
    pub const ROW_SESSION_HISTORY: Pixels = px(80.);
    pub const CHART_HEIGHT: Pixels = px(140.);
    pub const CHART_BAR_MAX_WIDTH: Pixels = px(64.);
    pub const CHART_BAR_MAX_WIDTH_HISTORY: Pixels = px(72.);
    pub const CHART_SCALE_FLOOR_MINUTES: f32 = 60.;
    pub const SCROLLBAR_THUMB: Pixels = px(8.);
    pub const SCROLLBAR_HIT: Pixels = px(16.);
    pub const TOAST_MAX_WIDTH: Pixels = px(480.);
    pub const SEARCH_FIELD_WIDTH: Pixels = px(220.);
    pub const FOCUS_RING: Pixels = px(2.);
    pub const FOCUS_GAP: Pixels = px(2.);
}

pub mod motion {
    use std::time::Duration;

    pub const FAST: Duration = Duration::from_millis(120);
    pub const BASE: Duration = Duration::from_millis(200);
    pub const PULSE_TOTAL: Duration = Duration::from_millis(6000);
    pub const UNDO_DELAY: Duration = Duration::from_millis(8000);
    pub const CLICK_LOCK: Duration = Duration::from_millis(200);
    pub const TOOLTIP_DELAY: Duration = Duration::from_millis(400);

    /// Entrées et ouvertures de 200 ms.
    pub fn ease_out(t: f32) -> f32 {
        1.0 - (1.0 - t).powi(5)
    }

    /// Tout ce qui dure 120 ms.
    pub fn ease_out_soft(t: f32) -> f32 {
        1.0 - (1.0 - t).powi(3)
    }

    /// Repli d'une ligne déjà visible.
    pub fn ease_in_out(t: f32) -> f32 {
        if t < 0.5 {
            8.0 * t.powi(4)
        } else {
            1.0 - (2.0 - 2.0 * t).powi(4) / 2.0
        }
    }

    /// Point « En cours » : trois battements entre 1 et 0,35 sur 6 s, t de 0 à 1, puis fixe.
    pub fn pulse_opacity(t: f32) -> f32 {
        1.0 - 0.325 * (1.0 - (6.0 * std::f32::consts::PI * t).cos())
    }
}
