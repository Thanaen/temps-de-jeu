// Direction A « Cadran » : tous les écrans. Chaque valeur de style vient des tokens.
import { h, t, row, col, icon, dur, durAria, hm, grp, groups, plural, contrast, midTrunc, ord } from './lib.mjs';
import { cover, monogram, liveDot } from './components.mjs';
import { games, now, library, sheet, month, unknown, settingsData, weekView, yearView, dismissed } from './data.mjs';

const F = { home: 'Main.dc.html', history: 'A-Historique.dc.html', games: 'A-Jeux.dc.html', game: 'A-Fiche-jeu.dc.html', unknown: 'A-Non-reconnus.dc.html', settings: 'A-Reglages.dc.html', dismissed: 'A-Programmes-ecartes.dc.html' };
const NB = ' ';

// ── Primitives ────────────────────────────────────────────────────────────
const text = (T, size, extra = {}) => ({ fontFamily: T.font.text, fontSize: T.type[size], lineHeight: 1.35, ...extra });
const container = (pad) => ({ maxWidth: 1200, width: '100%', margin: '0 auto', boxSizing: 'border-box', padding: pad });
// Deux colonnes : mêmes proportions sur tous les écrans, pour que la colonne de droite démarre au même endroit.
const LEFT = { flex: '1.2 1 360px', minWidth: 0 };
const RIGHT = { flex: '1 1 320px', minWidth: 0 };
const twoCols = (T, ...c) => h('div', { display: 'flex', flexWrap: 'wrap', gap: `${T.space[8]}px ${T.space[12]}px`, alignItems: 'flex-start' }, ...c);

// Durée : chiffres en fonte numérique, unité en fonte de texte. Elle ne se coupe et ne rétrécit jamais.
export function D(T, min, size, { weight = 400, color = T.color.textPrimary, unitColor = T.color.textSecondary, optical = false } = {}) {
  const { h: hh, m } = hm(min);
  const big = size >= 32;
  const unit = big ? Math.max(T.type.small, Math.round(size * 0.42)) : size;
  const gap = big ? Math.round(size * 0.12) : Math.max(2, Math.round(size * 0.2));
  const num = (s) => h('span', { fontFamily: T.font.num, fontSize: size, fontWeight: weight, lineHeight: 1, color }, t(s));
  const u = (s) => h('span', { fontFamily: T.font.text, fontSize: unit, fontWeight: 500, lineHeight: 1, color: unitColor }, t(s));
  const big3 = (n) => (n < 1000 ? num(String(n)) : h('span', { display: 'inline-flex', alignItems: 'baseline', gap: Math.max(2, Math.round(size * 0.16)) }, ...groups(n).map(num)));
  const sub = min > 0 && min < 1;
  const parts = sub ? [u('moins de'), num('1'), u('min')] : hh > 0 ? [big3(hh), u('h'), num(String(m).padStart(2, '0'))] : [num(String(m)), u('min')];
  // Correction optique : le « 1 » de la fonte numérique a plus de blanc à gauche que les autres chiffres.
  const lead = String(hh > 0 ? hh : m)[0];
  const shift = optical && !sub ? -Math.round(size * (lead === '1' ? 0.07 : 0.045)) : undefined;
  return h('span', { $: { 'aria-label': durAria(min) }, display: 'inline-flex', alignItems: 'baseline', gap, whiteSpace: 'nowrap', flex: 'none', marginLeft: shift }, ...parts);
}
// Durée en heures entières (temps importé d'un launcher).
const hoursOnly = (n) => `${grp(n)}${NB}h`;
// Comparaison en mots. Rien si la période précédente n'existe pas ou si les deux sont à zéro.
export function compare(cur, prev, than) {
  if (prev === null || prev === undefined || (cur === 0 && prev === 0)) return null;
  if (Math.abs(cur - prev) < 1) return `Autant ${than}`;
  return `${dur(Math.abs(cur - prev))} de ${cur > prev ? 'plus' : 'moins'} ${than}`;
}
const others = (n) => (n === 1 ? `1${NB}autre jeu` : `${grp(n)}${NB}autres jeux`);
const ellipsis = { whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis', minWidth: 0 };
const emptyNote = (T, s) => h('p', { margin: 0, maxWidth: 640, ...text(T, 'body', { lineHeight: 1.5, color: T.color.textSecondary }) }, t(s));
// Suite d'informations séparées par un point médian, avec le même écart partout.
const dots = (T, parts, extra = {}) => h('div', { display: 'flex', flexWrap: 'wrap', alignItems: 'baseline', ...text(T, 'small', { color: T.color.textSecondary }), ...extra },
  ...parts.filter(Boolean).flatMap((p, i) => [i > 0 && h('span', { $: { 'aria-hidden': 'true' }, margin: '0 6px' }, t('·')), h('span', {}, t(p))]));
const pageTitle = (T, s) => h('h1', { margin: 0, ...text(T, 'title', { fontWeight: 600, lineHeight: 1.2 }) }, t(s));
const titleRow = (...c) => row({ justifyContent: 'space-between', gap: 16, flexWrap: 'wrap', minHeight: 32 }, ...c);
const link = (T, href, s, ic = 'chevronRight') => h('a', { $: { href }, alignSelf: 'flex-start', display: 'inline-flex', alignItems: 'center', gap: T.space[1], minHeight: 32, textDecoration: 'none', whiteSpace: 'nowrap', ...text(T, 'small', { fontWeight: 500, color: T.color.textSecondary }) }, t(s), icon(ic, 14));
const backLink = (T, href, s) => h('a', { $: { href }, display: 'inline-flex', alignItems: 'center', gap: T.space[2], alignSelf: 'flex-start', minHeight: 32, textDecoration: 'none', ...text(T, 'small', { fontWeight: 500, color: T.color.textSecondary }) }, icon('back', 16), t(s));

// Anneau de focus clavier : deux ombres étalées, la première de la couleur du fond. Pas d'outline (absent de GPUI).
export const focusRing = (T, bg = T.color.bgApp) => `0 0 0 2px ${bg}, 0 0 0 4px ${T.color.focusRing}`;

export const label = (T, s, extra = {}, title) => h('div', { ...(title ? { $: { title } } : {}), ...text(T, 'body', { fontWeight: 500, color: T.color.textSecondary, ...extra }) }, t(s));

export function button(T, kind, content, { ic, href, aria, tip, pressed, state, on, describedBy } = {}) {
  const C = T.color;
  const kinds = {
    primary: { background: state === 'hover' ? C.accentHover : C.accent, color: C.onAccent, border: `1px solid ${state === 'hover' ? C.accentHover : C.accent}` },
    secondary: { background: state === 'active' ? C.borderStrong : state === 'hover' ? C.bgHover : C.bgRaised, color: C.textPrimary, border: `1px solid ${C.borderStrong}` },
    ghost: { background: state === 'active' ? C.borderStrong : state === 'hover' ? C.bgHover : 'transparent', color: state === 'active' ? C.textPrimary : C.textSecondary, border: '1px solid transparent' },
    danger: { background: state === 'hover' ? C.bgHover : 'transparent', color: C.danger, border: `1px solid ${C.borderStrong}` },
  };
  const iconOnly = !content;
  const style = { display: 'inline-flex', alignItems: 'center', justifyContent: 'center', gap: T.space[2], height: 32, minWidth: 32, boxSizing: 'border-box', padding: iconOnly ? 0 : `0 ${T.space[3]}px`, borderRadius: T.radius.md, cursor: 'pointer', textDecoration: 'none', whiteSpace: 'nowrap', flex: 'none', ...text(T, 'small', { fontWeight: 500, lineHeight: 1 }), ...kinds[kind], ...(state === 'focus' ? { boxShadow: focusRing(T, on) } : {}), ...(state === 'disabled' ? { opacity: 0.45, cursor: 'default', ...(kind === 'danger' ? { color: C.textPrimary } : {}) } : {}) }; // désactivé, le rouge à 45 % serait le texte le plus pâle de l'écran
  const attrs = { ...(aria ? { 'aria-label': aria } : {}), ...(tip || (aria && iconOnly) ? { title: tip || aria } : {}), ...(pressed !== undefined ? { 'aria-pressed': String(pressed) } : {}), ...(describedBy ? { 'aria-describedby': describedBy } : {}) };
  const kids = [ic && icon(ic, 16), content && t(content)];
  return href ? h('a', { $: { href, ...attrs }, ...style }, ...kids) : h('button', { $: { type: 'button', ...attrs, ...(state === 'disabled' ? { disabled: '' } : {}) }, ...style }, ...kids);
}

// Sélecteur : le segment actif se lit sans la couleur du texte (fond plus clair et contour). Cible de 32 px de haut.
export function segmented(T, options, active, ariaLabel, focusIndex = -1) {
  const C = T.color;
  return h('div', { $: { role: 'group', 'aria-label': ariaLabel }, display: 'inline-flex', background: C.bgRaised, border: `1px solid ${C.borderSubtle}`, borderRadius: T.radius.md, flex: 'none' },
    ...options.map((o, i) => h('button', { $: { type: 'button', 'aria-pressed': String(i === active) }, height: 30, boxSizing: 'border-box', padding: `0 ${T.space[3]}px`, border: `1px solid ${i === active ? C.dataBar : 'transparent'}`, borderRadius: T.radius.md - 1, cursor: 'pointer', background: i === active ? C.borderStrong : 'transparent', color: i === active ? C.textPrimary : C.textSecondary, whiteSpace: 'nowrap', ...(i === focusIndex ? { position: 'relative', boxShadow: `0 0 0 2px ${C.focusRing}` } : {}), ...text(T, 'small', { fontWeight: 500, lineHeight: 1 }) }, t(o))));
}

// Bascule : pas d'accent (réservé au présent). Activée = piste claire, pastille sombre. Cible de 44 × 32.
export function toggle(T, on, ariaLabel, opts = false) {
  const { focus = false, disabled = false, describedBy } = typeof opts === 'object' ? opts : { focus: opts };
  const C = T.color;
  // Inactive (le réglage ne dépend plus de l'app) : piste vide, contour gardé, pastille au niveau du texte des boutons désactivés (text_primary à 45 %). Elle reste atteignable au clavier, pour que sa description soit lue, mais ne change pas d'état.
  return h('button', { $: { type: 'button', role: 'switch', 'aria-checked': String(on), 'aria-label': ariaLabel, ...(describedBy ? { 'aria-describedby': describedBy } : {}), ...(disabled ? { 'aria-disabled': 'true' } : {}) }, display: 'inline-flex', alignItems: 'center', justifyContent: 'center', width: 44, height: 32, marginRight: -2, padding: 0, border: 'none', background: 'transparent', cursor: disabled ? 'default' : 'pointer', flex: 'none' },
    h('span', { position: 'relative', display: 'block', width: 40, height: 24, boxSizing: 'border-box', borderRadius: T.radius.full, border: `1px solid ${on ? C.textPrimary : C.borderStrong}`, background: on ? C.textPrimary : disabled ? 'transparent' : C.bgRaised, ...(focus ? { boxShadow: focusRing(T) } : {}) },
      h('span', { position: 'absolute', top: 3, left: on ? 19 : 3, width: 16, height: 16, borderRadius: '50%', background: on ? C.bgApp : disabled ? C.textPrimary : C.textSecondary, ...(disabled ? { opacity: 0.45 } : {}) })));
}

const gameCover = (T, id, w) => (games[id].noCover ? monogram(T, games[id].name, w) : cover(id, w, T.radius.cover, T.color.borderSubtle));
// #115 : teinte d'un jeu. L'app la calcule une fois, au téléchargement de la jaquette : couleur la plus chromatique pondérée par sa surface
// (ici : fond c1 ≈ 75 %, motif c2 ≈ 25 %) ; sous 0,04 de chroma, la jaquette est neutre. Le thème la ramène ensuite à une même clarté
// (OKLCH L 0,72 en sombre, 0,59 en clair), chroma entre 0,07 et 0,11. Garde de l'accent : une teinte à moins de 25° de l'orange
// est ramenée à 0,07 de chroma et assombrie (brun rouille), jamais orange vif. Jeu sans jaquette ou jaquette sous 0,07 de chroma : palette fixe
// sans orange ni jaune, choisie par l'identifiant du jeu. Deux jeux trop proches (ΔE < 0,08 sur la couleur affichée, < 0,05 pour un deutéranope,
// gris compris) : le moins joué change de clarté, puis prend la palette. Le gris reste à « autres jeux ». Règles : crates/ui/src/tint.rs.
const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const unlin = (c) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);
function oklch(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => lin(parseInt(hex.slice(i, i + 2), 16) / 255));
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), q = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * q, A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * q, B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * q;
  return { L, C: Math.hypot(A, B), H: ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360 };
}
function toRgb({ L, C, H }) {
  const a = C * Math.cos((H * Math.PI) / 180), b = C * Math.sin((H * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, q = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * q, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * q, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * q];
}
function hexOf(c) {
  let k = { ...c };
  while (toRgb(k).some((v) => v < 0 || v > 1) && k.C > 0.005) k = { ...k, C: k.C - 0.005 };
  return '#' + toRgb(k).map((v) => Math.round(unlin(Math.min(1, Math.max(0, v))) * 255).toString(16).padStart(2, '0')).join('');
}
const dE = (x, y) => { const p = (c) => [c.L, c.C * Math.cos((c.H * Math.PI) / 180), c.C * Math.sin((c.H * Math.PI) / 180)]; const [a, b] = [p(x), p(y)]; return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]); };
const FALLBACK_H = [200, 265, 350, 150, 320, 235];
// Vu par un deutéranope (Machado, Oliveira et Fernandes, 2009, sévérité 1).
const DEUTAN = [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.01182, 0.04294, 0.968881]];
const deutan = (hex) => { const v = [1, 3, 5].map((i) => lin(parseInt(hex.slice(i, i + 2), 16) / 255)); return '#' + DEUTAN.map((r) => Math.round(unlin(Math.min(1, Math.max(0, r[0] * v[0] + r[1] * v[1] + r[2] * v[2]))) * 255).toString(16).padStart(2, '0')).join(''); };
// Deux jeux restent distincts sur la couleur affichée (ΔE OKLab ≥ 0,08), et pour un deutéranope (≥ 0,05).
const apart = (hex, taken) => taken.every((t) => dE(oklch(t), oklch(hex)) >= 0.08 && dE(oklch(deutan(t)), oklch(deutan(hex))) >= 0.05);
export function coverColor(id) {
  const g = games[id];
  if (!g || g.noCover) return null;
  const best = [[g.c1, 0.75], [g.c2, 0.25]].map(([c, w]) => ({ ...oklch(c), w })).sort((x, y) => y.C * y.w - x.C * x.w)[0];
  return best.C < 0.04 ? null : best;
}
export function assignTints(T, ids) {
  const dark = contrast(T.color.bgApp, '#000000') < contrast(T.color.bgApp, '#FFFFFF');
  const accentH = oklch(T.color.accent).H;
  const L = dark ? 0.72 : 0.59, out = {}, taken = [];
  for (const id of ids) {
    const src = coverColor(id);
    const hash = [...id].reduce((a, ch) => (a * 31 + ch.charCodeAt(0)) >>> 0, 7);
    // Palette de repli : on part de la teinte donnée par l'identifiant (stable d'une semaine à l'autre).
    const fall = FALLBACK_H.map((_, k) => ({ L, C: 0.11, H: FALLBACK_H[(hash + k) % FALLBACK_H.length] }));
    const shifted = (c) => [0, -0.12, 0.12].map((dl) => ({ ...c, L: c.L + dl }));
    // Jaquette assez colorée (chroma 0,07 au moins) : sa teinte, chroma ramenée entre 0,07 et 0,11.
    let own = src && src.C >= 0.07 ? { L, C: Math.min(0.11, Math.max(0.07, src.C)), H: src.H } : null;
    // Près de l'orange : chroma 0,07 et un peu plus sombre, pour une terre cuite plutôt qu'un orange.
    if (own && Math.min(Math.abs(own.H - accentH), 360 - Math.abs(own.H - accentH)) < 25) own = { ...own, C: Math.min(own.C, 0.07), L: own.L - 0.04 };
    // Sa couleur, plus claire ou plus sombre, puis la palette ; sans couleur à lui, la palette, puis sa teinte plus claire ou plus sombre.
    const candidates = (own ? [...shifted(own), ...fall] : [...fall, ...shifted(fall[0])]).map(hexOf);
    const hex = candidates.find((x) => apart(x, taken)) || candidates[0];
    taken.push(hex);
    out[id] = hex;
  }
  return out;
}
const gameName = (T, id, size = 'lead', weight = 500) => h('span', { $: { title: games[id].name }, ...text(T, size, { fontWeight: weight, color: T.color.textPrimary, ...ellipsis }) }, t(games[id].name));

// ── Structure commune ─────────────────────────────────────────────────────
export function topBar(T, active, { unknownCount = now.unknownCount } = {}) {
  const C = T.color;
  const tab = (name, href) => {
    const on = name === active;
    return h('a', { $: { href, ...(on ? { 'aria-current': 'page' } : {}) }, display: 'flex', alignItems: 'center', height: 52, boxSizing: 'border-box', padding: `0 ${T.space[2]}px`, borderBottom: `2px solid ${on ? C.textPrimary : 'transparent'}`, borderTop: '2px solid transparent', textDecoration: 'none', ...text(T, 'body', { fontWeight: 500, color: on ? C.textPrimary : C.textSecondary }) }, t(name));
  };
  return h('div', { borderBottom: `1px solid ${C.borderSubtle}`, background: C.bgApp },
    h('nav', { $: { 'aria-label': 'Navigation principale' }, display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: `0 ${T.space[4]}px`, ...container(`0 ${T.space[8]}px`) },
      row({ gap: T.space[2], marginLeft: -T.space[2] }, tab('Accueil', F.home), tab('Historique', F.history), tab('Jeux', F.games)),
      row({ gap: T.space[3] },
        unknownCount > 0 && h('a', { $: { href: F.unknown }, display: 'flex', alignItems: 'center', gap: T.space[1], minHeight: 32, textDecoration: 'none', ...text(T, 'small', { fontWeight: 500, color: C.textSecondary }) }, t(plural(unknownCount, 'programme non reconnu', 'programmes non reconnus')), icon('chevronRight', 14)),
        h('a', { $: { href: F.settings, 'aria-label': 'Réglages', title: 'Réglages', ...(active === 'Réglages' ? { 'aria-current': 'page' } : {}) }, display: 'flex', alignItems: 'center', justifyContent: 'center', width: 32, height: 32, borderRadius: T.radius.md, color: active === 'Réglages' ? C.textPrimary : C.textSecondary, background: active === 'Réglages' ? C.bgRaised : 'transparent' }, icon('settings', 18)),
      )));
}

// Bandeau toujours présent, hauteur fixe : rien ne bouge quand un jeu démarre ou s'arrête.
export function liveStrip(T, playing) {
  const C = T.color;
  const inner = playing
    ? [liveDot(T), h('span', text(T, 'small', { fontWeight: 600, color: C.accentText, whiteSpace: 'nowrap', flex: 'none' }), t('En cours')),
       h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, gameCover(T, playing.game, 28)),
       gameName(T, playing.game, 'lead', 600),
       D(T, playing.sessionMin, T.type.lead, { weight: 500 }),
       h('span', text(T, 'small', { color: C.textSecondary, whiteSpace: 'nowrap', flex: 'none' }), t(`depuis ${playing.since}`))]
    : [h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 8, height: 8, borderRadius: '50%', background: C.dataBar, flex: 'none' }),
       h('span', text(T, 'small', { fontWeight: 600, color: C.textPrimary }), t('Suivi actif')),
       h('span', text(T, 'small', { color: C.textSecondary }), t('Aucun jeu en cours'))];
  const style = { display: 'flex', alignItems: 'center', gap: T.space[3], height: 60, textDecoration: 'none', ...container(`0 ${T.space[8]}px`) };
  return h('div', { borderBottom: `1px solid ${C.borderSubtle}`, background: C.bgSurface },
    playing ? h('a', { $: { href: F.game }, ...style }, ...inner) : h('div', { $: { role: 'status' }, ...style }, ...inner));
}

export function shell(T, active, playing, ...content) {
  const opts = content[0] && typeof content[0] === 'object' ? content.shift() : {};
  return col({ position: 'relative', minHeight: '100vh', background: T.color.bgApp, color: T.color.textPrimary, fontFamily: T.font.text }, topBar(T, active, opts.topBar), liveStrip(T, playing), ...content);
}

// Message d'annulation, ancré en bas de la fenêtre.
// Sans action (« Toutes les données ont été effacées. »), le message n'a pas de bouton et ses marges sont égales.
export const toast = (T, message, { action = 'Annuler' } = {}) => h('div', { position: 'absolute', left: 0, right: 0, bottom: T.space[6], pointerEvents: 'none' }, h('div', { display: 'flex', justifyContent: 'flex-start', ...container(`0 ${T.space[8]}px`) },
  h('div', { $: { role: 'status' }, display: 'inline-flex', alignItems: 'center', gap: T.space[4], maxWidth: 480, minHeight: 50, boxSizing: 'border-box', padding: action ? `${T.space[2]}px ${T.space[2]}px ${T.space[2]}px ${T.space[4]}px` : `${T.space[2]}px ${T.space[4]}px`, background: T.color.bgRaised, border: `1px solid ${T.color.borderStrong}`, borderRadius: T.radius.md, boxShadow: `0 8px 24px ${T.color.shadow}`, pointerEvents: 'auto' },
    h('span', text(T, 'small', { color: T.color.textPrimary, lineHeight: 1.4 }), t(message)), action && button(T, 'secondary', action))));

// ── Graphique en barres (jours, semaines ou mois) ─────────────────────────
// La valeur est écrite au-dessus de chaque barre. L'échelle est donnée par la plus haute barre, avec un plancher d'une heure :
// une minute isolée ne remplit pas le graphique. La hauteur est fixe : rien ne saute quand la première minute arrive.
// compact (douze barres) : la place manque pour « 744 h 00 » douze fois. La valeur s'écrit en heures arrondies, sans unité (« 49 », « < 1 », « 0 ») ; l'unité est dite une fois au-dessus du graphique,
// la valeur exacte reste dans l'infobulle et dans le texte lu par un lecteur d'écran.
// Par élément : today/current (accent), selected (jour affiché), hover et focus (planche Composants seulement).
const FULL_DAY = { 'lun.': 'lundi', 'mar.': 'mardi', 'mer.': 'mercredi', 'jeu.': 'jeudi', 'ven.': 'vendredi', 'sam.': 'samedi', 'dim.': 'dimanche' };
// Dès qu'une colonne atteint 100 h, les valeurs s'écrivent en heures arrondies, sans unité, comme sur le graphique des douze mois ; sinon, au-dessus d'une barre de moins d'une minute : « < 1 min ».
// `caption` (« Par jour, en heures ») est alors écrit au-dessus du graphique, à la place de la marge : rien ne se décale (voir `roundedHours`).
export const roundedHours = (items, compact = false) => compact || items.some((d) => (d.min || 0) >= 6000);
// split (#115) : { byGame: [{ game, days }], tints } découpe chaque barre par jeu, du plus joué de la semaine (en bas) au moins joué,
// chaque segment à la teinte de son jeu. L'orange quitte les barres : aujourd'hui est marqué par un trait orange de 3 px, 2 px sous l'axe.
const SEG_GAP = 2;
// Segments d'un jour : chaque jeu de la liste visible (« Les plus joués ») a le sien, d'au moins 3 px ; les jeux hors de la liste
// se regroupent en un seul segment gris, en haut : le gris veut dire « et N autres jeux », rien d'autre.
export function daySegments(d, i, split) {
  const all = split.byGame.map((g) => ({ game: g.game, min: g.days[i] || 0 })).filter((p) => p.min > 0);
  const own = all.filter((p) => split.tints[p.game]);
  const folded = all.filter((p) => !own.includes(p));
  const rest = folded.length ? d.min - own.reduce((a, p) => a + p.min, 0) : 0;
  return { own, folded, rest };
}
const restName = (folded, alone) => (folded.length === 1 ? games[folded[0].game].name : alone ? plural(folded.length, 'jeu', 'jeux') : others(folded.length));
function splitBar(T, d, i, split, capW, barH, hot) {
  const C = T.color;
  const { own, folded, rest } = daySegments(d, i, split);
  const parts = [...own.map((p) => ({ ...p, title: `${games[p.game].name}${NB}: ${dur(p.min)}` })), ...(rest > 0.5 ? [{ game: null, min: rest, title: `${restName(folded, own.length === 0)}${NB}: ${dur(rest)}` }] : [])];
  // Une barre courte ne grandit pas : elle garde ses premiers jeux et réunit les suivants en un segment gris, sans texte à lui dans l’infobulle.
  const fit = Math.max(1, Math.floor((barH + SEG_GAP) / (3 + SEG_GAP)));
  if (parts.length > fit) { const rest = parts.splice(fit - 1); parts.push({ game: null, min: rest.reduce((a, p) => a + p.min, 0), title: '' }); }
  // 3 px par segment d'abord, puis le reste au prorata (plus forts restes) : les segments font exactement la barre, jamais plus.
  const room = barH - SEG_GAP * (parts.length - 1);
  const free = room - 3 * parts.length;
  const share = parts.map((p) => (p.min / d.min) * free);
  const px = share.map(Math.floor);
  const order = share.map((v, k) => [v - px[k], k]).sort((a, b) => b[0] - a[0]);
  for (let k = 0; k < free - px.reduce((a, v) => a + v, 0); k++) px[order[k][1]] += 1;
  const segs = parts.map((p, k) => ({ ...p, px: 3 + px[k] }));
  const color = (p) => {
    const tint = p.game && split.tints[p.game];
    return tint || C.dataBar;
  };
  const n = segs.length;
  return h('div', { $: { class: 'bar' }, ...capW, height: barH, display: 'flex', flexDirection: 'column-reverse', gap: SEG_GAP },
    ...segs.map((p, k) => h('div', { $: p.title ? { title: p.title } : {}, height: p.px, flex: 'none', background: color(p), borderRadius: k === n - 1 ? `${T.radius.sm}px ${T.radius.sm}px 0 0` : 0 })));
}
export function bars(T, items, { height = 140, ariaLabel, maxBarW = 64, compact = false, slots = 0, padStart = false, caption = '', split = null } = {}) {
  const C = T.color;
  const rounded = roundedHours(items, compact);
  const max = Math.max(60, ...items.map((d) => d.min || 0));
  const gap = compact ? T.space[1] : T.space[2];
  const colStyle = { flex: '1 1 0', minWidth: 0 };
  const capW = { width: '100%', maxWidth: maxBarW, alignSelf: 'center' };
  const pad = Array.from({ length: Math.max(0, slots - items.length) }, () => h('span', colStyle));
  const name = (d) => d.full || FULL_DAY[d.d] || d.d || d.w;
  const top = `${T.radius.sm}px ${T.radius.sm}px 0 0`;
  const cells = items.map((d, i) => {
    const hot = d.today || d.current;
    const val = d.min === null ? '' : !rounded ? (d.min > 0 && d.min < 1 ? `<${NB}1${NB}min` : dur(d.min)) : d.min === 0 ? '0' : d.min < 30 ? `<${NB}1` : grp(Math.round(d.min / 60));
    const fill = hot ? C.accent : C.dataBar;
    const barH = d.min ? Math.max(3, Math.round((d.min / max) * height)) : 0;
    // Jour affiché : même signe que dans le calendrier, 2 px de text_primary puis 1 px de fond autour de la teinte.
    const bar = d.min === null ? '' : d.min === 0 && !d.selected
      ? h('div', { ...capW, height: 2, background: hot ? C.accent : C.dataBarMuted })
      : d.selected
        ? h('div', { ...capW, height: (barH || 2) + 3, boxSizing: 'border-box', display: 'flex', padding: '1px 1px 0', border: `2px solid ${C.textPrimary}`, borderBottom: 'none', borderRadius: `${T.radius.sm + 3}px ${T.radius.sm + 3}px 0 0` }, h('div', { $: { class: 'bar' }, flex: 1, background: d.min === 0 && !hot ? C.dataBarMuted : fill, borderRadius: top }))
        : split && d.min > 0 ? splitBar(T, d, i, split, capW, barH, hot)
        : h('div', { $: { class: 'bar' }, ...capW, height: barH, background: fill, borderRadius: top });
    return col({ ...(d.min === null ? {} : { $: { title: `${name(d)} : ${dur(d.min)}` } }), ...colStyle, alignSelf: 'stretch', justifyContent: 'flex-end', alignItems: 'stretch', gap: T.space[1], ...(d.hover ? { background: C.bgHover, borderRadius: top } : {}) },
      h('span', { display: 'flex', justifyContent: 'center', minHeight: 16, whiteSpace: 'nowrap', ...text(T, 'caption', { lineHeight: 1.3, fontWeight: hot || d.selected ? 600 : 400, color: hot || d.selected ? C.textPrimary : C.textSecondary, fontVariantNumeric: 'tabular-nums' }) }, t(val)),
      bar);
  });
  const mark = !!split;
  const labels = items.map((d) => { const strong = d.today || d.current || d.selected; return h('span', { ...colStyle, display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2 },
    mark && h('span', { $: { 'aria-hidden': 'true' }, ...capW, height: 3, marginTop: 2, background: d.today ? C.accent : 'transparent', borderRadius: 1 }),
    h('span', { whiteSpace: 'nowrap', padding: '2px 4px', borderRadius: T.radius.sm, ...(d.focus ? { boxShadow: focusRing(T) } : {}), ...text(T, 'caption', { fontWeight: strong ? 600 : 400, color: strong ? C.textPrimary : C.textTertiary }) }, t(d.d || d.w))); });
  // Lu à voix haute : jour, total, puis les jeux du plus joué au moins joué ce jour-là, comme les segments (« dont A : 1 heure et B : 30 minutes »).
  const andList = (xs) => (xs.length < 2 ? xs.join('') : `${xs.slice(0, -1).join(', ')} et ${xs[xs.length - 1]}`);
  const parts = (d, i) => {
    const { own, folded, rest } = daySegments(d, i, split);
    if (own.length === 0 && folded.length > 1) return `, sur ${plural(folded.length, 'jeu', 'jeux')}`;
    const named = own.map((p) => ({ s: `${games[p.game].name}${NB}: ${durAria(p.min)}`, min: p.min }));
    if (rest > 0.5) named.push({ s: `${restName(folded, own.length === 0)}${NB}: ${durAria(rest)}`, min: rest, last: true });
    const one = own.length + folded.length === 1;
    return one ? `, sur ${games[(own[0] || folded[0]).game].name}` : `, dont ${andList(named.sort((a, b) => (a.last ? 1 : b.last ? -1 : b.min - a.min)).map((x) => x.s))}`;
  };
  const spoken = items.map((d, i) => [d, i]).filter(([d]) => d.min !== null).map(([d, i]) => `${name(d)}${NB}: ${durAria(d.min)}${d.today ? ' (aujourd’hui)' : ''}${d.selected ? ' (jour affiché)' : ''}${split && d.min > 0 ? parts(d, i) : ''}`).join(split ? `${NB}; ` : ', ');
  return col({ gap: T.space[1] },
    rounded && !compact && caption && h('span', { minHeight: 16, marginBottom: T.space[2], ...text(T, 'caption', { color: C.textTertiary }) }, t(caption)),
    h('div', { $: { role: 'img', 'aria-label': `${ariaLabel}. ${spoken}` }, display: 'flex', alignItems: 'flex-end', gap, height: height + 24, borderBottom: `1px solid ${C.borderStrong}` }, ...(padStart ? [...pad, ...cells] : [...cells, ...pad])),
    h('div', { $: { 'aria-hidden': 'true' }, display: 'flex', gap }, ...(padStart ? [...pad, ...labels] : [...labels, ...pad])));
}

// ── Lignes de jeu ─────────────────────────────────────────────────────────
// Clic : fiche du jeu. Clic droit, ou « … » au survol et au focus : menu Corriger (voir la planche Composants).
// Le bouton « … » a sa place réservée entre le nom et la durée : rien ne se décale quand il apparaît.
export const moreSlot = (T, shown, name) => h('span', { $: shown ? {} : { 'aria-hidden': 'true' }, display: 'flex', alignItems: 'center', width: 32, height: 0, flex: 'none' }, shown && button(T, 'ghost', '', { ic: 'more', aria: name ? `Corriger ${name}` : 'Corriger', tip: 'Corriger' }));
// « et N autres jeux » déplie la liste sur place (la page s'allonge) ; « Réduire la liste » la referme. Pas de nouvel écran.
const expander = (T, s, open) => h('button', { $: { type: 'button', 'aria-expanded': String(open) }, alignSelf: 'flex-start', display: 'inline-flex', alignItems: 'center', gap: T.space[1], minHeight: 32, padding: 0, border: 'none', background: 'transparent', cursor: 'pointer', whiteSpace: 'nowrap', ...text(T, 'small', { fontWeight: 500, color: T.color.textSecondary }) }, t(s), icon(open ? 'chevronUp' : 'chevronDown', 14));
function rankList(T, all, top, period = 'cette semaine', expanded = false, split = null) {
  const C = T.color;
  const list = expanded ? all : all.slice(0, top);
  const rest = all.length - Math.min(top, all.length);
  const max = Math.max(1, list[0].min);
  return col({},
    h('ol', { listStyle: 'none', margin: 0, padding: 0, display: 'flex', flexDirection: 'column' }, ...list.map((it, i) => h('li', { borderTop: i ? `1px solid ${C.borderSubtle}` : 'none' },
      h('a', { $: { href: F.game }, display: 'flex', alignItems: 'center', gap: T.space[4], padding: `${T.space[2] + 2}px 0`, textDecoration: 'none' },
        h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, gameCover(T, it.game, 40)),
        col({ gap: T.space[2], flex: 1, minWidth: 0 },
          row({ gap: T.space[2], alignItems: 'baseline' }, h('span', { flex: 1, minWidth: 0, display: 'flex' }, gameName(T, it.game)), moreSlot(T), D(T, it.min, T.type.lead)),
          h('div', { $: { 'aria-hidden': 'true' }, height: 4, background: C.dataTrack, borderRadius: T.radius.sm },
            h('div', { $: { class: 'share' }, width: `${Math.round((it.min / max) * 100)}%`, minWidth: 2, height: 4, background: (split && split.tints[it.game]) || C.dataBar, borderRadius: T.radius.sm }))))))),
    rest > 0 && h('div', { marginTop: T.space[1], display: 'flex' }, expander(T, expanded ? 'Réduire la liste' : `et ${others(rest)} ${period}`, expanded)));
}

// ── Accueil ───────────────────────────────────────────────────────────────
// Bloc affiché tant qu'aucune session n'a été mesurée. Le fond déborde de 12 px : le texte reste aligné sur la colonne.
// Si un programme non reconnu attend, la deuxième ligne devient un lien vers l'écran Programmes non reconnus.
export function readyCard(T, waiting = 0) {
  const C = T.color;
  const step = (ic, s) => row({ gap: T.space[3], alignItems: 'flex-start' },
    h('span', { $: { 'aria-hidden': 'true' }, display: 'flex', flex: 'none', paddingTop: 2, color: C.textSecondary }, icon(ic, 16)),
    h('span', text(T, 'body', { lineHeight: 1.45, color: C.textSecondary }), t(s)));
  const wait = waiting > 0 && h('a', { $: { href: F.unknown }, display: 'flex', alignItems: 'flex-start', gap: T.space[3], textDecoration: 'none' },
    h('span', { $: { 'aria-hidden': 'true' }, display: 'flex', flex: 'none', paddingTop: 2, color: C.textPrimary }, icon('help', 16)),
    h('span', { flex: 1, minWidth: 0, ...text(T, 'body', { lineHeight: 1.45, fontWeight: 500, color: C.textPrimary }) }, t(`${plural(waiting, 'programme non reconnu attend', 'programmes non reconnus attendent')} une réponse`)),
    h('span', { $: { 'aria-hidden': 'true' }, display: 'flex', flex: 'none', paddingTop: 3, color: C.textSecondary }, icon('chevronRight', 14)));
  return h('section', { $: { 'aria-label': 'Premier lancement' }, margin: `${T.space[4]}px -${T.space[3]}px 0`, display: 'flex', flexDirection: 'column', gap: T.space[3], padding: `${T.space[4]}px ${T.space[3]}px ${T.space[3]}px`, background: C.bgSurface, border: `1px solid ${C.borderSubtle}`, borderRadius: T.radius.lg, color: C.textPrimary, fontFamily: T.font.text },
    col({ gap: 2 },
      h('h2', { margin: 0, ...text(T, 'lead', { fontWeight: 600, color: C.textPrimary }) }, t('Tout est prêt')),
      h('span', text(T, 'small', { color: C.textSecondary }), t('Aucun réglage nécessaire.'))),
    col({ gap: T.space[2], paddingTop: T.space[1] },
      step('play', 'Lancer un jeu, comme d’habitude.'),
      wait || step('clock', 'Le temps de jeu s’affiche ici dans la minute, sans rien faire.')),
    h('div', { display: 'flex', alignItems: 'center', gap: T.space[2], paddingTop: T.space[3], borderTop: `1px solid ${C.borderSubtle}`, ...text(T, 'caption', { color: C.textTertiary }) }, icon('lock', 14), h('span', {}, t('Les temps de jeu restent sur cet ordinateur.'))));
}
// top : 5 jeux, 4 quand la fenêtre fait moins de 740 px de haut, pour que le lien reste visible sans défiler.
export function home(T, { playing = now.playing, empty = library.length === 0, top = 5, expanded = false, waiting = 0, split: splitBars = true } = {}) {
  const shownGames = now.weekByGame.slice(0, expanded ? undefined : top);
  const split = splitBars && { byGame: now.weekByGame, tints: assignTints(T, shownGames.map((g) => g.game)) };
  const C = T.color;
  const cmp = compare(now.weekMin, now.lastWeekMin, 'que la semaine dernière à ce stade');
  const shown = now.todayGames.slice(0, 2);
  const more = now.todayGames.length - shown.length;
  // Un jeu par ligne : le nom prend la place restante et se coupe seul, la durée jamais.
  const todayLines = shown.length > 0 && col({ gap: 2, ...text(T, 'small', { color: C.textSecondary }) },
    ...shown.map((x) => row({ gap: T.space[2], alignItems: 'baseline', minWidth: 0 },
      h('span', { $: { title: games[x.game].name }, ...ellipsis }, t(games[x.game].name)),
      h('span', { flex: 'none', whiteSpace: 'nowrap', color: C.textPrimary }, t(dur(x.min))))),
    more > 0 && h('span', {}, t(`et ${others(more)}`)));
  // Aucune session mesurée (bibliothèque vide ou jeux seulement importés) : la même structure, à zéro. Le graphique de la semaine est déjà là, vide ; rien ne changera de place au premier jeu.
  const zeroWeek = now.weekDays.map((d) => ({ d: d.d, min: d.today ? 0 : null, today: d.today }));
  const ready = readyCard(T, waiting);
  const left = empty
    ? [label(T, 'Aujourd’hui'), D(T, 0, T.type.hero, { optical: true }),
       h('div', { minHeight: 57 }),
       h('div', { marginTop: T.space[6] }, bars(T, zeroWeek, { ariaLabel: 'Temps de jeu par jour cette semaine' }))]
    : [label(T, 'Aujourd’hui'), D(T, now.todayMin, T.type.hero, { optical: true }),
       // Trois lignes réservées : le graphique ne descend pas quand le premier jeu du jour arrive.
       h('div', { minHeight: 57 }, todayLines),
       h('div', { marginTop: roundedHours(now.weekDays) ? 0 : T.space[6] }, bars(T, now.weekDays, { ariaLabel: split ? 'Temps de jeu par jour et par jeu, cette semaine' : 'Temps de jeu par jour cette semaine', caption: 'Par jour, en heures', split }))];
  const right = empty
    ? [label(T, 'Cette semaine'), D(T, 0, T.type.display, { optical: true }),
       h('div', { minHeight: 18 }),
       ready]
    : [label(T, 'Cette semaine'), D(T, now.weekMin, T.type.display, { optical: true }),
       h('div', { minHeight: 18, ...text(T, 'small', { color: C.textSecondary }) }, cmp ? t(cmp) : ''),
       h('div', { marginTop: T.space[4] }, label(T, 'Les plus joués', { fontSize: T.type.small, marginBottom: T.space[1] }),
         now.weekByGame.length ? rankList(T, now.weekByGame, top, 'cette semaine', expanded, split) : h('div', { paddingTop: T.space[2] }, emptyNote(T, 'Aucun jeu lancé cette semaine pour l’instant.')))];
  return shell(T, 'Accueil', playing, { topBar: empty ? { unknownCount: waiting } : undefined },
    h('main', container(`${T.space[8]}px ${T.space[8]}px ${T.space[5]}px`),
      twoCols(T, col({ ...LEFT, gap: T.space[3] }, ...left), col({ ...RIGHT, gap: T.space[3] }, ...right))));
}

// ── Fiche jeu ─────────────────────────────────────────────────────────────
export function gameSheet(T) {
  const C = T.color;
  const g = games[sheet.game];
  const none = sheet.sessions === 0;
  // Dès qu'une semaine atteint 100 h, les valeurs s'écrivent en heures arrondies, comme sur le graphique des douze mois.
  const bigWeeks = sheet.weeks.some((w) => w.min >= 6000);
  // Libellés alignés en haut, valeurs posées sur la même ligne de base quelle que soit leur taille.
  // Un chiffre invisible du plus grand corps fixe la même ligne de base dans chaque case (items_baseline en GPUI).
  const strut = h('span', { $: { 'aria-hidden': 'true' }, fontFamily: T.font.num, fontSize: T.type.display, lineHeight: 1, width: 0, visibility: 'hidden' }, '0');
  const stat = (name, value, title) => col({ gap: T.space[2] }, label(T, name, { fontSize: T.type.small }, title), h('div', { display: 'flex', alignItems: 'baseline', height: T.type.display }, strut, value));
  const numeral = (n, color = C.textPrimary) => h('span', { $: { 'aria-label': grp(n) }, display: 'inline-flex', alignItems: 'baseline', gap: 4, fontFamily: T.font.num, fontSize: T.type.h1, lineHeight: 1, color }, ...groups(n).map((x) => h('span', {}, t(x))));
  // Jour au-dessus, heures en dessous : la ligne tient à toutes les largeurs.
  const sessions = sheet.list.map((s, i) => h('li', { display: 'flex', alignItems: 'center', gap: T.space[4], height: 52, borderTop: i ? `1px solid ${C.borderSubtle}` : 'none' },
    col({ flex: '1 1 0', minWidth: 0, gap: 2 },
      h('span', text(T, 'body', { color: C.textPrimary, ...ellipsis }), t(s.day)),
      h('span', text(T, 'small', { color: s.to ? C.textSecondary : C.accentText, fontWeight: s.to ? 400 : 600, whiteSpace: 'nowrap', fontVariantNumeric: 'tabular-nums' }), t(s.to ? `${s.from} – ${s.to}` : `${s.from} – en cours`))),
    D(T, s.min, T.type.body),
    button(T, 'ghost', '', { ic: 'more', aria: `Actions sur la session ${s.spoken || `du ${s.day.toLowerCase()}`}, ${s.from}` })));
  const lastPhrase = /^\d/.test(sheet.last || '') ? `le ${sheet.last}` : sheet.last;
  const meta = none ? [sheet.source] : sheet.sessions === 1 ? [sheet.source, `une session, ${lastPhrase}`] : [sheet.source, `suivi depuis le ${sheet.first}`, `dernière session ${lastPhrase}`];
  const before = sheet.beforeH ? stat(`Avant le suivi (${sheet.source})`, h('span', { display: 'inline-flex', alignItems: 'baseline', gap: 5, whiteSpace: 'nowrap' }, numeral(sheet.beforeH, C.textSecondary), h('span', text(T, 'h1', { lineHeight: 1, fontWeight: 500, color: C.textSecondary }), t('h'))), `Temps compté par ${sheet.source} avant le début du suivi.`) : false;
  return shell(T, 'Jeux', now.playing,
    h('main', { display: 'flex', flexDirection: 'column', gap: T.space[8], ...container(`${T.space[5]}px ${T.space[8]}px ${T.space[8]}px`) },
      backLink(T, F.games, 'Jeux'),
      h('div', { display: 'flex', flexWrap: 'wrap', gap: T.space[6], alignItems: 'flex-start' },
        gameCover(T, sheet.game, 96),
        col({ flex: '1 1 420px', minWidth: 0, gap: T.space[5] },
          row({ gap: T.space[4], justifyContent: 'space-between', alignItems: 'flex-start' },
            col({ gap: T.space[1], minWidth: 0 },
              h('h1', { margin: 0, overflowWrap: 'anywhere', ...text(T, 'h1', { fontWeight: 600, lineHeight: 1.3 }) }, t(g.name)),
              dots(T, meta)),
            // Crayon et « … » à place fixe, en haut à droite : le titre peut passer sur deux lignes sans les déplacer.
            row({ gap: T.space[1], flex: 'none' }, button(T, 'ghost', '', { ic: 'pencil', aria: 'Renommer' }), button(T, 'secondary', '', { ic: 'more', aria: 'Corriger' }))),
          h('div', { display: 'flex', flexWrap: 'wrap', gap: `${T.space[5]}px ${T.space[10]}px`, alignItems: 'flex-start' },
            // Sur un système qui n'indique pas la fenêtre au premier plan (now.degraded), l'infobulle dit ce qui est réellement mesuré.
            stat('Temps de jeu', D(T, sheet.totalMin, T.type.display, { optical: true }), now.degraded ? 'Temps actif : le jeu tourne, avec une action dans les 5 dernières minutes. Ce système n’indique pas quelle fenêtre est au premier plan.' : 'Temps actif : jeu au premier plan, avec une action dans les 5 dernières minutes.'),
            !none && stat('Sessions', numeral(sheet.sessions)),
            !none && stat('Session moyenne', D(T, sheet.avgMin, T.type.h1)),
            !none && stat('Jeu ouvert', D(T, sheet.openMin, T.type.h1, { color: C.textSecondary }), 'Temps pendant lequel le jeu est resté ouvert, pauses comprises.'),
            before))),
      none
        ? emptyNote(T, 'Aucune session depuis le début du suivi. Les prochaines apparaîtront ici.')
        : twoCols(T,
          col({ ...LEFT, gap: T.space[4] },
            titleRow(label(T, bigWeeks ? 'Temps de jeu par semaine, en heures' : 'Temps de jeu par semaine'), segmented(T, ['Jours', 'Semaines'], 1, 'Regrouper par')),
            bars(T, sheet.weeks, { ariaLabel: `Temps de jeu sur ${g.name} par semaine`, maxBarW: 72, compact: bigWeeks, slots: 8, padStart: true })),
          col({ ...RIGHT, gap: T.space[4] },
            titleRow(label(T, 'Sessions')),
            col({},
              h('ul', { listStyle: 'none', margin: 0, padding: 0 }, ...sessions),
              sheet.sessions > sheet.list.length && expander(T, `Les ${grp(sheet.sessions)} sessions`, false))))));
}

// ── Historique ────────────────────────────────────────────────────────────
// Échelle relative à la plus grosse journée de la période (au moins 2 h), pour qu'un gros joueur ne voie pas un calendrier uniforme.
export const heatLevel = (min, max = 240) => (!min ? 0 : Math.min(4, Math.max(1, Math.ceil((4 * min) / Math.max(max, 120)))));

// Flèches groupées avant le titre : elles ne bougent pas quand le libellé change de longueur.
const periodHeader = (T, title, active, prevLabel, nextLabel, { first, current } = {}) => titleRow(
  row({ gap: T.space[2] },
    button(T, 'secondary', '', { ic: 'chevronLeft', aria: prevLabel, state: first ? 'disabled' : undefined }),
    button(T, 'secondary', '', { ic: 'chevronRight', aria: nextLabel, state: current ? 'disabled' : undefined }),
    h('h1', { margin: `0 0 0 ${T.space[2]}px`, ...text(T, 'title', { fontWeight: 600, lineHeight: 1.2 }) }, t(title))),
  segmented(T, ['Semaine', 'Mois', 'Année'], active, 'Période'));

const sessionList = (T, list) => h('ul', { listStyle: 'none', margin: `${T.space[1]}px 0 0`, padding: 0 }, ...list.map((s, i) => h('li', { borderTop: i ? `1px solid ${T.color.borderSubtle}` : 'none' },
  h('a', { $: { href: F.game }, display: 'flex', alignItems: 'center', gap: T.space[4], height: 80, textDecoration: 'none' },
    h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, gameCover(T, s.game, 40)),
    col({ flex: 1, minWidth: 0, gap: T.space[1] },
      gameName(T, s.game),
      h('span', text(T, 'small', { color: s.to ? T.color.textSecondary : T.color.accentText, fontWeight: s.to ? 400 : 600, fontVariantNumeric: 'tabular-nums' }), t(s.to ? `${s.from} – ${s.to}` : `${s.from} – en cours`))),
    moreSlot(T),
    D(T, s.min, T.type.lead)))));

const periodTotal = (T, total, cmp) => col({ gap: T.space[3] },
  label(T, 'Temps de jeu'),
  D(T, total, T.type.display, { optical: true }),
  // La ligne de comparaison garde sa place même vide : rien ne saute d'une période à l'autre.
  h('div', { minHeight: 18, ...text(T, 'small', { color: T.color.textSecondary }) }, cmp ? t(cmp) : ''));

const WEEKDAYS = ['lundi', 'mardi', 'mercredi', 'jeudi', 'vendredi', 'samedi', 'dimanche'];
export function history(T) {
  const C = T.color;
  const N = month;
  const blanks = Array.from({ length: N.firstWeekday }, () => h('div', {}));
  const peak = Math.max(...N.days.map((m) => m || 0));
  const cellBase = { position: 'relative', height: 44, padding: T.space[2], boxSizing: 'border-box', borderRadius: T.radius.md, textAlign: 'left', display: 'flex', alignItems: 'flex-start' };
  const cells = N.days.map((min, i) => {
    const day = i + 1;
    const name = `${WEEKDAYS[(N.firstWeekday + i) % 7]} ${ord(day)} ${N.monthName}`;
    if (min === null) return h('div', { $: { 'aria-label': `${name}, ${N.today && day > N.today ? 'à venir' : 'avant le début du suivi'}` }, ...cellBase, ...text(T, 'caption', { lineHeight: 1, fontWeight: 500, color: C.textTertiary, fontVariantNumeric: 'tabular-nums' }) }, t(String(day)));
    const lvl = heatLevel(min, peak);
    const bg = C.heat[lvl];
    const fg = contrast(C.textPrimary, bg) >= contrast(C.bgApp, bg) ? C.textPrimary : C.bgApp;
    const sel = day === N.selected, today = day === N.today;
    // Jour affiché : 2 px de text_primary, puis 1 px de fond, puis la teinte (case imbriquée) : visible sur les cinq teintes.
    // Aujourd'hui : numéro en gras et trait d'accent sous la case, sur le fond de la fenêtre. L'anneau extérieur est réservé au focus clavier.
    const attrs = { type: 'button', 'aria-label': `${name}${today ? ' (aujourd’hui)' : ''} : ${durAria(min)}`, title: `${name} : ${dur(min)}`, 'aria-pressed': String(sel) };
    const num = text(T, 'caption', { lineHeight: 1, fontWeight: sel || today ? 600 : 500, color: fg, fontVariantNumeric: 'tabular-nums' });
    const mark = (off) => today && h('span', { $: { 'aria-hidden': 'true' }, position: 'absolute', left: -off, right: -off, bottom: -5 - off, height: 2, borderRadius: 1, background: C.accent });
    if (sel) return h('button', { $: attrs, ...cellBase, alignItems: 'stretch', padding: 1, border: `2px solid ${C.textPrimary}`, background: C.bgApp, cursor: 'pointer' },
      h('span', { flex: 1, display: 'flex', alignItems: 'flex-start', boxSizing: 'border-box', padding: T.space[2] - 3, borderRadius: T.radius.md - 3, background: bg, ...num }, t(String(day))), mark(2));
    const bw = lvl === 0 ? 1 : 0;
    return h('button', { $: attrs, ...cellBase, padding: T.space[2] - bw, border: bw ? `1px solid ${C.borderSubtle}` : 'none', background: bg, cursor: 'pointer', ...num }, t(String(day)), mark(bw));
  });
  const head = ['lun.', 'mar.', 'mer.', 'jeu.', 'ven.', 'sam.', 'dim.'].map((d) => h('div', text(T, 'caption', { color: C.textTertiary, paddingLeft: T.space[2] }), t(d)));
  const grid = { display: 'grid', gridTemplateColumns: 'repeat(7, minmax(0, 1fr))', gap: `${T.space[2] + 2}px ${T.space[2]}px` };
  const cmp = compare(N.totalMin, N.prevMin, `qu’en ${N.prevLabel}${N.current ? ' à ce stade' : ''}`);
  const dayTotal = N.selectedSessions.reduce((a, s) => a + s.min, 0);
  return shell(T, 'Historique', now.playing,
    h('main', { display: 'flex', flexDirection: 'column', gap: T.space[6], ...container(`${T.space[6]}px ${T.space[8]}px ${T.space[8]}px`) },
      periodHeader(T, N.label, 1, 'Mois précédent', 'Mois suivant', N),
      twoCols(T,
        col({ ...LEFT, gap: T.space[5] },
          periodTotal(T, N.totalMin, cmp),
          col({ gap: T.space[2] },
            h('div', { $: { 'aria-hidden': 'true' }, ...grid }, ...head),
            h('div', { $: { role: 'group', 'aria-label': `Calendrier, ${N.label.toLowerCase()}` }, ...grid }, ...blanks, ...cells)),
          row({ $: { role: 'img', 'aria-label': 'Échelle : de moins à plus de temps de jeu' }, gap: T.space[2], justifyContent: 'flex-end' },
            h('span', { $: { 'aria-hidden': 'true' }, ...text(T, 'caption', { color: C.textTertiary }) }, t('Moins')),
            ...C.heat.map((c, i) => h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 16, height: 16, boxSizing: 'border-box', borderRadius: T.radius.sm + 1, background: c, border: i === 0 ? `1px solid ${C.borderSubtle}` : 'none' })),
            h('span', { $: { 'aria-hidden': 'true' }, ...text(T, 'caption', { color: C.textTertiary }) }, t('Plus')))),
        col({ ...RIGHT, gap: T.space[3] },
          label(T, N.selectedLabel),
          D(T, dayTotal, T.type.display, { optical: true }),
          N.selectedSessions.length ? sessionList(T, N.selectedSessions) : emptyNote(T, N.selected === N.today ? 'Aucune session aujourd’hui pour l’instant.' : 'Aucune session ce jour-là.')))));
}

// Vue Semaine : sept barres, le jour choisi à droite.
export function historyWeek(T) {
  const W = weekView;
  const dayTotal = W.selectedSessions.reduce((a, s) => a + s.min, 0);
  return shell(T, 'Historique', now.playing,
    h('main', { display: 'flex', flexDirection: 'column', gap: T.space[6], ...container(`${T.space[6]}px ${T.space[8]}px ${T.space[8]}px`) },
      periodHeader(T, W.label, 0, 'Semaine précédente', 'Semaine suivante', W),
      twoCols(T,
        col({ ...LEFT, gap: T.space[5] },
          periodTotal(T, W.totalMin, compare(W.totalMin, W.prevMin, W.current ? 'que la semaine dernière à ce stade' : 'que la semaine précédente')),
          bars(T, W.days, { ariaLabel: 'Temps de jeu par jour', maxBarW: 72, caption: 'Par jour, en heures' })),
        col({ ...RIGHT, gap: T.space[3] },
          label(T, W.selectedLabel),
          D(T, dayTotal, T.type.display, { optical: true }),
          W.selectedSessions.length ? sessionList(T, W.selectedSessions) : emptyNote(T, W.days.some((d) => d.selected && d.today) ? 'Aucune session aujourd’hui pour l’instant.' : 'Aucune session ce jour-là.')))));
}

// Vue Année : douze barres, les jeux les plus joués de l'année à droite.
export function historyYear(T) {
  const Y = yearView;
  return shell(T, 'Historique', now.playing,
    h('main', { display: 'flex', flexDirection: 'column', gap: T.space[6], ...container(`${T.space[6]}px ${T.space[8]}px ${T.space[8]}px`) },
      periodHeader(T, Y.label, 2, 'Année précédente', 'Année suivante', Y),
      twoCols(T,
        col({ ...LEFT, gap: T.space[5] },
          periodTotal(T, Y.totalMin, compare(Y.totalMin, Y.prevMin, `qu’en ${Y.prevLabel}${Y.current ? ' à ce stade' : ''}`)),
          col({ gap: T.space[2] }, h('span', text(T, 'caption', { color: T.color.textTertiary }), t('Par mois, en heures')),
            bars(T, Y.months, { ariaLabel: 'Temps de jeu par mois', maxBarW: 56, compact: true })),
          Y.note && h('p', { margin: 0, ...text(T, 'small', { color: T.color.textSecondary }) }, t(Y.note))),
        col({ ...RIGHT, gap: T.space[3] },
          label(T, 'Les plus joués'),
          Y.byGame.length ? rankList(T, Y.byGame, 5, `en ${Y.label}`) : emptyNote(T, `Aucun jeu lancé en ${Y.label} pour l’instant.`)))));
}

// ── Jeux ──────────────────────────────────────────────────────────────────
// Champ de recherche : même champ que dans « Fusionner avec… ». La croix n'existe que si le champ contient du texte.
// Sans majuscules, sans accents, ligatures ouvertes : « coeur » trouve « Cœur ».
const norm = (s) => s.toLowerCase().replace(/œ/g, 'oe').replace(/æ/g, 'ae').normalize('NFD').replace(/\p{Diacritic}/gu, '');
export function searchField(T, { value = '', state, width = 220, on } = {}) { // on : fond sur lequel le champ est posé, pour l'écart de l'anneau de focus
  const C = T.color;
  return h('div', { display: 'flex', alignItems: 'center', gap: T.space[2], width, height: 32, flex: 'none', boxSizing: 'border-box', paddingLeft: 10, borderRadius: T.radius.md, border: `1px solid ${C.borderStrong}`, background: state === 'hover' ? C.bgHover : C.bgSurface, ...(state === 'focus' ? { boxShadow: focusRing(T, on) } : {}) },
    h('span', { $: { 'aria-hidden': 'true' }, display: 'flex', flex: 'none', color: C.textTertiary }, icon('search', 16)),
    // Avec le focus, le curseur de saisie est dessiné : trait de 1 px en text_primary, fixe.
    state === 'focus'
      ? h('span', { $: { role: 'textbox', 'aria-label': 'Rechercher un jeu' }, display: 'flex', alignItems: 'center', flex: 1, minWidth: 0, height: 30, whiteSpace: 'nowrap', overflow: 'hidden', ...text(T, 'small', { color: value ? C.textPrimary : C.textTertiary }) }, value && t(value), h('span', { $: { 'aria-hidden': 'true' }, display: 'block', flex: 'none', width: 1, height: 16, margin: value ? '0 0 0 1px' : '0 1px 0 0', background: C.textPrimary }), !value && t('Rechercher un jeu'))
      : h('input', { $: { type: 'text', placeholder: 'Rechercher un jeu', 'aria-label': 'Rechercher un jeu', ...(value ? { value } : {}) }, flex: 1, minWidth: 0, height: 30, padding: 0, border: 'none', outline: 'none', background: 'transparent', ...text(T, 'small', { color: value ? C.textPrimary : C.textTertiary }) }),
    value ? h('button', { $: { type: 'button', tabindex: '-1', 'aria-label': 'Vider la recherche', title: 'Vider la recherche' }, display: 'flex', alignItems: 'center', justifyContent: 'center', width: 32, height: 32, margin: '-1px -1px -1px 0', flex: 'none', padding: 0, border: 'none', borderRadius: T.radius.md, background: 'transparent', color: C.textSecondary, cursor: 'pointer' }, icon('x', 16)) : h('span', { width: T.space[2], flex: 'none' }));
}

export function gamesList(T, { limit = Infinity, query = '', focus = false } = {}) {
  const C = T.color;
  const q = norm(query.trim());
  const found = q ? library.filter((it) => norm(games[it.game].name).includes(q)) : library;
  const colLast = { width: 140, flex: 'none' };
  const colTime = { minWidth: 96, flex: 'none', display: 'flex', justifyContent: 'flex-end' };
  const rows = found.slice(0, limit).map((it) => h('li', { borderTop: `1px solid ${C.borderSubtle}` },
    h('a', { $: { href: F.game }, display: 'flex', alignItems: 'center', gap: T.space[4], padding: `${T.space[2]}px 0`, textDecoration: 'none' },
      h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, gameCover(T, it.game, 32)),
      col({ flex: 1, minWidth: 0, gap: 2 },
        gameName(T, it.game),
        it.before && h('span', text(T, 'caption', { color: C.textTertiary }), t(`${hoursOnly(it.before)} avant le suivi`))),
      moreSlot(T),
      h('span', { ...colLast, ...text(T, 'small', { color: C.textSecondary }) }, t(it.last || 'aucune')),
      h('span', colTime, D(T, it.min, T.type.lead)))));
  const th = (s, st) => h('span', { ...st, ...text(T, 'caption', { color: C.textTertiary }) }, t(s));
  return shell(T, 'Jeux', now.playing,
    h('main', { display: 'flex', flexDirection: 'column', gap: T.space[5], ...container(`${T.space[6]}px ${T.space[8]}px ${T.space[8]}px`) },
      titleRow(
        row({ gap: T.space[3], alignItems: 'baseline' }, pageTitle(T, 'Jeux'),
          library.length > 0 && h('span', { $: { 'aria-live': 'polite' }, ...text(T, 'small', { color: C.textSecondary }) }, t(q ? `${found.length} sur ${plural(library.length, 'jeu', 'jeux')}` : plural(library.length, 'jeu', 'jeux')))),
        library.length > 1 && row({ gap: T.space[4] },
          searchField(T, { value: query, state: focus ? 'focus' : undefined }),
          row({ gap: T.space[3] }, h('span', text(T, 'small', { color: C.textSecondary }), t('Trier par')), segmented(T, ['Temps de jeu', 'Dernière session'], 0, 'Tri')))),
      library.length === 0 ? emptyNote(T, 'Aucun jeu pour l’instant. Le premier jeu reconnu apparaîtra ici. Aucun réglage nécessaire.')
      : col({},
        row({ gap: T.space[4], paddingBottom: T.space[2] }, th('Jeu', { flex: 1, paddingLeft: 32 + T.space[4] }), moreSlot(T), th('Dernière session', colLast), th('Temps de jeu', { minWidth: 96, flex: 'none', textAlign: 'right' })),
        found.length === 0
          // Aucun résultat : les en-têtes et leur filet restent, le message prend la place des lignes, dans la colonne des noms.
          ? col({ gap: T.space[4], alignItems: 'flex-start', borderTop: `1px solid ${C.borderSubtle}`, padding: `${T.space[4]}px 0 0 ${32 + T.space[4]}px` }, emptyNote(T, `Aucun jeu ne correspond à « ${query.length > 24 ? `${query.slice(0, 24)}…` : query} ».`), button(T, 'secondary', 'Afficher tous les jeux'))
          : h('ul', { listStyle: 'none', margin: 0, padding: 0 }, ...rows))));
}

// ── Programmes non reconnus ───────────────────────────────────────────────
const programIcon = (T) => h('span', { $: { 'aria-hidden': 'true' }, display: 'flex', alignItems: 'center', justifyContent: 'center', width: 40, height: 40, borderRadius: T.radius.md, background: T.color.bgRaised, border: `1px solid ${T.color.borderSubtle}`, boxSizing: 'border-box', color: T.color.textSecondary, flex: 'none' }, icon('help', 18));
// Nom d'exécutable : une ligne, coupée au milieu pour garder la fin ; nom complet en infobulle.
const exeName = (T, exe) => h('span', { $: { title: exe }, ...text(T, 'lead', { fontWeight: 500, color: T.color.textPrimary, ...ellipsis }) }, t(midTrunc(exe)));

export function unknownScreen(T, { message, without } = {}) {
  const C = T.color;
  const rows = unknown.filter((u) => u.exe !== without).map((u) => h('li', { display: 'flex', alignItems: 'center', gap: T.space[4], height: 72, borderTop: `1px solid ${C.borderSubtle}` },
    programIcon(T),
    col({ flex: '1 1 0', minWidth: 0, gap: 2 },
      exeName(T, u.exe),
      dots(T, [`Temps observé : ${dur(u.min)}`, u.seen])),
    row({ gap: T.space[4], flex: 'none' }, button(T, 'secondary', 'C’est un jeu', { aria: `C’est un jeu : ${u.exe}` }), button(T, 'secondary', 'Ce n’est pas un jeu', { aria: `Ce n’est pas un jeu : ${u.exe}` }))));
  return shell(T, 'Jeux', now.playing, { topBar: without ? { unknownCount: rows.length } : undefined },
    h('main', { display: 'flex', flexDirection: 'column', gap: T.space[5], ...container(`${T.space[5]}px ${T.space[8]}px ${T.space[16] + T.space[8]}px`) },
      backLink(T, F.games, 'Jeux'),
      col({ gap: T.space[2], maxWidth: 680 },
        pageTitle(T, 'Programmes non reconnus'),
        // Le paragraphe reste quand la liste se vide : rien ne saute après la dernière décision.
        h('p', { margin: 0, ...text(T, 'body', { lineHeight: 1.5, color: C.textSecondary }) }, t('Un programme non reconnu ne compte dans aucune statistique. « C’est un jeu » ajoute son temps observé aux statistiques. « Ce n’est pas un jeu » l’efface, et le programme n’est plus proposé.'))),
      rows.length ? h('ul', { listStyle: 'none', margin: 0, padding: 0, borderBottom: `1px solid ${C.borderSubtle}` }, ...rows) : emptyNote(T, 'Aucun programme non reconnu pour l’instant.')),
    message && toast(T, message));
}

// Programmes écartés : seul le nom est gardé, pour ne plus proposer le programme.
// message, without : après « Proposer de nouveau », la ligne partie et un message sans bouton (rien ne se défait).
export function dismissedScreen(T, { message, without } = {}) {
  const C = T.color;
  const rows = dismissed.filter((exe) => exe !== without).map((exe) => h('li', { display: 'flex', alignItems: 'center', gap: T.space[4], padding: `${T.space[3]}px 0`, borderTop: `1px solid ${C.borderSubtle}` },
    programIcon(T),
    h('span', { flex: 1, minWidth: 0, display: 'flex' }, exeName(T, exe)),
    button(T, 'secondary', 'Proposer de nouveau', { aria: `Proposer de nouveau : ${exe}` })));
  return shell(T, 'Réglages', now.playing,
    h('main', { display: 'flex', flexDirection: 'column', gap: T.space[5], ...container(`${T.space[5]}px ${T.space[8]}px ${T.space[16] + T.space[8]}px`) },
      backLink(T, F.settings, 'Réglages'),
      col({ gap: T.space[2], maxWidth: 680 },
        pageTitle(T, 'Programmes écartés'),
        h('p', { margin: 0, ...text(T, 'body', { lineHeight: 1.5, color: C.textSecondary }) }, t('Ces programmes ne sont plus proposés et rien n’est mesuré à leur sujet. Seul leur nom est gardé. « Proposer de nouveau » les fait revenir dans les programmes non reconnus à leur prochain lancement.'))),
      rows.length ? h('ul', { listStyle: 'none', margin: 0, padding: 0, borderBottom: `1px solid ${C.borderSubtle}` }, ...rows) : emptyNote(T, 'Aucun programme écarté. Un programme marqué « Ce n’est pas un jeu » apparaîtra ici.')),
    message && toast(T, message, { action: null }));
}

// ── Réglages ──────────────────────────────────────────────────────────────
// autostartOff : le démarrage automatique a été coupé depuis les réglages du système (FR-016). erased : l'écran juste après « Tout effacer ».
export function settings(T, { autostartOff = false, erased = false, idle = false, message = null } = {}) {
  const C = T.color;
  const nothingToErase = erased || (library.length === 0 && unknown.length === 0 && !settingsData.dismissedCount);
  const noSession = erased || library.length === 0;
  const dismissedCount = erased ? 0 : settingsData.dismissedCount;
  const id = (s) => `regl-${s}`;
  // Dès qu'il y a une description, le contrôle s'aligne sur la ligne du titre : il ne flotte pas au milieu du texte et tous les contrôles sont à la même hauteur dans leur ligne.
  const item = (title, desc, control, key) => h('li', { display: 'flex', flexWrap: 'wrap', alignItems: desc ? 'flex-start' : 'center', justifyContent: 'space-between', gap: `${T.space[3]}px ${T.space[6]}px`, padding: `${T.space[4]}px 0`, borderTop: `1px solid ${C.borderSubtle}` },
    col({ flex: '1 1 320px', minWidth: 0, gap: 2 },
      h('span', text(T, 'body', { fontWeight: 500, color: C.textPrimary }), t(title)),
      // Une description longue se lit en paragraphes de 560 px au plus (environ 90 signes par ligne).
      desc && h('span', { $: key ? { id: id(key) } : {}, display: 'flex', flexDirection: 'column', gap: T.space[2], maxWidth: 560 }, ...[].concat(desc).map((d) => h('span', text(T, 'small', { color: C.textSecondary, lineHeight: 1.45 }), t(d))))),
    desc ? h('span', { display: 'flex', alignItems: 'center', flex: 'none', height: 32, marginTop: -5 }, control) : control);
  return shell(T, 'Réglages', erased || idle ? null : now.playing, { topBar: erased ? { unknownCount: 0 } : undefined },
    h('main', container(`${T.space[6]}px ${T.space[8]}px ${T.space[8]}px`), col({ gap: T.space[4], maxWidth: 756 }, // 756 = fenêtre minimale de 820 moins les marges : la colonne s'aligne sur l'icône Réglages
      titleRow(pageTitle(T, 'Réglages')),
      h('ul', { listStyle: 'none', margin: 0, padding: 0, borderBottom: `1px solid ${C.borderSubtle}` },
        item('Thème', null, segmented(T, ['Système', 'Clair', 'Sombre'], 0, 'Thème')),
        item('Langue', null, segmented(T, ['Français', 'English'], 0, 'Langue')),
        item('Lancer Temps de Jeu au démarrage de l’ordinateur', autostartOff ? 'Lancement désactivé dans les réglages du système : c’est là qu’il peut être réactivé. En attendant, le suivi ne démarre qu’à l’ouverture de Temps de Jeu.' : 'Le suivi démarre tout seul, sans ouvrir de fenêtre.', toggle(T, !autostartOff, 'Lancer Temps de Jeu au démarrage de l’ordinateur', { disabled: autostartOff, describedBy: id('demarrage') }), 'demarrage'),
        item('Accès à Internet', ['Sert à récupérer les jaquettes et les noms officiels, sans les redemander une fois reçus, et à trouver et télécharger les mises à jour. Accès coupé, suivi et statistiques fonctionnent comme avant ; les jaquettes et noms déjà reçus restent, les nouveaux jeux n’en reçoivent pas et aucune mise à jour n’est signalée.', 'Aucune requête ne contient de temps de jeu ni d’identifiant personnel ; les demandes de jaquettes et de noms ne contiennent que de quoi identifier le jeu. Toutes passent par le relais de Temps de Jeu : Steam et GOG ne voient pas l’adresse IP de cet ordinateur. TanStack Source la voit seulement quand une mise à jour se télécharge, sans rien savoir des jeux. Le relais voit cette adresse et le jeu demandé, sans rien en garder ; son hébergeur garde les deux au plus un jour dans ses journaux techniques.'], toggle(T, true, 'Accès à Internet', { describedBy: id('internet') }), 'internet'),
        item('Exporter l’historique', noSession ? 'Rien à exporter pour l’instant.' : 'Toutes les sessions (jeu, début, fin, temps de jeu, jeu ouvert) et les temps d’avant le suivi.', row({ gap: T.space[2] }, button(T, 'secondary', 'CSV', { ic: 'download', aria: 'Exporter l’historique en CSV', state: noSession ? 'disabled' : undefined, describedBy: id('export') }), button(T, 'secondary', 'JSON', { ic: 'download', aria: 'Exporter l’historique en JSON', state: noSession ? 'disabled' : undefined, describedBy: id('export') })), 'export'),
        item('Programmes écartés', 'Les programmes marqués « Ce n’est pas un jeu ».', dismissedCount ? h('span', { display: 'flex' }, link(T, F.dismissed, plural(dismissedCount, 'programme', 'programmes'))) : h('span', text(T, 'small', { color: C.textSecondary }), t('Aucun'))),
        item('Effacer toutes les données', nothingToErase ? 'Rien à effacer pour l’instant.' : ['Jeux et historique, temps d’avant le suivi, corrections, programmes non reconnus et écartés.', 'Les réglages sont conservés.'], button(T, 'danger', 'Tout effacer…', { state: nothingToErase ? 'disabled' : undefined, describedBy: id('effacer') }), 'effacer')),
      dots(T, ['Temps de Jeu 0.1.0', 'Les temps de jeu restent sur cet ordinateur.'], { fontSize: T.type.caption, color: C.textTertiary, fontVariantNumeric: 'tabular-nums' }))),
      erased && toast(T, 'Toutes les données ont été effacées.', { action: null }),
      // T057a : un changement de réglage que l’agent refuse ou laisse sans réponse ; la bascule est revenue à ce que dit la base.
      message && toast(T, message, { action: null }));
}

// ── Fenêtre de confirmation (FR-026) ──────────────────────────────────────
// Une seule action en ouvre une, parce qu'elle est définitive : effacer toutes les données. Tout le reste se défait par le message d'annulation.
export function confirmDialog(T, { title, body, final, confirm }) {
  const C = T.color;
  return col({ $: { role: 'alertdialog', 'aria-modal': 'true', 'aria-labelledby': 'dlg-titre', 'aria-describedby': 'dlg-texte' }, width: 420, maxWidth: '100%', boxSizing: 'border-box', padding: T.space[6], gap: T.space[5], background: C.bgRaised, border: `1px solid ${C.borderStrong}`, borderRadius: T.radius.lg, boxShadow: `0 8px 24px ${C.shadow}` },
    col({ gap: T.space[2] },
      h('h2', { $: { id: 'dlg-titre' }, margin: '-4px 0 0', overflowWrap: 'anywhere', ...text(T, 'lead', { fontWeight: 600, lineHeight: 1.3, color: C.textPrimary }) }, t(title)),
      // La phrase qui dit que c'est définitif a sa propre ligne, en text_primary : sa coupe ne dépend d'aucun nom ni d'aucun nombre.
      h('div', { $: { id: 'dlg-texte' }, display: 'flex', flexDirection: 'column', gap: T.space[2] },
        ...[].concat(body).map((b) => h('p', { margin: 0, ...text(T, 'small', { lineHeight: 1.5, color: C.textSecondary }) }, t(b))),
        h('p', { margin: 0, ...text(T, 'small', { lineHeight: 1.5, fontWeight: 500, color: C.textPrimary }) }, t(final)))),
    row({ gap: T.space[2], justifyContent: 'flex-end' }, button(T, 'secondary', 'Annuler', { state: 'focus', on: C.bgRaised }), button(T, 'danger', confirm)));
}
export const eraseAllDialog = (T) => confirmDialog(T, {
  title: 'Effacer toutes les données ?',
  body: ['Seront effacés : tous les jeux avec leur historique (temps d’avant le suivi compris) et leurs corrections, les programmes non reconnus et la liste des programmes écartés.', 'Les réglages sont conservés. Le suivi continue ; la session d’un jeu en cours repart de zéro.'],
  final: 'Cet effacement est définitif.',
  confirm: 'Tout effacer' });
// Le reste de l'app est voilé, sans flou ; la fenêtre est centrée, à 24 px au moins des bords.
export function withDialog(T, screen, dialog) {
  return h('div', { position: 'relative' }, screen,
    h('div', { position: 'absolute', inset: 0, boxSizing: 'border-box', padding: T.space[6], display: 'flex', alignItems: 'center', justifyContent: 'center', background: T.color.veil }, dialog));
}

// ── Zone de notification / barre des menus ────────────────────────────────
// Popover sur Windows et macOS. Là où l'OS n'offre qu'un menu natif (Linux), les mêmes lignes deviennent des entrées de menu.
export function tray(T) {
  const C = T.color;
  const p = now.playing;
  const menuItem = (s) => h('button', { $: { type: 'button' }, display: 'flex', alignItems: 'center', width: '100%', height: 32, padding: `0 ${T.space[3]}px`, border: 'none', borderRadius: T.radius.md, background: 'transparent', color: C.textPrimary, cursor: 'pointer', textAlign: 'left', ...text(T, 'small', { fontWeight: 500, lineHeight: 1 }) }, t(s));
  return h('div', { width: 360, height: 300, boxSizing: 'border-box', padding: T.space[6], background: C.bgApp, fontFamily: T.font.text },
    col({ width: 312, background: C.bgRaised, border: `1px solid ${C.borderStrong}`, borderRadius: T.radius.lg, boxShadow: `0 12px 32px ${T.mode === 'dark' ? 'rgba(0,0,0,0.5)' : 'rgba(16,19,22,0.16)'}`, overflow: 'hidden', boxSizing: 'border-box' },
      p ? col({ padding: T.space[4], gap: T.space[3] },
        row({ gap: T.space[2] }, liveDot(T), h('span', text(T, 'small', { fontWeight: 600, color: C.accentText }), t('En cours'))),
        row({ gap: T.space[3], alignItems: 'flex-start' },
          h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, gameCover(T, p.game, 32)),
          col({ flex: 1, minWidth: 0, gap: 2 },
            h('span', { $: { title: games[p.game].name }, ...text(T, 'lead', { fontWeight: 600, color: C.textPrimary, lineHeight: 1.25 }), ...ellipsis }, t(games[p.game].name)),
            h('span', text(T, 'small', { color: C.textSecondary }), t(`depuis ${p.since}`))),
          h('span', { flex: 'none', display: 'flex', paddingTop: 2 }, D(T, p.sessionMin, T.type.title, { weight: 500 }))))
      : row({ gap: T.space[2], padding: T.space[4] },
          h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 8, height: 8, borderRadius: '50%', background: C.dataBar, flex: 'none' }),
          h('span', text(T, 'small', { fontWeight: 600, color: C.textPrimary }), t('Suivi actif')),
          h('span', text(T, 'small', { color: C.textSecondary }), t('Aucun jeu en cours'))),
      row({ justifyContent: 'space-between', padding: `${T.space[3]}px ${T.space[4]}px`, borderTop: `1px solid ${C.borderSubtle}` },
        h('span', text(T, 'small', { color: C.textSecondary }), t('Aujourd’hui')), D(T, now.todayMin, T.type.lead)),
      col({ padding: T.space[1], borderTop: `1px solid ${C.borderSubtle}` }, menuItem('Ouvrir Temps de Jeu'), menuItem('Quitter et arrêter le suivi'))));
}
