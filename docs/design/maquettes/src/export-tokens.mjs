// Écrit tokens.json et theme.rs à partir de themes.mjs et motion.json : une seule source pour les maquettes et pour l'app.
// usage : node export-tokens.mjs <dossier de sortie>
import fs from 'node:fs';
import path from 'node:path';
import { cadranDark as D, cadranLight as L } from './themes.mjs';

const out = process.argv[2];
if (!out) { console.error('usage : node export-tokens.mjs <dossier>'); process.exit(1); }
const M = JSON.parse(fs.readFileSync(path.resolve(import.meta.dirname, 'motion.json'), 'utf8'));
const snake = (k) => k.replace(/[A-Z]/g, (m) => '_' + m.toLowerCase());
const colors = (T) => Object.fromEntries(Object.entries(T.color).flatMap(([k, v]) => (Array.isArray(v) ? v.map((c, i) => [`${snake(k)}_${i}`, c]) : [[snake(k), v]])));

const tokens = {
  $comment: 'Tokens de la direction « Cadran » pour Temps de Jeu. Généré par export-tokens.mjs : ne pas modifier à la main.',
  color: { dark: colors(D), light: colors(L) },
  font: { text: 'Instrument Sans', numeric: 'Azeret Mono', weights: { regular: 400, medium: 500, semibold: 600 }, license: 'SIL Open Font License 1.1, fontes embarquées dans l’app' },
  font_metrics: { 'Instrument Sans': { ascent: 0.97, descent: 0.25 }, 'Azeret Mono': { ascent: 0.937, descent: 0.23 } },
  type: { ...D.type, line_height_text: 1.35, line_height_numeric: 1, unit_ratio_from_32px: 0.42, unit_min: 13 },
  space: D.space,
  radius: D.radius,
  size: { control_height: 32, tab_bar_height: 52, live_strip_height: 60, page_margin: 32, column_gutter: 48, content_max_width: 1200, window_min: [820, 660], home_five_games_min_height: 740, row_program: 72, row_session_sheet: 52, row_session_history: 80, chart_height: 140, chart_bar_max_width: 64, chart_bar_max_width_history: 72, chart_scale_floor_min: 60, scrollbar_thumb: 8, scrollbar_hit: 16, toast_max_width: 480, search_field_width: 220, focus_ring: 2, focus_gap: 2 },
  motion: {
    fast_ms: D.motion.fast, base_ms: D.motion.base, pulse_cycle_ms: D.motion.pulse, pulse_cycles: 3, undo_delay_ms: 8000, click_lock_ms: 200, tooltip_delay_ms: 400,
    ease_out: '1 - (1 - t)^5', ease_out_soft: '1 - (1 - t)^3', ease_in_out: 't < 0.5 ? 8 t^4 : 1 - (2 - 2t)^4 / 2', pulse_opacity: '1 - 0.325 * (1 - cos(6 * PI * t)), t de 0 à 1 sur 6 s',
    css_approximations: { ease_out: D.motion.easeOut, ease_out_soft: D.motion.easeOutSoft, ease_in_out: D.motion.easeInOut },
  },
  motion_recipes: M.kept.map(({ where, why, recipe, reduced }) => ({ element: where, purpose: why, recipe, reduced_motion: reduced })),
  motion_rules: M.rules.map((r) => `${r.what} ${r.why}`),
  motion_rejected: M.rejected.map((r) => `${r.what} ${r.why}`),
};
fs.writeFileSync(path.join(out, 'tokens.json'), JSON.stringify(tokens, null, 2) + '\n');

// Les tailles du thème Rust viennent toutes de tokens.size : une valeur qui change là change ici.
// Deux entrées ne sont pas de simples longueurs : la fenêtre minimale (largeur, hauteur) et le plancher d'échelle des graphiques (en minutes).
const sizeConsts = Object.entries(tokens.size).flatMap(([k, v]) => {
  if (k === 'window_min') return [`    pub const WINDOW_MIN_WIDTH: Pixels = px(${v[0]}.);`, `    pub const WINDOW_MIN_HEIGHT: Pixels = px(${v[1]}.);`];
  if (k === 'chart_scale_floor_min') return [`    pub const CHART_SCALE_FLOOR_MINUTES: f32 = ${v}.;`];
  return [`    pub const ${k.toUpperCase()}: Pixels = px(${v}.);`];
}).join('\n');

// Rust compilé par tdj-ui : le fichier écrit est mis en forme par rustfmt (cargo fmt) après l'export.
const hex = (c) => `${c.length === 9 ? 'rgba' : 'rgb'}(0x${c.slice(1).toUpperCase()})`;
const fields = Object.keys(colors(D));
const block = (T) => Object.entries(colors(T)).map(([k, v]) => `            ${k}: ${hex(v)},`).join('\n');
const rs = `//! Thème « Cadran » de Temps de Jeu.
//! Généré par export-tokens.mjs depuis les tokens des maquettes : ne pas modifier à la main.
//! Compilé tel quel par le crate \`tdj-ui\` (module \`theme\`) : les deux restent un seul fichier.

use gpui::{Pixels, Rgba, px, rgb, rgba};

pub struct Colors {
${fields.map((k) => `    pub ${k}: Rgba,`).join('\n')}
}

impl Colors {
    pub fn dark() -> Self {
        Self {
${block(D)}
        }
    }

    pub fn light() -> Self {
        Self {
${block(L)}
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
${Object.entries(D.type).map(([k, v]) => `    pub const ${k.toUpperCase()}: Pixels = px(${v}.);`).join('\n')}
    pub const LINE_HEIGHT_TEXT: f32 = 1.35;
}

pub mod space {
    use super::*;
${Object.entries(D.space).map(([k, v]) => `    pub const S${k}: Pixels = px(${v}.);`).join('\n')}
}

pub mod radius {
    use super::*;
${Object.entries(D.radius).map(([k, v]) => `    pub const ${k.toUpperCase()}: Pixels = px(${v}.);`).join('\n')}
}

pub mod size {
    use super::*;
${sizeConsts}
}

pub mod motion {
    use std::time::Duration;

    pub const FAST: Duration = Duration::from_millis(${D.motion.fast});
    pub const BASE: Duration = Duration::from_millis(${D.motion.base});
    pub const PULSE_TOTAL: Duration = Duration::from_millis(${tokens.motion.pulse_cycle_ms * tokens.motion.pulse_cycles});
    pub const UNDO_DELAY: Duration = Duration::from_millis(${tokens.motion.undo_delay_ms});
    pub const CLICK_LOCK: Duration = Duration::from_millis(${tokens.motion.click_lock_ms});
    pub const TOOLTIP_DELAY: Duration = Duration::from_millis(${tokens.motion.tooltip_delay_ms});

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
`;
fs.writeFileSync(path.join(out, 'theme.rs'), rs);
console.log(`tokens.json (${Object.keys(tokens.color.dark).length} couleurs par thème) et theme.rs écrits dans ${out}`);
