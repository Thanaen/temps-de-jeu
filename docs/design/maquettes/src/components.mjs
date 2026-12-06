import { h, t, row, col, icon, dur, hm } from './lib.mjs';
import { games } from './data.mjs';

// Jaquette fictive (2:3). Dans l'app, c'est une image mise en cache.
export function cover(id, w, radius = 4, edge) {
  const g = games[id];
  const hh = Math.round(w * 1.5);
  const shapes = {
    disc: h('div', { position: 'absolute', width: w * 0.7, height: w * 0.7, borderRadius: '50%', background: g.c2, top: hh * 0.14, left: w * 0.42 }),
    band: h('div', { position: 'absolute', width: w * 2, height: w * 0.34, background: g.c2, top: hh * 0.3, left: -w * 0.5, transform: 'rotate(-24deg)' }),
    arc: h('div', { position: 'absolute', width: w * 1.3, height: w * 1.3, borderRadius: '50%', border: `${Math.max(2, w * 0.07)}px solid ${g.c2}`, top: hh * 0.34, left: -w * 0.35, boxSizing: 'border-box' }),
    beam: h('div', { position: 'absolute', width: w * 0.3, height: hh * 1.2, background: g.c2, top: -hh * 0.2, left: w * 0.55, transform: 'rotate(18deg)', opacity: 0.9 }),
  };
  return h('div', { $: { role: 'img', 'aria-label': `Jaquette\u00a0: ${g.name}` }, position: 'relative', width: w, height: hh, borderRadius: radius, background: g.c1, overflow: 'hidden', flex: 'none', boxSizing: 'border-box', ...(edge ? { border: `1px solid ${edge}` } : {}) }, shapes[g.shape]);
}

// Visuel de remplacement quand il n'y a pas de jaquette : initiales.
export function monogram(T, name, w, radius = T.radius.cover) {
  const seg = new Intl.Segmenter('fr', { granularity: 'grapheme' });
  const words = name.split(/[\s.\-_:]+/).filter((s) => /[\p{L}\p{N}]/u.test(s));
  const initials = words.slice(0, 2).map((s) => [...seg.segment(s)][0].segment.toLocaleUpperCase('fr')).join('');
  return h('div', { $: { role: 'img', 'aria-label': `Pas de jaquette pour ${name}` }, width: w, height: Math.round(w * 1.5), borderRadius: radius, background: T.color.bgRaised, border: `1px solid ${T.color.borderSubtle}`, boxSizing: 'border-box', display: 'flex', alignItems: 'center', justifyContent: 'center', flex: 'none', fontFamily: T.font.text, fontWeight: 600, fontSize: Math.max(11, Math.round(w * 0.34)), color: T.color.textSecondary }, initials ? t(initials) : icon('gamepad', Math.max(12, Math.round(w * 0.45))));
}

// Durée typographiée : chiffres dans la fonte numérique, unités plus petites.
export function bigDur(T, min, size, { color = T.color.textPrimary, unitColor = T.color.textSecondary, weight = 400, family = T.font.num, tabular = true } = {}) {
  const { h: hh, m } = hm(min);
  const unit = Math.round(size * 0.42);
  const num = (s) => h('span', { fontFamily: family, fontSize: size, fontWeight: weight, lineHeight: 1, color, fontVariantNumeric: tabular ? 'tabular-nums' : 'normal' }, t(s));
  const u = (s) => h('span', { fontFamily: T.font.text, fontSize: unit, fontWeight: 500, lineHeight: 1, color: unitColor }, t(s));
  const parts = hh > 0 ? [num(String(hh)), u('h'), num(String(m).padStart(2, '0'))] : [num(String(m)), u('min')];
  return h('div', { display: 'flex', alignItems: 'baseline', gap: Math.round(size * 0.12) }, ...parts);
}

export const liveDot = (T, size = 8) => h('span', { $: { class: 'live-dot', 'aria-hidden': 'true' }, display: 'block', width: size, height: size, borderRadius: '50%', background: T.color.accent, flex: 'none' });

export { h, t, row, col, icon, dur, hm };
