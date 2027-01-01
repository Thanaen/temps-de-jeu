// Écrit docs/design/tokens.json et pkg/ui/theme/theme.blood à partir de themes.mjs et motion.json : une seule source pour les maquettes et pour l'app.
// usage : node export-tokens.mjs
import fs from 'node:fs';
import path from 'node:path';
import { cadranDark as D, cadranLight as L } from './themes.mjs';

const root = path.resolve(import.meta.dirname, '../../../..');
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
    fast_ms: D.motion.fast, base_ms: D.motion.base, pulse_cycle_ms: D.motion.pulse, pulse_cycles: 3, undo_delay_ms: 8000, tooltip_delay_ms: 400,
    ease_out: '1 - (1 - t)^5', ease_out_soft: '1 - (1 - t)^3', ease_in_out: 't < 0.5 ? 8 t^4 : 1 - (2 - 2t)^4 / 2', pulse_opacity: '1 - 0.325 * (1 - cos(6 * PI * t)), t de 0 à 1 sur 6 s',
    css_approximations: { ease_out: D.motion.easeOut, ease_out_soft: D.motion.easeOutSoft, ease_in_out: D.motion.easeInOut },
  },
  motion_recipes: M.kept.map(({ where, why, recipe, reduced }) => ({ element: where, purpose: why, recipe, reduced_motion: reduced })),
  motion_rules: M.rules.map((r) => `${r.what} ${r.why}`),
  motion_rejected: M.rejected.map((r) => `${r.what} ${r.why}`),
};
fs.writeFileSync(path.join(root, 'docs/design/tokens.json'), JSON.stringify(tokens, null, 2) + '\n');

// Les tailles viennent toutes de tokens.size : une valeur qui change là change ici.
// La fenêtre minimale donne deux constantes : sa largeur et sa hauteur.
// Restent dans tokens.json : ce que le moteur dessine lui-même (l'anneau de focus), ce que `tdj.ui.logic` compte sans le thème
// (hauteur pour cinq jeux, plancher de l'échelle) et les pas que seules les maquettes prennent.
const onlyInTokens = ['S12', 'RADIUS_FULL', 'SIZE_HOME_FIVE_GAMES_MIN_HEIGHT', 'SIZE_CHART_SCALE_FLOOR_MIN', 'SIZE_FOCUS_RING', 'SIZE_FOCUS_GAP'];
const pt = (v) => (Number.isInteger(v) ? `${v}.0` : `${v}`);
const constant = (name, v) => (onlyInTokens.includes(name) ? [] : [`pub const ${name}: f32 = ${pt(v)}`]);
const sizeConsts = Object.entries(tokens.size).flatMap(([k, v]) => {
  if (k === 'window_min') return [...constant('SIZE_WINDOW_MIN_WIDTH', v[0]), ...constant('SIZE_WINDOW_MIN_HEIGHT', v[1])];
  return constant(`SIZE_${k.toUpperCase()}`, v);
});
const consts = (prefix, table) => Object.entries(table).flatMap(([k, v]) => constant(`${prefix}${k.toUpperCase()}`, v));

// `rgba` se lit comme dans le CSS : l'alpha est le dernier octet.
const color = (c) => `ui.Color.from_rgb(0x${c.slice(1, 7).toUpperCase()}, ${c.length === 9 ? (parseInt(c.slice(7), 16) / 255).toFixed(3) : '1.0'})`;
const fields = Object.keys(colors(D));
const block = (T) => Object.entries(colors(T)).map(([k, v]) => `        ${k}: ${color(v)}`).join('\n');
const blood = `/// Thème « Cadran » de Temps de Jeu : couleurs, espacements, rayons, corps, tailles et mouvement.
/// Généré par docs/design/maquettes/src/export-tokens.mjs : ne pas modifier à la main.
namespace tdj.ui.theme

@derive(Eq)
pub struct Colors {
${fields.map((k) => `    pub ${k}: ui.Color`).join('\n')}
}

pub fn Colors.dark() -> Colors {
    Colors {
${block(D)}
    }
}

pub fn Colors.light() -> Colors {
    Colors {
${block(L)}
    }
}

${[...consts('TYPE_', D.type), ...constant('LINE_HEIGHT_TEXT', tokens.type.line_height_text)].join('\n')}

${consts('S', D.space).join('\n')}

${consts('RADIUS_', D.radius).join('\n')}

${sizeConsts.join('\n')}

pub const FAST_MS: i64 = ${D.motion.fast}
pub const BASE_MS: i64 = ${D.motion.base}
pub const PULSE_CYCLE_MS: i64 = ${tokens.motion.pulse_cycle_ms}
pub const PULSE_CYCLES: i64 = ${tokens.motion.pulse_cycles}
pub const TOOLTIP_DELAY_MS: i64 = ${tokens.motion.tooltip_delay_ms}
`;
fs.writeFileSync(path.join(root, 'pkg/ui/theme/theme.blood'), blood);
console.log(`docs/design/tokens.json et pkg/ui/theme/theme.blood écrits (${fields.length} couleurs par thème)`);
