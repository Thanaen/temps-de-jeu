// Petit moteur de maquettes : tout est en styles inline, pour que le même
// balisage serve à l'aperçu local (Chrome headless) et aux artboards du canvas.

const UNITLESS = new Set([
  'flex', 'flexGrow', 'flexShrink', 'opacity', 'fontWeight', 'lineHeight',
  'zIndex', 'order', 'aspectRatio', 'WebkitLineClamp',
]);

const kebab = (k) => k.replace(/[A-Z]/g, (m) => '-' + m.toLowerCase());

export function css(style = {}) {
  return Object.entries(style)
    .filter(([, v]) => v !== undefined && v !== null && v !== false)
    .map(([k, v]) => {
      const val = typeof v === 'number' && !UNITLESS.has(k) ? `${v}px` : v;
      return `${kebab(k)}: ${val}`;
    })
    .join('; ');
}

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const escAttr = (s) => esc(s).replace(/"/g, '&quot;');

// h('div', {style}, ...children) ; les enfants texte sont échappés via t().
export function h(tag, style, ...children) {
  let attrs = '';
  if (style && style.$) {
    // Infobulles et libellés lus : même typographie française que le texte affiché.
    for (const [k, v] of Object.entries(style.$)) attrs += ` ${k}="${escAttr(k === 'title' || k === 'aria-label' ? typo(v) : v)}"`;
    style = { ...style };
    delete style.$;
  }
  const st = css(style || {});
  const kids = children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false).join('');
  if (tag === 'input') return `<${tag}${attrs}${st ? ` style="${st}"` : ''}>`;
  return `<${tag}${attrs}${st ? ` style="${st}"` : ''}>${kids}</${tag}>`;
}
// Typographie française appliquée à tout texte affiché : espace insécable après un chiffre
// (« 28 nov. », « 3 h 20 », « 1 204 fois »), avant « : ; ? ! » et à l'intérieur des guillemets.
export const typo = (s) => String(s)
  .replace(/(\d) (?=\S)/g, '$1\u00a0')
  .replace(/ ([:;?!»])/g, '\u00a0$1')
  .replace(/« /g, '«\u00a0')
  .replace(/\b(lun|mar|mer|jeu|ven|sam|dim)\. (?=\d)/gi, '$1.\u00a0')
  .replace(/\b(depuis|le|du|au|en) (?=\d)/g, '$1\u00a0')
  .replace(/\baucun réglage\b/gi, (m) => m.replace(/ /g, '\u00a0'));
export const t = (s) => esc(typo(s));
export const row = (style, ...c) => h('div', { display: 'flex', flexDirection: 'row', alignItems: 'center', ...style }, ...c);
export const col = (style, ...c) => h('div', { display: 'flex', flexDirection: 'column', ...style }, ...c);

// Icônes au trait (24×24, style Lucide, licence ISC), teintées par currentColor.
const ICONS = {
  home: '<path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V20h14V9.5"/>',
  calendar: '<rect x="3" y="4.5" width="18" height="16" rx="2"/><path d="M3 9.5h18M8 2.5v4M16 2.5v4"/>',
  grid: '<rect x="3.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.5"/>',
  settings: '<path d="M4 6h10M18 6h2M4 12h2M10 12h10M4 18h12M20 18h0"/><circle cx="16" cy="6" r="2"/><circle cx="8" cy="12" r="2"/><circle cx="18" cy="18" r="2"/>',
  chevronRight: '<path d="m9 6 6 6-6 6"/>',
  chevronLeft: '<path d="m15 6-6 6 6 6"/>',
  chevronDown: '<path d="m6 9 6 6 6-6"/>',
  chevronUp: '<path d="m6 15 6-6 6 6"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>',
  search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.5 15.5 5 5"/>',
  pencil: '<path d="M4 20h4L19 9l-4-4L4 16v4Z"/><path d="m13.5 6.5 4 4"/>',
  download: '<path d="M12 4v11M7.5 11 12 15.5 16.5 11M5 20h14"/>',
  play: '<path d="M6 3.5v17l14-8.5z"/>',
  clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>',
  lock: '<rect x="5" y="10.5" width="14" height="10" rx="2"/><path d="M8 10.5V7a4 4 0 0 1 8 0v3.5"/>',
  more: '<circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/>',
  arrowUpRight: '<path d="M7 17 17 7M9 7h8v8"/>',
  help: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.6 2.2c-.7.4-1.1.9-1.1 1.8M12 17h0"/>',
  merge: '<path d="M6 4v5a6 6 0 0 0 6 6h6M6 20v-5M15 12l3 3-3 3"/>',
  split: '<path d="M16 3h5v5M8 3H3v5M12 22v-8.3a4 4 0 0 0-1.172-2.872L3 3M15 9l6-6"/>',
  ban: '<circle cx="12" cy="12" r="10"/><path d="M4.9 4.9l14.2 14.2"/>',
  trash: '<path d="M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13M10 11v5M14 11v5"/>',
  wifiOff: '<path d="M3 3l18 18M8.5 16.5a5 5 0 0 1 7 0M5 13a10 10 0 0 1 4-2.5M19 13a10 10 0 0 0-5-2.8M2 9.5a15 15 0 0 1 4.5-3M22 9.5A15 15 0 0 0 10.5 5.6M12 20h0"/>',
  back: '<path d="M19 12H5M11 6l-6 6 6 6"/>',
  gamepad: '<rect x="2.5" y="7" width="19" height="11" rx="5"/><path d="M7 12.5h4M9 10.5v4M15.5 11.5h0M17.5 13.5h0"/>',
};
export function icon(name, size = 16, color = 'currentColor', label) {
  const a11y = label ? `role="img" aria-label="${escAttr(label)}"` : 'aria-hidden="true"';
  return `<svg ${a11y} width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="${color}" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" style="flex: none; display: block">${ICONS[name]}</svg>`;
}

// --- Durées -------------------------------------------------------------
export function hm(min) {
  return { h: Math.floor(min / 60), m: min % 60 };
}
// "2 h 05", "41 min", "0 min"
// Milliers à la française. Ni Instrument Sans ni Azeret Mono n'ont l'espace fine U+202F :
// dans le texte on met l'espace insécable U+00A0 ; dans le composant Durée, un écart de mise en page (groups).
export const groups = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ' ').split(' ');
export const grp = (n) => groups(n).join('\u00a0');
// Accord en français : 0 et 1 au singulier.
export const plural = (n, one, many) => `${grp(n)}\u00a0${n < 2 ? one : many}`;
// Une durée non nulle sous la minute s'écrit « moins de 1 min » ; « 0 min » est réservé au vrai zéro.
export function dur(min) {
  if (min > 0 && min < 1) return 'moins de 1\u00a0min';
  const { h: hh, m } = hm(min);
  if (hh === 0) return `${m}\u00a0min`;
  return `${grp(hh)}\u00a0h\u00a0${String(m).padStart(2, '0')}`;
}
// Durée lue par un lecteur d'écran : « 1 heure 24 minutes ».
export function durAria(min) {
  if (min > 0 && min < 1) return 'moins d’une minute';
  const { h: hh, m } = hm(min);
  const H = hh ? `${grp(hh)} heure${hh > 1 ? 's' : ''}` : '';
  const M = m || !hh ? `${m} minute${m > 1 ? 's' : ''}` : '';
  return [H, M].filter(Boolean).join(' ');
}
// Nom d'exécutable : coupe au milieu, au nombre de caractères, pour garder la fin (suffixe et extension).
export const midTrunc = (s, max = 44, tail = 14) => (s.length <= max ? s : `${s.slice(0, max - tail - 1)}…${s.slice(-tail)}`);
export const ord = (n) => (n === 1 ? '1er' : String(n));

// --- Contraste (WCAG) ------------------------------------------------------
function lum(hex) {
  const n = parseInt(hex.slice(1), 16);
  const c = [n >> 16, (n >> 8) & 255, n & 255].map((v) => {
    v /= 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}
export function contrast(a, b) {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

// --- Enveloppes ------------------------------------------------------------
export function previewPage({ title, body, bg, fontCss, extraCss = '', script = '' }) {
  return `<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<title>${esc(title)}</title>
<link rel="stylesheet" href="${fontCss}">
<style>
body{margin:0;background:${bg}}
input::placeholder{color:inherit;opacity:1}
${extraCss}
</style>
</head>
<body>
${body}
${script ? `<script>${script}</script>` : ''}
<script>document.documentElement.setAttribute('data-content-h', Math.ceil(document.body.getBoundingClientRect().height))</script>
</body>
</html>
`;
}

export function dcPage({ title, body, bg, fontsHref, w, h: hh, extraCss = '', logic = '' }) {
  return `<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<title>${esc(title)}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link href="${fontsHref}" rel="stylesheet">
<style>
body{margin:0;background:${bg}}
input::placeholder{color:inherit;opacity:1}
${extraCss}
</style>
</helmet>
${body}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":${w},"height":${hh}}}'>
${logic || `class Component extends DCLogic {
renderVals() {
return {};
}
}`}
</script>
</body>
</html>
`;
}
