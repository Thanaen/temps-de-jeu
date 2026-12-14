// Planches du design system « Cadran » (taille fixe).
import fs from 'node:fs';
import path from 'node:path';
import { h, t, row, col, icon, dur, contrast, midTrunc } from './lib.mjs';
import { cover, monogram, liveDot } from './components.mjs';
import { D, button, segmented, toggle, bars, label, heatLevel, focusRing, readyCard, searchField, eraseAllDialog } from './cadran.mjs';
import { now, games, weekView } from './data.mjs';

const NB = ' ';
const tx = (T, size, extra = {}) => ({ fontFamily: T.font.text, fontSize: T.type[size], lineHeight: 1.35, ...extra });

function board(T, w, title, intro, ...content) {
  const C = T.color;
  return col({ width: w, boxSizing: 'border-box', padding: T.space[10], gap: T.space[8], background: C.bgApp, color: C.textPrimary, fontFamily: T.font.text },
    col({ gap: T.space[2], maxWidth: 760 },
      h('h1', { margin: 0, ...tx(T, 'h1', { fontWeight: 600, lineHeight: 1.2 }) }, t(title)),
      intro && h('p', { margin: 0, ...tx(T, 'body', { lineHeight: 1.5, color: C.textSecondary }) }, t(intro))),
    ...content);
}
const section = (T, name, ...c) => col({ gap: T.space[4] }, h('h2', { margin: 0, ...tx(T, 'body', { fontWeight: 600, color: T.color.textPrimary }) }, t(name)), ...c);
const note = (T, s) => h('span', tx(T, 'caption', { color: T.color.textSecondary, lineHeight: 1.45 }), t(s));

// ── Couleurs ──────────────────────────────────────────────────────────────
const USAGE = {
  bgApp: 'Fond de la fenêtre', bgSurface: 'Bandeau « En cours », bloc « Tout est prêt »', bgRaised: 'Boutons, menus, popover', bgHover: 'Survol',
  borderSubtle: 'Séparateurs de lignes, contour d’un jour à 0 min', borderStrong: 'Contour des contrôles, axe des graphiques, segment actif, fond d’un bouton enfoncé',
  textPrimary: 'Chiffres, noms de jeux, bascule activée, jour affiché', textSecondary: 'Libellés, légendes, pouce de défilement survolé', textTertiary: 'En-têtes de colonnes, jours',
  accent: 'Le présent : point « En cours », barre d’aujourd’hui ou de la semaine en cours, trait sous aujourd’hui', accentHover: 'Survol d’un fond d’accent', accentText: 'Texte « En cours »', onAccent: 'Texte posé sur l’accent',
  dataBar: 'Barres des périodes passées, barres de part, contour du segment actif, pouce de défilement', dataBarMuted: 'Jour à 0 min dans un graphique', dataTrack: 'Piste des barres de part',
  danger: 'Suppression seulement : une session, un jeu, toutes les données', focusRing: 'Anneau de focus clavier : 2 px, séparé du composant par 2 px de fond',
};
const GROUPS = [
  ['Fonds', ['bgApp', 'bgSurface', 'bgRaised', 'bgHover']],
  ['Bordures', ['borderSubtle', 'borderStrong']],
  ['Texte', ['textPrimary', 'textSecondary', 'textTertiary']],
  ['Accent', ['accent', 'accentHover', 'accentText', 'onAccent']],
  ['Données', ['dataBar', 'dataBarMuted', 'dataTrack']],
  ['États', ['danger', 'focusRing']],
];
const snake = (k) => k.replace(/[A-Z]/g, (m) => '_' + m.toLowerCase());
function palette(T, name) {
  const C = T.color;
  const sw = (key) => {
    const ratio = /^(text|accentText|danger)/.test(key) ? `${contrast(C[key], C.bgApp).toFixed(1).replace('.', ',')}:1 sur le fond` : key === 'onAccent' ? `${contrast(C.onAccent, C.accent).toFixed(1).replace('.', ',')}:1 sur l’accent` : /^(dataBar$|accent$|focusRing)/.test(key) ? `${contrast(C[key], C.bgApp).toFixed(1).replace('.', ',')}:1 sur le fond` : '';
    return row({ gap: T.space[3], alignItems: 'center', minHeight: 40 },
      h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 40, height: 32, borderRadius: T.radius.md, background: C[key], border: `1px solid ${C.borderStrong}`, boxSizing: 'border-box', flex: 'none' }),
      col({ flex: 1, minWidth: 0, gap: 1 },
        row({ gap: T.space[2], alignItems: 'baseline' }, h('span', { fontFamily: T.font.num, fontSize: T.type.small, color: C.textPrimary }, t(snake(key))), h('span', { fontFamily: T.font.num, fontSize: T.type.caption, color: C.textSecondary }, t(C[key]))),
        note(T, USAGE[key] + (ratio ? ` · ${ratio}` : ''))));
  };
  return col({ flex: '1 1 0', minWidth: 0, gap: T.space[5], padding: T.space[6], background: C.bgApp, border: `1px solid ${C.borderStrong}`, borderRadius: T.radius.lg, boxSizing: 'border-box' },
    h('h2', { margin: 0, ...tx(T, 'lead', { fontWeight: 600, color: C.textPrimary }) }, t(name)),
    ...GROUPS.map(([g, keys]) => col({ gap: T.space[2] }, h('h3', { margin: 0, ...tx(T, 'caption', { fontWeight: 500, color: C.textTertiary }) }, t(g)), ...keys.map(sw))),
    col({ gap: T.space[2] },
      h('h3', { margin: 0, ...tx(T, 'caption', { fontWeight: 500, color: C.textTertiary }) }, t('Calendrier : heat_0 à heat_4')),
      row({ gap: T.space[2] }, ...C.heat.map((c, i) => col({ gap: T.space[1], alignItems: 'flex-start' },
        h('span', { $: { 'aria-hidden': 'true' }, display: 'flex', alignItems: 'flex-start', width: 56, height: 36, padding: 6, boxSizing: 'border-box', borderRadius: T.radius.md, background: c, border: i === 0 ? `1px solid ${C.borderSubtle}` : 'none', fontFamily: T.font.text, fontSize: T.type.caption, fontWeight: 500, lineHeight: 1, color: contrast(C.textPrimary, c) >= contrast(C.bgApp, c) ? C.textPrimary : C.bgApp }, t(String(i))),
        h('span', { fontFamily: T.font.num, fontSize: 11, color: C.textSecondary }, t(c))))),
      note(T, 'heat_0 : aucun temps de jeu ; la case est creuse (couleur du fond de la fenêtre, contour border_subtle), pour que « joué ou non » se lise à la forme et pas à une nuance de gris. heat_1 à heat_4 : quatre paliers égaux jusqu’à la plus grosse journée de la période affichée (échelle d’au moins 2 h). Le numéro du jour prend la couleur de texte la plus lisible sur chaque teinte.')));
}
export function colors(themes) {
  const T = themes.cadranDark;
  return board(T, 1240, 'Couleurs',
    'Un seul accent, réservé au présent : le jeu en cours, aujourd’hui, la semaine ou le mois en cours. Tout le reste est neutre, y compris les écarts entre périodes et les contrôles activés. Chaque token existe en sombre et en clair, avec le même nom.',
    row({ gap: T.space[6], alignItems: 'stretch' }, palette(themes.cadranDark, 'Sombre'), palette(themes.cadranLight, 'Clair')));
}

// ── Typographie et mesures ────────────────────────────────────────────────
export function typography(themes) {
  const T = themes.cadranDark, C = T.color;
  const spec = (token, sample, meta, style) => row({ gap: T.space[6], alignItems: 'baseline', padding: `${T.space[3]}px 0`, borderTop: `1px solid ${C.borderSubtle}` },
    h('span', { width: 88, flex: 'none', fontFamily: T.font.num, fontSize: T.type.small, color: C.textPrimary }, t(token)),
    h('span', { flex: 1, minWidth: 0, ...style }, sample),
    h('span', { width: 300, flex: 'none', ...tx(T, 'caption', { color: C.textSecondary }) }, t(meta)));
  const txt = (size, weight, s) => h('span', tx(T, size, { fontWeight: weight, color: C.textPrimary, lineHeight: 1.2 }), t(s));
  const spaces = Object.values(T.space);
  return board(T, 1240, 'Typographie et mesures',
    'Deux familles embarquées dans l’app (licence OFL). Instrument Sans porte tous les textes. Azeret Mono porte les chiffres d’une durée : sa chasse fixe garde les compteurs immobiles quand ils changent.',
    section(T, 'Échelle',
      col({ borderBottom: `1px solid ${C.borderSubtle}` },
        spec('hero', D(T, 125, T.type.hero, { optical: true }), '88 · Azeret Mono 400 · le temps du jour', {}),
        spec('display', D(T, 700, T.type.display, { optical: true }), '40 · Azeret Mono 400 · total d’une période ou d’un jeu', {}),
        spec('h1', txt('h1', 600, 'Astérie'), '24 / 1,2 · Instrument Sans 600 · nom du jeu sur sa fiche', {}),
        spec('title', txt('title', 600, 'Novembre 2026'), '20 / 1,2 · 600 · titre d’écran', {}),
        spec('lead', row({ gap: T.space[4], alignItems: 'baseline' }, txt('lead', 500, 'Rouille & Braise'), D(T, 215, T.type.lead)), '16 · 500 · lignes de liste et leur durée', {}),
        spec('body', txt('body', 500, 'Cette semaine'), '14 / 1,35 · 400 ou 500 · libellés, onglets, texte courant', {}),
        spec('small', txt('small', 400, '2 h 25 de plus que la semaine dernière à ce stade'), '13 · 400 ou 500 · légendes, boutons', {}),
        spec('caption', txt('caption', 400, 'lun. · Dernière session · 4 h 40'), '12 · plus petit corps autorisé', {}))),
    row({ gap: T.space[12], alignItems: 'flex-start' },
      col({ flex: '1 1 0', minWidth: 0, gap: T.space[8] },
        section(T, 'Écrire une durée',
          row({ gap: T.space[8], alignItems: 'baseline' }, D(T, 125, T.type.h1), D(T, 41, T.type.h1), D(T, 0, T.type.h1)),
          note(T, 'Heures et minutes, jamais de secondes. Chiffres en Azeret Mono, unité en Instrument Sans 500 dans la couleur secondaire. À partir de 32 px, l’unité passe à 42 % du corps, sans descendre sous 13 px. Dans une phrase, la durée s’écrit en texte courant avec des espaces insécables : « 2 h 25 de plus ». L’heure d’horloge suit le format du système : 20:12. Les chiffres écrits en Instrument Sans (valeurs des barres, heures, numéros du calendrier) utilisent ses chiffres tabulaires (fonctionnalité OpenType tnum, présente dans la fonte) ; si GPUI ne l’active pas, ces chiffres passent en Azeret Mono.')),
        section(T, 'Aligner chiffres, unités et noms',
          row({ gap: T.space[8], alignItems: 'baseline' }, D(T, 125, T.type.display, { optical: true }), row({ gap: T.space[4], alignItems: 'baseline' }, h('span', tx(T, 'lead', { fontWeight: 500 }), t('Astérie')), D(T, 310, T.type.lead))),
          note(T, 'Sur les maquettes, chiffres, unité et nom partagent leur ligne de base. GPUI, lui, aligne les bas des boîtes de texte : sa mise en page ne connaît que la taille d’un texte. Deux règles donnent le même résultat. Une : dans une rangée, tous les textes ont le même interligne (le nom et la durée d’une ligne de jeu : 1,35). Deux : quand deux corps se suivent, le plus petit reçoit une marge basse égale à l’écart des lignes de base ; la ligne de base d’un texte est à corps × ((interligne − montée − descente) / 2 + descente) du bas de sa boîte. Montée et descente lues dans les fontes : 0,937 et 0,230 pour Azeret Mono, 0,970 et 0,250 pour Instrument Sans. Avec un interligne de 1 : unité du hero (37 px à côté de 88) 8 px ; unité du display (17 px à côté de 40) 3 px ; une valeur de 24 px à côté d’une valeur de 40 px, 2 px. À confirmer par un essai au plan technique.')),
        section(T, 'Rayons',
          row({ gap: T.space[6], alignItems: 'flex-end' }, ...[['sm', 2, 'barres'], ['cover', 4, 'jaquettes'], ['md', 6, 'boutons, cases'], ['lg', 10, 'menus, popover, bloc « Tout est prêt »']].map(([k, v, u]) => col({ gap: T.space[2] },
            h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 56, height: 56, background: C.bgRaised, border: `1px solid ${C.borderStrong}`, borderRadius: v, boxSizing: 'border-box' }),
            h('span', { fontFamily: T.font.num, fontSize: T.type.caption, color: C.textPrimary }, t(`${k} · ${v}`)), note(T, u)))))),
      col({ flex: '1 1 0', minWidth: 0, gap: T.space[8] },
        section(T, 'Espacements',
          row({ gap: T.space[3], alignItems: 'flex-end', flexWrap: 'wrap' }, ...spaces.map((v) => col({ gap: T.space[2], alignItems: 'center' },
            h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: v, height: v, background: C.dataBar, borderRadius: 1 }),
            h('span', { fontFamily: T.font.num, fontSize: T.type.caption, color: C.textSecondary }, t(String(v)))))),
          note(T, 'Base 4 px. Marges de page 32, gouttière entre colonnes 48, entre blocs 24 ou 32, à l’intérieur d’une ligne 8, 12 ou 16.')),
        section(T, 'Fenêtre',
          note(T, 'Barre de titre du système sur les trois OS. Taille minimale 820 × 660 : les deux colonnes de l’accueil tiennent sans défilement. Sous 740 px de haut, l’accueil montre 4 jeux au lieu de 5, pour que le lien vers les autres reste visible. Contenu limité à 1 200 px de large et centré au-delà. Cibles cliquables de 32 px de haut au minimum.')))));
}

// ── Composants ────────────────────────────────────────────────────────────
export function components(themes) {
  const T = themes.cadranDark, C = T.color;
  const states = ['Repos', 'Survol', 'Focus clavier', 'Désactivé'];
  const stKey = [undefined, 'hover', 'focus', 'disabled'];
  const btnRow = (kind, lbl, opts = {}) => row({ gap: T.space[5] }, h('span', { width: 88, ...tx(T, 'caption', { color: C.textSecondary }) }, t(kind)), ...stKey.map((s) => h('span', { width: 150, display: 'flex' }, button(T, kind, lbl, { ...opts, state: s }))));
  const menuItem = (ic, s, danger, hover) => h('button', { $: { type: 'button', role: 'menuitem' }, display: 'flex', alignItems: 'center', gap: T.space[3], width: '100%', height: 32, padding: `0 ${T.space[3]}px`, border: 'none', borderRadius: T.radius.md, background: hover ? C.bgHover : 'transparent', color: danger ? C.danger : C.textPrimary, cursor: 'pointer', textAlign: 'left', ...tx(T, 'small', { fontWeight: 500, lineHeight: 1 }) }, icon(ic, 16), t(s));
  const floating = { background: C.bgRaised, border: `1px solid ${C.borderStrong}`, borderRadius: T.radius.lg, boxShadow: '0 12px 32px rgba(0,0,0,0.5)', boxSizing: 'border-box' };
  const tab = (name, on, focus) => h('span', { display: 'flex', alignItems: 'center', height: 52, boxSizing: 'border-box', padding: `0 ${T.space[2]}px`, borderBottom: `2px solid ${on ? C.textPrimary : 'transparent'}`, borderTop: '2px solid transparent', ...tx(T, 'body', { fontWeight: 500, color: on ? C.textPrimary : C.textSecondary }) },
    h('span', { display: 'flex', alignItems: 'center', height: 28, padding: '0 6px', margin: '0 -6px', borderRadius: T.radius.md, ...(focus ? { boxShadow: `0 0 0 2px ${C.focusRing}` } : {}) }, t(name)));
  const cap = (s, el) => col({ gap: T.space[2], alignItems: 'flex-start' }, el, note(T, s));
  // Ligne de jeu : le bouton « … » occupe une place réservée entre le nom et la durée.
  const listRow = (state) => row({ gap: T.space[4], padding: `${T.space[2]}px ${T.space[3]}px`, borderRadius: T.radius.md, background: state === 'hover' ? C.bgHover : 'transparent', ...(state === 'focus' ? { boxShadow: focusRing(T) } : {}) },
    state === 'nocover' ? monogram(T, 'Prototype Lumen', 32) : cover('rouille', 32, T.radius.cover, C.borderSubtle),
    h('span', { flex: 1, minWidth: 0, ...tx(T, 'lead', { fontWeight: 500, color: C.textPrimary }) }, t(state === 'nocover' ? 'Prototype Lumen' : 'Rouille & Braise')),
    h('span', { display: 'flex', alignItems: 'center', width: 32, height: 0, flex: 'none' }, (state === 'hover' || state === 'focus') && button(T, 'ghost', '', { ic: 'more', aria: 'Corriger', state: state === 'hover' ? 'hover' : undefined })),
    D(T, state === 'nocover' ? 45 : 215, T.type.lead));
  const stateRow = (name, el) => row({ gap: T.space[4] }, h('span', { width: 104, flex: 'none', ...tx(T, 'caption', { color: C.textTertiary }) }, t(name)), h('div', { flex: 1, minWidth: 0 }, el));
  // Case du calendrier : mêmes règles que l'écran Historique.
  const cell = (lvl, { sel, today, future, hover, focus } = {}, n = '14') => {
    const bg = future ? 'transparent' : C.heat[lvl];
    const fg = future ? C.textTertiary : contrast(C.textPrimary, bg) >= contrast(C.bgApp, bg) ? C.textPrimary : C.bgApp;
    const num = tx(T, 'caption', { lineHeight: 1, fontWeight: sel || today ? 600 : 500, color: fg });
    const box = { position: 'relative', display: 'flex', width: 64, height: 44, boxSizing: 'border-box', borderRadius: T.radius.md };
    if (sel) return h('span', { ...box, alignItems: 'stretch', padding: 1, border: `2px solid ${C.textPrimary}`, background: C.bgApp, ...(focus ? { boxShadow: focusRing(T) } : {}) }, h('span', { flex: 1, display: 'flex', alignItems: 'flex-start', boxSizing: 'border-box', padding: T.space[2] - 3, borderRadius: T.radius.md - 3, background: bg, ...num }, t(n)));
    const bw = !future && (hover || lvl === 0) ? 1 : 0;
    return h('span', { ...box, alignItems: 'flex-start', padding: T.space[2] - bw, background: bg, border: bw ? `1px solid ${hover ? C.textSecondary : C.borderSubtle}` : 'none', ...(focus ? { boxShadow: focusRing(T) } : {}), ...num }, t(n),
      today && h('span', { $: { 'aria-hidden': 'true' }, position: 'absolute', left: -bw, right: -bw, bottom: -5 - bw, height: 2, borderRadius: 1, background: C.accent }));
  };
  const strip = (...c) => row({ gap: T.space[3], flexWrap: 'wrap', minHeight: 28 }, ...c);
  const idle = h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 8, height: 8, borderRadius: '50%', background: C.dataBar });
  const pickRow = (id, min, hover) => row({ gap: T.space[3], height: 44, padding: `0 ${T.space[2]}px`, borderRadius: T.radius.md, background: hover ? C.bgHover : 'transparent' },
    cover(id, 24, T.radius.cover, C.borderSubtle), h('span', { flex: 1, minWidth: 0, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis', ...tx(T, 'small', { fontWeight: 500, color: C.textPrimary }) }, t(games[id].name)), D(T, min, T.type.small));
  const cut = (s, n = 32) => (s.length <= n ? s : `${s.slice(0, n - 1).trimEnd()}…`);
  const linkLike = (s, hover, ic = 'chevronRight') => h('span', { display: 'inline-flex', alignItems: 'center', gap: T.space[1], minHeight: 32, whiteSpace: 'nowrap', ...tx(T, 'small', { fontWeight: 500, color: hover ? C.textPrimary : C.textSecondary }) }, t(s), icon(ic, 14));
  const settingsIcon = (on, hover) => h('span', { display: 'flex', alignItems: 'center', justifyContent: 'center', width: 32, height: 32, borderRadius: T.radius.md, color: on || hover ? C.textPrimary : C.textSecondary, background: on ? C.bgRaised : hover ? C.bgHover : 'transparent' }, icon('settings', 18));
  // Barre de défilement : GPUI n'en dessine pas. Pouce de 8 px, sans piste.
  const scrollDemo = (hover) => h('div', { position: 'relative', width: 220, height: 132, boxSizing: 'border-box', border: `1px solid ${C.borderSubtle}`, borderRadius: T.radius.md, overflow: 'hidden', padding: `0 ${T.space[4]}px` },
    ...['Astérie', 'Rouille & Braise', 'Orbite basse', 'Le Dernier Phare'].map((n, i) => h('div', { display: 'flex', alignItems: 'center', height: 40, borderTop: i ? `1px solid ${C.borderSubtle}` : 'none', ...tx(T, 'small', { color: C.textSecondary }) }, t(n))),
    h('span', { $: { 'aria-hidden': 'true' }, position: 'absolute', right: 2, top: 2, width: 8, height: 56, borderRadius: T.radius.full, background: hover ? C.textSecondary : C.dataBar }));
  const toastBox = (s, undo = 'Annuler') => row({ gap: T.space[4], padding: `${T.space[2]}px ${T.space[2]}px ${T.space[2]}px ${T.space[4]}px`, maxWidth: 480, ...floating, borderRadius: T.radius.md, boxShadow: `0 8px 24px ${C.shadow}` },
    h('span', { flex: 1, minWidth: 0, ...tx(T, 'small', { color: C.textPrimary, lineHeight: 1.4 }) }, t(s)), button(T, 'secondary', undo));
  return board(T, 1240, 'Composants',
    'Peu de composants, tous plats. Le relief est réservé à ce qui flotte au-dessus de la fenêtre : menus, infobulles, messages d’annulation, fenêtre de confirmation, popover de la zone de notification.',
    row({ gap: T.space[12], alignItems: 'flex-start' },
      col({ flex: '1.25 1 0', minWidth: 0, gap: T.space[8] },
        section(T, 'Boutons (hauteur 32)',
          row({ gap: T.space[5] }, h('span', { width: 88 }), ...states.map((s) => h('span', { width: 150, ...tx(T, 'caption', { color: C.textTertiary }) }, t(s)))),
          btnRow('secondary', 'C’est un jeu'), btnRow('ghost', 'Annuler'), btnRow('danger', 'Supprimer'), btnRow('primary', 'Réessayer'),
          row({ gap: T.space[5] }, h('span', { width: 88, ...tx(T, 'caption', { color: C.textTertiary }) }, t('Enfoncé')), h('span', { width: 150, display: 'flex' }, button(T, 'secondary', 'C’est un jeu', { state: 'active' })), h('span', { width: 150, display: 'flex' }, button(T, 'ghost', 'Annuler', { state: 'active' })), h('span', { width: 150 }), h('span', { width: 150 })),
          note(T, 'Le bouton secondaire est le bouton par défaut. Enfoncé, un bouton secondaire ou ghost prend le fond border_strong, sans changer de taille : rien n’étant animé, c’est le retour immédiat du clic. Le bouton plein en accent n’apparaît sur aucun écran courant : il reste en réserve pour une action unique à confirmer. Focus clavier : deux ombres étalées, 2 px de la couleur du fond puis 2 px de focus_ring, sur tous les composants.')),
        section(T, 'Onglets, sélecteur, bascule',
          row({ gap: T.space[10], alignItems: 'flex-start', flexWrap: 'wrap' },
            cap('Actif, repos, focus clavier', row({ gap: T.space[2] }, tab('Accueil', true), tab('Historique', false), tab('Jeux', false, true))),
            cap('Segment actif : fond et contour ; focus clavier sur « Année »', h('span', { display: 'flex', alignItems: 'center', height: 52 }, segmented(T, ['Semaine', 'Mois', 'Année'], 1, 'Exemple de sélecteur', 2))),
            cap('Activée, à l’arrêt, focus clavier, inactive', row({ gap: T.space[2], height: 52 }, toggle(T, true, 'Exemple activé'), toggle(T, false, 'Exemple à l’arrêt'), toggle(T, true, 'Exemple avec le focus', true), toggle(T, false, 'Exemple inactif', { disabled: true })))),
          note(T, 'La barre d’onglets fait 52 px de haut. Focus d’un onglet : anneau de 2 px autour du libellé, dans une boîte de 32 px qui tient dans la barre ; focus d’un segment : anneau de 2 px collé au segment. L’onglet actif se distingue par la couleur du texte et un trait de 2 px, sans changer de graisse : les voisins ne bougent pas. Le segment actif se lit sans la couleur du texte ; la zone de clic d’un segment prend toute la hauteur du cadre, soit 32 px. La bascule activée est claire, jamais orange : l’accent reste réservé au présent. Zone cliquable de la bascule : 44 × 32. Bascule inactive : à l’arrêt, piste vide, contour gardé, pastille en text_primary à 45 %, comme le texte d’un bouton désactivé ; elle reste atteignable au clavier pour que sa description soit lue, mais ne change pas d’état ; un seul cas, le démarrage automatique coupé depuis les réglages du système. La description d’un réglage est lue comme la description de son contrôle : un lecteur d’écran entend la phrase sur l’adresse IP en arrivant sur « Accès à Internet ».')),
        section(T, 'Ligne de jeu',
          col({ gap: T.space[2], maxWidth: 600 }, stateRow('Repos', listRow()), stateRow('Survol', listRow('hover')), stateRow('Focus clavier', listRow('focus')), stateRow('Sans jaquette', listRow('nocover'))),
          note(T, 'Un clic sur la ligne ouvre la fiche du jeu. Pour corriger sans quitter l’écran : clic droit sur la ligne, ou bouton « … » qui apparaît au survol et au focus clavier, à une place réservée entre le nom et la durée (rien ne se décale). Les deux ouvrent le menu Corriger : deux interactions suffisent. Le fond du survol et l’anneau du focus débordent de 12 px de chaque côté du contenu, avec un rayon md : la jaquette, le nom et la durée ne bougent pas, et les séparateurs gardent la largeur du contenu. Même règle sur le bandeau « En cours ». Quand la ligne elle-même ne se clique pas (sessions de la fiche d’un jeu), le bouton « … » reste visible. Un jeu sans jaquette montre ses initiales sur un fond neutre. Sous une liste coupée, « et 4 autres jeux cette semaine » ou « Les 31 sessions » déplie la liste sur place et la page s’allonge ; « Réduire la liste » la referme. Aucun nouvel écran.')),
        section(T, 'Barres',
          h('div', { maxWidth: 440 }, bars(T, weekView.days.map((d, i) => ({ ...d, hover: i === 2, focus: !!d.selected })), { height: 72, ariaLabel: 'Exemple de graphique par jour' })),
          note(T, 'Dans l’ordre : jour passé, jour à 0 min, survol (mer. 2), jour passé, jour affiché avec le focus clavier (ven. 4), aujourd’hui (sam. 5), jour à venir.'),
          note(T, 'La valeur est écrite au-dessus de chaque barre : pas d’axe à lire. La barre la plus haute donne l’échelle, avec un plancher d’une heure : une minute isolée ne remplit pas le graphique. La hauteur du graphique est fixe. Les colonnes se partagent toute la largeur ; la barre elle-même ne dépasse pas 64 px (72 dans l’historique et sur la fiche) et reste centrée dans sa colonne. Un graphique garde ses emplacements vides : 7 jours, 8 semaines, 12 mois ; les huit semaines se remplissent par la droite, la semaine en cours reste à droite. Aujourd’hui en accent, y compris son trait quand il est à 0 min ; un autre jour à 0 min garde un trait gris, un jour à venir ou d’avant le début du suivi reste vide. Historique par semaine : un clic sur une colonne affiche ce jour à droite ; la colonne a un survol (fond bg_hover) et un focus (anneau autour du libellé), les flèches gauche et droite passent d’un jour à l’autre et l’affichent aussitôt (la sélection suit le focus), et le jour affiché porte le même signe que dans le calendrier, 2 px de text_primary puis 1 px de fond. Historique par année : un clic sur un mois ouvre ce mois. Accueil et fiche d’un jeu : les barres ne se cliquent pas, elles n’ont que leur infobulle, donc pas de survol. Seule exception à « une durée ne s’arrondit pas » : le graphique des douze mois écrit des heures arrondies sans unité (« 49 », « < 1 »), sous la mention « Par mois, en heures » ; la valeur exacte reste dans l’infobulle. Le graphique de la semaine sur l’accueil (par jour) et celui de la fiche d’un jeu (par semaine) font de même dès qu’une colonne atteint 100 h : mention « Par jour, en heures » au-dessus du graphique de l’accueil, titre « Temps de jeu par semaine, en heures » sur la fiche ; la mention prend la place de la marge au-dessus du graphique, sans décaler les barres. Second écart : faute de place, une colonne de moins d’une minute s’écrit « < 1 min » au-dessus de sa barre ; l’infobulle donne « moins de 1 min ». Chaque colonne entière, barre et libellé du jour, porte l’infobulle.')),
        section(T, 'Fusionner avec…',
          row({ gap: T.space[6], alignItems: 'flex-start', flexWrap: 'wrap' },
            col({ $: { role: 'dialog', 'aria-label': 'Fusionner Prototype Lumen avec un autre jeu' }, width: 312, padding: T.space[2], gap: T.space[2], ...floating },
              h('span', { padding: `${T.space[1]}px ${T.space[2]}px 0`, ...tx(T, 'caption', { color: C.textSecondary }) }, t('Fusionner « Prototype Lumen » avec')),
              searchField(T, { width: '100%', on: C.bgRaised, state: 'focus' }),
              col({ $: { role: 'listbox', 'aria-label': 'Jeux' } }, pickRow('asterie', 2535, true), pickRow('rouille', 1640), pickRow('orbite', 1105), pickRow('phare', 545))),
            col({ flex: '1 1 200px', minWidth: 0, gap: T.space[3] },
              note(T, 'S’ouvre depuis le menu Corriger, ancré à la ligne. La liste suit l’ordre de l’écran Jeux ; le focus arrive dans le champ, taper filtre, Entrée valide ; Échap vide le champ s’il contient du texte, sinon ferme le menu. Recherche sans résultat : « Aucun jeu ne correspond à « lum ». » Six lignes visibles au plus, puis la liste défile à l’intérieur avec le même pouce ; le menu s’ouvre vers le haut si la place manque sous la ligne. Le jeu choisi garde son nom et sa jaquette, les sessions et les temps s’additionnent. Pas de fenêtre de confirmation : un message propose d’annuler.'),
              note(T, 'Une fusion se défait aussi plus tard (FR-025) : le menu Corriger d’un jeu issu d’une fusion gagne une entrée par jeu absorbé, « Séparer Prototype Lumen », sous « Fusionner avec… » ; au-delà de trois, une seule entrée « Séparer… » ouvre leur liste, titrée « Jeux fusionnés avec Astérie ». Dans l’entrée, un nom long est coupé par la fin, nom complet en infobulle ; le menu ne dépasse pas 320 px. Le jeu séparé revient dans Jeux avec son nom, sa jaquette et ses sessions d’origine, et le message « Prototype Lumen et Astérie sont de nouveau séparés. » propose d’annuler. La recherche de Jeux trouve aussi un jeu par le nom d’un jeu qu’il a absorbé : c’est le chemin pour le retrouver.')))),
        section(T, 'Boutons à icône, liens',
          row({ gap: `${T.space[4]}px ${T.space[8]}px`, alignItems: 'flex-start', flexWrap: 'wrap' },
            cap('Flèche de période : repos, survol, désactivée', row({ gap: T.space[2] }, button(T, 'secondary', '', { ic: 'chevronLeft', aria: 'Exemple au repos' }), button(T, 'secondary', '', { ic: 'chevronLeft', aria: 'Exemple survolé', state: 'hover' }), button(T, 'secondary', '', { ic: 'chevronRight', aria: 'Exemple désactivé', state: 'disabled' }))),
            cap('Crayon et « … » : repos, survol', row({ gap: T.space[2] }, button(T, 'ghost', '', { ic: 'pencil', aria: 'Renommer' }), button(T, 'ghost', '', { ic: 'more', aria: 'Corriger', state: 'hover' }))),
            cap('Réglages : repos, survol, écran affiché', row({ gap: T.space[2] }, settingsIcon(false), settingsIcon(false, true), settingsIcon(true))),
            cap('Lien : repos, survol', row({ gap: T.space[5] }, linkLike('2 programmes non reconnus', false), linkLike('et 4 autres jeux cette semaine', true, 'chevronDown')))),
          note(T, 'Flèches de période : bouton secondaire à icône seule, désactivé quand il n’y a rien avant (début du suivi) ou rien après (période en cours). Crayon et « … » d’une ligne : ghost. Le « … » de la fiche d’un jeu est secondaire, parce qu’il reste visible. Icône Réglages : 32 × 32, fond bg_raised quand l’écran Réglages est affiché. Liens, retours et dépliants : text_secondary au repos, text_primary au survol, anneau au focus. Le bandeau « En cours », cliquable, prend le fond bg_hover au survol.'),
          note(T, 'Mesures des éléments sans état : ligne de programme, pavé « ? » de 40 × 40 (rayon md, fond bg_raised, contour border_subtle), nom en lead 500, détail en small, 72 px de haut ; ligne de session de la fiche, 52 px, jour en body, heures en small, durée en body ; barre de part, 4 px de haut, rayon sm, piste data_track, part data_bar, jamais moins de 2 px ; légende du calendrier, cinq carrés de 16 px de heat_0 à heat_4 entre « Moins » et « Plus ». Pied des Réglages quand une mise à jour existe : « Temps de Jeu 0.1.0 · Version 0.2.0 disponible », sans notification. Tant que l’écran Réglages n’existe pas, ce signal prend une place provisoire dans la barre d’onglets, en text_secondary, graisse 400, sans allure de lien. « CSV » et « JSON » sont désactivés tant qu’il n’y a aucun jeu, et la description devient « Rien à exporter pour l’instant. » ; « Tout effacer… » l’est tant qu’il n’y a rien à effacer, avec « Rien à effacer pour l’instant. ». Désactivé, un bouton danger prend la couleur de texte du bouton secondaire désactivé : le rouge à 45 % serait illisible. Lancement au démarrage coupé depuis les réglages du système : l’app ne le réactive pas d’elle-même ; la bascule est à l’arrêt et inactive, sa description devient « Lancement désactivé dans les réglages du système : c’est là qu’il peut être réactivé. En attendant, le suivi ne démarre qu’à l’ouverture de Temps de Jeu. », et le bandeau le signale (voir Bandeau « En cours ») ; à voir au plan technique : un lien « Ouvrir les réglages du système » sous la description, là où le système le permet. Une description de réglage tient en paragraphes de 560 px de large au plus, séparés de 8 px ; dès qu’un réglage a une description, son contrôle s’aligne sur la ligne du titre.')),
        section(T, 'Champ de recherche',
          row({ gap: `${T.space[4]}px ${T.space[6]}px`, alignItems: 'flex-start', flexWrap: 'wrap' },
            cap('Repos', searchField(T)), cap('Survol', searchField(T, { state: 'hover' })), cap('Focus', searchField(T, { state: 'focus' })), cap('Rempli', searchField(T, { value: 'orb' }))),
          note(T, 'Sur Jeux, dans le bloc d’en-tête fixe, à gauche du tri, dès qu’il y a au moins deux jeux. 220 × 32 px ; dans « Fusionner avec… », le même champ sur toute la largeur du menu. Fond bg_surface (bg_hover au survol), contour border_strong, rayon md, loupe de 16 px et texte indicatif en text_tertiary, texte saisi en small text_primary. La liste se filtre à chaque frappe, d’un coup, sur le nom du jeu, sans tenir compte des majuscules, des accents ni des ligatures (« coeur » trouve « Cœur ») ; le tri reste appliqué et le compteur devient « 2 sur 9 jeux ». Le contour seul ne suffit pas à trouver le champ : la loupe et le texte indicatif (5,4:1) le portent. Sans résultat, les en-têtes de colonnes restent : « Aucun jeu ne correspond à « donjon ». » (saisie coupée à 24 caractères) et un bouton « Afficher tous les jeux » prennent la place des lignes.'),
          note(T, 'Clavier : Ctrl+F ou Cmd+F place le focus dans le champ ; flèche Bas passe à la première ligne, Entrée ouvre le premier résultat ; Échap vide le champ, un second Échap rend le focus à la liste. La croix, cible de 32 px, n’existe que si le champ contient du texte ; elle est hors de l’ordre de tabulation (Échap fait la même chose), text_secondary au repos, text_primary sur bg_hover au survol. Après la croix ou « Afficher tous les jeux », le focus revient dans le champ. La recherche survit à un aller-retour vers la fiche d’un jeu ; elle est effacée quand on change d’onglet. Un texte plus long que le champ défile, la fin reste visible. Curseur de saisie : trait de 1 px en text_primary, 16 px de haut, fixe (il ne clignote pas) ; texte sélectionné sur fond data_bar, en text_primary ; valable aussi pour « Renommer ». Infobulle et nom accessible de la croix : « Vider la recherche » (« effacer » est réservé aux données). GPUI ne fournit pas de champ de saisie tout fait : à construire ou à prendre dans une bibliothèque, à vérifier au plan technique.')),
        section(T, 'Défilement',
          row({ gap: T.space[8], alignItems: 'flex-start', flexWrap: 'wrap' }, cap('Repos', scrollDemo(false)), cap('Survol ou glissement', scrollDemo(true))),
          note(T, 'La barre d’onglets et le bandeau « En cours » restent fixes. Tout ce qui est dessous défile d’un bloc : aucune colonne ne défile seule, une liste dépliée allonge la page. Deux exceptions, les listes longues : sur Jeux, le bloc d’en-tête entier (titre, recherche, tri, en-têtes de colonnes) reste fixe et seules les lignes défilent, le tri reste donc à portée à la 240e ligne ; de même sur Programmes écartés (titre et paragraphe). Un filet de 1 px, border_subtle, sous l’en-tête fixe marque le bord sous lequel les lignes défilent. Le message d’annulation est ancré à la fenêtre, pas à la page. GPUI fait défiler un conteneur mais ne dessine pas de barre : pouce de 8 px de large dans une zone de saisie de 16 px, rayon full, à 2 px du bord droit de la fenêtre, data_bar au repos, text_secondary au survol et pendant le glissement ; pas de piste, 32 px de haut au minimum, visible dès que le contenu dépasse. Molette, pavé tactile, glissement du pouce, Page précédente et Page suivante, Début et Fin. Quand on replie une liste, la page revient pour que le bouton reste visible.'))),
      col({ flex: '1 1 0', minWidth: 0, gap: T.space[8] },
        section(T, 'Textes longs et grands nombres',
          row({ gap: T.space[4], maxWidth: 420 },
            h('span', tx(T, 'lead', { fontWeight: 500, flex: 1, minWidth: 0, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }), t('Chroniques d’Aldéria : L’Héritage des Sept Couronnes – Édition définitive')),
            h('span', { flex: 'none', display: 'flex' }, D(T, 1200004, T.type.lead))),
          h('span', tx(T, 'lead', { fontWeight: 500, color: C.textPrimary, whiteSpace: 'nowrap' }), t(midTrunc('Chroniques-d-Alderia-L-Heritage-des-Sept-Couronnes-Win64-Shipping.exe'))),
          note(T, 'Un nom de jeu tient sur une ligne et se coupe par la fin ; le titre de la fiche, lui, passe à la ligne. Un nom de programme se coupe au milieu, pour garder la fin qui distingue deux exécutables. Quand un nom est coupé, et seulement alors, le nom complet est en infobulle. Une durée ne se coupe jamais et ne rétrécit jamais : c’est le nom qui cède. Milliers séparés par un écart dans le composant Durée et par une espace insécable dans le texte. Moins d’une minute s’écrit « moins de 1 min » ; « 0 min » veut dire zéro. L’accueil montre 5 jeux, puis « et 4 autres jeux cette semaine ». Accords : « 0 jeu », « 1 jeu », « 2 jeux ». Une liste vide dit en une phrase ce qui la remplira.')),
        section(T, 'Bandeau « En cours »',
          strip(liveDot(T), h('span', tx(T, 'small', { fontWeight: 600, color: C.accentText }), t('En cours')), cover('asterie', 28, T.radius.cover, C.borderSubtle), h('span', tx(T, 'lead', { fontWeight: 600 }), t('Astérie')), D(T, 84, T.type.lead, { weight: 500 }), h('span', tx(T, 'small', { color: C.textSecondary }), t('depuis 20:12'))),
          strip(idle, h('span', tx(T, 'small', { fontWeight: 600 }), t('Suivi actif')), h('span', tx(T, 'small', { color: C.textSecondary }), t('Aucun jeu en cours'))),
          strip(h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 8, height: 8, boxSizing: 'border-box', borderRadius: '50%', border: `1.5px solid ${C.dataBar}` }), h('span', tx(T, 'small', { fontWeight: 600 }), t('Suivi à l’arrêt')), h('span', tx(T, 'small', { color: C.textSecondary }), t('Le temps de jeu n’est pas mesuré'))),
          strip(idle, h('span', tx(T, 'small', { fontWeight: 600 }), t('Suivi actif')), h('span', tx(T, 'small', { color: C.textSecondary }), t('Redémarrer Temps de Jeu pour l’afficher ici'))),
          strip(liveDot(T), h('span', tx(T, 'small', { fontWeight: 600, color: C.accentText }), t('En cours')), cover('asterie', 28, T.radius.cover, C.borderSubtle), h('span', tx(T, 'lead', { fontWeight: 600 }), t('Astérie')), D(T, 1520, T.type.lead, { weight: 500 }), h('span', tx(T, 'small', { color: C.textSecondary }), t('depuis le 13 oct., 10:16'))),
          strip(idle, h('span', tx(T, 'small', { fontWeight: 600 }), t('Suivi actif')), h('span', tx(T, 'small', { color: C.textSecondary }), t('Aucun jeu en cours')), h('span', { display: 'inline-flex', alignItems: 'center', gap: T.space[1], ...tx(T, 'small', { color: C.textSecondary }) }, icon('help', 14), t('Mesure moins fine sur ce système'))),
          strip(idle, h('span', tx(T, 'small', { fontWeight: 600 }), t('Suivi actif')), h('span', tx(T, 'small', { color: C.textSecondary }), t('Aucun jeu en cours')), linkLike('Lancement au démarrage désactivé', false)),
          note(T, 'Toujours présent, hauteur fixe de 60 px : quand rien ne tourne, il confirme que le suivi fonctionne, et rien ne bouge quand un jeu démarre. Si le système n’indique pas quelle fenêtre est au premier plan, le bandeau le dit sans alarme, avec cette infobulle : « Ce système n’indique pas quelle fenêtre est au premier plan. Le temps compte tant que le jeu tourne, hors périodes d’inactivité. » Sur ces systèmes, l’infobulle de « Temps de jeu » devient : « Temps actif : le jeu tourne, avec une action dans les 5 dernières minutes. Ce système n’indique pas quelle fenêtre est au premier plan. » Quand le lancement au démarrage a été coupé depuis les réglages du système, le bandeau au repos porte le lien « Lancement au démarrage désactivé », qui ouvre les Réglages : sans lui, rien ne dirait hors des Réglages que le suivi ne reprendra pas au prochain démarrage. Le lien disparaît une fois les Réglages ouverts, ou dès que le système le réautorise : qui l’a coupé exprès n’est pas relancé, la description du réglage suffit ensuite. S’il s’ajoute à « Mesure moins fine sur ce système », les deux tiennent à 820 px, le lien en dernier. Pendant un jeu, le bandeau ne montre que le jeu. Si la session a commencé un autre jour, l’heure s’écrit avec sa date : « depuis le 13 oct., 10:16 ». Si l’agent de suivi n’est plus joignable, le bandeau passe à « Suivi à l’arrêt » avec « Le temps de jeu n’est pas mesuré », le point devient un cercle vide ; l’accueil garde les dernières données lues. Si l’agent parle un protocole que cette fenêtre ne comprend pas, le bandeau reste « Suivi actif » et dit « Redémarrer Temps de Jeu pour l’afficher ici » : le suivi, lui, continue.')),
        section(T, 'Cases du calendrier',
          row({ gap: `${T.space[4]}px ${T.space[3]}px`, alignItems: 'flex-start', flexWrap: 'wrap' },
            cap('0 min', cell(0)), cap('Jour joué', cell(2)), cap('Survol', cell(2, { hover: true })), cap('Jour affiché', cell(1, { sel: true })), cap('Jour affiché', cell(4, { sel: true }, '21')), cap('Aujourd’hui', cell(1, { today: true }, '5')), cap('À venir', cell(0, { future: true }, '6')), cap('Focus clavier', cell(2, { sel: true, focus: true }))),
          note(T, 'Quatre teintes pour les jours joués, relatives à la plus grosse journée du mois affiché. Un jour à 0 min est une case creuse ; un jour à venir ou d’avant le début du suivi n’a que son numéro. Jour affiché : 2 px de text_primary, puis 1 px de fond, puis la teinte, pour rester visible sur la teinte la plus claire comme sur la plus sombre. Aujourd’hui : numéro en gras et trait d’accent sous la case, toujours sur le fond de la fenêtre. L’anneau extérieur n’appartient qu’au focus clavier : les trois peuvent se cumuler. Au clavier, la sélection suit le focus, comme dans un groupe de boutons radio : Tab entre dans le calendrier sur le jour affiché, les flèches passent d’un jour à l’autre et l’affichent aussitôt. Il n’y a donc jamais deux cases cerclées.')),
        section(T, 'Corriger en un geste',
          row({ gap: T.space[5], alignItems: 'flex-start', flexWrap: 'wrap' },
            col({ $: { role: 'menu', 'aria-label': 'Corriger le jeu' }, width: 216, padding: T.space[1], ...floating }, menuItem('pencil', 'Renommer'), menuItem('merge', 'Fusionner avec…', false, true), menuItem('ban', 'Ce n’est pas un jeu'), h('span', { $: { role: 'separator' }, display: 'block', height: 1, margin: `${T.space[1]}px 0`, background: C.borderSubtle }), menuItem('trash', 'Supprimer le jeu', true)),
            col({ $: { role: 'menu', 'aria-label': 'Corriger un jeu issu d’une fusion' }, width: 240, padding: T.space[1], ...floating }, menuItem('pencil', 'Renommer'), menuItem('merge', 'Fusionner avec…'), menuItem('split', 'Séparer Prototype Lumen'), menuItem('ban', 'Ce n’est pas un jeu'), h('span', { $: { role: 'separator' }, display: 'block', height: 1, margin: `${T.space[1]}px 0`, background: C.borderSubtle }), menuItem('trash', 'Supprimer le jeu', true)),
            col({ $: { role: 'menu', 'aria-label': 'Actions sur la session' }, width: 216, padding: T.space[1], ...floating }, menuItem('trash', 'Supprimer la session', true))),
          note(T, 'Dans l’ordre : menu Corriger d’un jeu ; le même pour un jeu issu d’une fusion ; menu d’une session sur la fiche.'),
          toastBox('blender.exe ne sera plus proposé. Temps observé effacé.'),
          toastBox(`${cut(games.alderia ? games.alderia.name : 'Chroniques d’Aldéria : L’Héritage des Sept Couronnes – Édition définitive')} n’est plus suivi. Sessions effacées.`),
          toastBox(`${cut(games.alderia ? games.alderia.name : 'Chroniques d’Aldéria : L’Héritage des Sept Couronnes – Édition définitive')} supprimé avec son historique. Il sera de nouveau suivi s’il est relancé.`),
          note(T, 'Pas de fenêtre de confirmation, sauf pour « Tout effacer… » : l’action s’applique tout de suite et un message propose de l’annuler pendant 8 secondes. Il est ancré en bas à gauche du contenu, à 24 px du bas de la fenêtre : les boutons des lignes sont à droite, il ne les recouvre pas. Largeur maximale de 480 px, deux lignes au plus ; dans le message, un nom de jeu est coupé par la fin à 32 caractères et un nom de programme au milieu, comme dans les listes. Dans un menu, l’entrée survolée ou atteinte au clavier prend le fond bg_hover. Le délai repart à chaque nouvelle action et s’arrête tant que le pointeur ou le focus est sur le message, ou que la fenêtre est inactive. « Annuler » défait toutes les actions encore dans le délai ; dès qu’il y en a plusieurs, le bouton s’écrit « Tout annuler » et le message dit tout ce qu’il défait (voir « Plusieurs actions »). Seules les actions que le suivi sait défaire proposent « Annuler » : « C’est un jeu » et « Proposer de nouveau » ne se défont pas, leur message n’a pas de bouton et attend que celui qui défait s’en aille, sans entrer dans son compte. « Ce n’est pas un jeu » se défait ensuite dans Réglages, Programmes écartés ; le temps effacé ne revient pas. Au clavier : Ctrl+Z (Cmd+Z sur macOS) annule l’action tant que le message est affiché, même si le focus est dans un champ de saisie (sans message, il y défait la frappe), et après le retrait d’une ligne le focus passe à la ligne suivante, ou à la précédente si c’était la dernière.'),
          note(T, 'Messages sans bouton, l’action ne se défaisant pas : « TerraNova.x86_64 est maintenant un jeu. Temps observé ajouté aux statistiques. » · « obs64.exe sera de nouveau proposé à son prochain lancement. » (le programme redevient non reconnu et se propose quand il tourne de nouveau). Ce qui n’a pas eu lieu se dit de même : « TerraNova.x86_64 est resté dans la liste : la décision n’a pas pu être enregistrée. » · « obs64.exe est resté écarté : la demande n’a pas pu être enregistrée. » · « TerraNova.x86_64 est resté écarté : l’annulation n’a pas abouti. »'),
          note(T, 'Autres messages : « Session supprimée. » · « Astérie n’est plus suivi. Sessions effacées. » · « Astérie supprimé avec son historique. Il sera de nouveau suivi s’il est relancé. » (s’il tourne à ce moment-là : « Astérie supprimé avec son historique. Sa session en cours repart de zéro. ») · « Prototype Lumen fusionné avec Astérie. » · « Prototype Lumen et Astérie sont de nouveau séparés. »'),
          toastBox('2 programmes ne seront plus proposés. Temps observé effacé.', 'Tout annuler'),
          note(T, 'Plusieurs actions qui se défont, dans le délai : « 2 programmes ne seront plus proposés. Temps observé effacé. » · « 2 sessions supprimées. » · « 2 jeux ne sont plus suivis. Sessions effacées. » · « 2 jeux supprimés avec leur historique. Ils seront de nouveau suivis s’ils sont relancés. » · tout autre mélange : « 3 modifications effectuées. »'),
          note(T, 'Menu d’une session dans l’historique : les trois premières entrées du jeu, un séparateur, puis « Supprimer la session ». Sur la fiche d’un jeu, le menu d’une session n’a que « Supprimer la session ».')),
        section(T, 'Fenêtre de confirmation',
          row({ gap: T.space[5], alignItems: 'flex-start', flexWrap: 'wrap' }, cap('Sur le voile du thème sombre', h('div', { display: 'flex', padding: T.space[6], borderRadius: T.radius.md, background: 'rgba(0,0,0,0.6)' }, eraseAllDialog(T))), cap('Après l’effacement : message sans bouton', h('div', { display: 'inline-flex', alignItems: 'center', minHeight: 50, boxSizing: 'border-box', padding: `${T.space[2]}px ${T.space[4]}px`, ...floating }, h('span', tx(T, 'small', { lineHeight: 1.4 }), t('Toutes les données ont été effacées.'))))),
          note(T, 'Une seule action en ouvre une, parce qu’elle est définitive : « Tout effacer… » dans les Réglages. Les points de suspension annoncent la fenêtre. 420 px de large au plus, centrée dans la fenêtre de l’app, à 24 px au moins des bords ; fond bg_raised, contour border_strong, rayon lg, ombre ; le reste de l’app est voilé (noir à 60 %, 40 % en thème clair), sans flou. Elle apparaît et disparaît d’un coup. La phrase « Cet effacement est définitif. » a sa propre ligne, en text_primary. Le bouton de suppression est en danger, à droite.'),
          note(T, 'Clavier : le focus arrive sur « Annuler » et Tab tourne entre les deux boutons sans sortir de la fenêtre. Échap et un clic sur le voile annulent ; Entrée active le bouton qui a le focus. Après « Annuler », le focus revient au bouton « Tout effacer… ». L’anneau de focus est séparé du bouton par 2 px de bg_raised, le fond de la fenêtre. Un lecteur d’écran lit le titre, puis les trois paragraphes.'),
          note(T, 'Après « Tout effacer » : la fenêtre se ferme et l’écran reste sur Réglages. Un message sans bouton, « Toutes les données ont été effacées. », s’affiche 8 secondes à l’emplacement du message d’annulation ; il est annoncé aux lecteurs d’écran. Le focus va au titre « Réglages », sans anneau : il sert au lecteur d’écran, et Tab mène ensuite à « Thème ». Si aucun jeu ne tourne, « Tout effacer… » est désormais désactivé, sa description devient « Rien à effacer pour l’instant. » et l’accueil revient à son état de premier lancement. Si un jeu tourne, il reste suivi : sa session repart de zéro à cet instant, le bandeau affiche « moins de 1 min », le bouton reste actif et l’accueil montre ce seul jeu. Le lien « programmes non reconnus » de la barre disparaît dans les deux cas.'),
          note(T, '« Supprimer le jeu » n’ouvre pas de fenêtre : le jeu et son historique disparaissent tout de suite, l’écran revient à Jeux et le message « Astérie supprimé avec son historique. Il sera de nouveau suivi s’il est relancé. » propose d’annuler pendant 8 secondes, comme pour une session. Dans le menu, les deux entrées voisines ont une infobulle : « Ce n’est pas un jeu », « Erreur de détection : efface ses sessions ; ce programme ne sera plus suivi. » ; « Supprimer le jeu », « Efface son historique ; il sera de nouveau suivi s’il est relancé. » « Ce n’est pas un jeu » corrige une erreur de détection et écarte le programme ; « Supprimer le jeu » efface l’historique d’un vrai jeu, temps importé compris, et ce jeu sera de nouveau suivi à partir de zéro s’il est relancé. S’il tourne à ce moment-là, sa session en cours repart de zéro une fois le délai passé.')),
        section(T, 'Renommer sur place, infobulle',
          row({ gap: T.space[6], alignItems: 'center', flexWrap: 'wrap' },
            h('label', { display: 'flex', flexDirection: 'column', gap: T.space[1] }, h('span', tx(T, 'caption', { color: C.textSecondary }), t('Nom du jeu')),
              h('input', { $: { type: 'text', value: 'Astérie' }, width: 220, height: 36, boxSizing: 'border-box', padding: `0 ${T.space[3]}px`, borderRadius: T.radius.md, border: `1px solid ${C.borderStrong}`, boxShadow: focusRing(T), background: C.bgSurface, color: C.textPrimary, ...tx(T, 'lead', { fontWeight: 600 }) })),
            h('span', { $: { role: 'tooltip' }, padding: `${T.space[1]}px ${T.space[2]}px`, borderRadius: T.radius.md, background: C.bgRaised, border: `1px solid ${C.borderStrong}`, boxShadow: `0 8px 24px ${C.shadow}`, ...tx(T, 'small', { color: C.textPrimary }) }, t(`vendredi 4 décembre${NB}: 4${NB}h${NB}40`))),
          note(T, 'Entrée valide, Échap annule ; un nom vide garde l’ancien nom, sans message. Une infobulle ne répète jamais un texte déjà visible : elle sert aux boutons à icône seule, aux noms coupés, aux barres, aux cases et aux libellés à expliquer. Un libellé à expliquer (« Temps de jeu », « Jeu ouvert », « Avant le suivi ») reçoit le focus clavier, et son explication est lue comme sa description. L’infobulle s’ancre à l’élément qui la porte : sous lui, alignée sur son bord gauche, sur son bord droit pour une icône à l’extrémité de la fenêtre ; elle ne recouvre jamais l’élément, reste à 8 px au moins des bords de la fenêtre, 360 px de large au plus, avec l’ombre du token shadow. Le nom coupé d’un jeu du bandeau place la sienne sous le bandeau. L’infobulle apparaît d’un coup, sans fondu : après 400 ms de survol, tout de suite au focus clavier, et sans délai quand on passe d’une barre ou d’une case à sa voisine.')),
        section(T, 'Zone de notification',
          note(T, 'Windows et macOS : le popover dessiné sur l’écran A-Zone-notification. Linux : beaucoup de bureaux n’acceptent qu’un menu natif ; les mêmes lignes deviennent alors des entrées de menu, dans le même ordre (jeu en cours et sa durée, temps du jour, Ouvrir Temps de Jeu, Quitter et arrêter le suivi), sans jaquette. Ce menu natif est aussi le repli accepté sur Windows et macOS si le popover, une fenêtre sans bordure posée près de l’icône, s’avère trop coûteux : GPUI ne fournit pas l’icône de zone de notification.')),
        section(T, 'Premier lancement',
          row({ gap: T.space[5], alignItems: 'flex-start', flexWrap: 'wrap' },
            cap('Aucune session mesurée', h('div', { width: 300, padding: `0 ${T.space[3]}px` }, h('div', { marginTop: -T.space[4] }, readyCard(T)))),
            cap('Un programme non reconnu attend', h('div', { width: 300, padding: `0 ${T.space[3]}px` }, h('div', { marginTop: -T.space[4] }, readyCard(T, 1))))),
          cap('Thème clair', h('div', { width: 300, padding: `${T.space[3]}px ${T.space[5]}px ${T.space[4]}px`, background: themes.cadranLight.color.bgApp, borderRadius: T.radius.md }, h('div', { marginTop: -T.space[4] }, readyCard(themes.cadranLight)))),
          note(T, 'Tant qu’aucune session n’a été mesurée, que la bibliothèque soit vide ou ne contienne que des jeux importés, l’accueil garde sa structure à zéro (chiffres, graphique de la semaine déjà en place) et ce bloc tient la place de la liste des jeux. Fond bg_surface, contour border_subtle, rayon lg ; le fond déborde de 12 px de chaque côté pour que le texte reste aligné sur la colonne. Icônes de 16 px, garantie en caption sous un filet. Si un programme non reconnu attend, la deuxième ligne devient un lien vers Programmes non reconnus, et le lien de la barre du haut reste affiché. À la première session, le bloc est remplacé d’un coup par la liste ; rien d’autre ne change de place.')),
        section(T, 'Icônes',
          row({ gap: `${T.space[3]}px ${T.space[5]}px`, flexWrap: 'wrap' }, ...['settings', 'chevronLeft', 'chevronRight', 'chevronDown', 'chevronUp', 'back', 'more', 'pencil', 'merge', 'split', 'ban', 'x', 'trash', 'download', 'help', 'play', 'clock', 'lock'].map((n) => row({ gap: T.space[2], width: 132 }, h('span', { display: 'flex', color: C.textPrimary }, icon(n, 18)), h('span', { fontFamily: T.font.num, fontSize: T.type.caption, color: C.textSecondary }, t(n))))),
          note(T, 'Icônes au trait de style Lucide (licence ISC), dessinées sur 24 px, trait de 1,75, teintées par la couleur du texte. Trois tailles : 14 px dans un lien ou une légende, 16 px dans un bouton ou un menu, 18 px pour Réglages et le pavé « ? ». Un jeu sans jaquette montre ses initiales ; s’il n’a ni lettre ni chiffre, le pavé reste vide.')))));
}

// ── Mouvement ─────────────────────────────────────────────────────────────
export function motion(themes) {
  const T = themes.cadranDark, C = T.color;
  const file = path.resolve(import.meta.dirname, 'motion.json');
  if (!fs.existsSync(file)) return null;
  const M = JSON.parse(fs.readFileSync(file, 'utf8'));
  const cellS = (w) => ({ width: w, flex: w ? 'none' : 1, minWidth: 0, ...tx(T, 'small', { color: C.textSecondary, lineHeight: 1.45 }) });
  const head = (s, w) => h('span', { ...cellS(w), ...tx(T, 'caption', { color: C.textTertiary }) }, t(s));
  return board(T, 1240, 'Mouvement', M.intro,
    section(T, 'Tokens',
      row({ gap: T.space[8], flexWrap: 'wrap', alignItems: 'flex-start' }, ...M.tokens.map((k) => col({ gap: 2 }, h('span', { fontFamily: T.font.num, fontSize: T.type.small, color: C.textPrimary }, t(k.name)), h('span', { fontFamily: T.font.num, fontSize: T.type.caption, color: C.textSecondary }, t(k.value)), note(T, k.use))))),
    section(T, 'Ce qui bouge',
      col({},
        row({ gap: T.space[5], paddingBottom: T.space[2] }, head('Élément', 200), head('But', 190), head('Recette', 0), head('Mouvement réduit', 220)),
        ...M.kept.map((a) => row({ gap: T.space[5], alignItems: 'flex-start', padding: `${T.space[3]}px 0`, borderTop: `1px solid ${C.borderSubtle}` },
          h('span', { ...cellS(200), color: C.textPrimary, fontWeight: 500 }, t(a.where)), h('span', cellS(190), t(a.why)), h('span', cellS(0), t(a.recipe)), h('span', cellS(220), t(a.reduced)))))),
    section(T, 'Règles communes',
      h('ul', { margin: 0, padding: 0, listStyle: 'none', display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: `${T.space[3]}px ${T.space[8]}px` }, ...(M.rules || []).map((r) => h('li', tx(T, 'small', { color: C.textSecondary, lineHeight: 1.45 }), h('strong', { fontWeight: 500, color: C.textPrimary }, t(r.what + ' ')), t(r.why))))),
    section(T, 'Ce qui ne bouge pas, et pourquoi',
      h('ul', { margin: 0, padding: 0, listStyle: 'none', display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: `${T.space[3]}px ${T.space[8]}px` }, ...M.rejected.map((r) => h('li', tx(T, 'small', { color: C.textSecondary, lineHeight: 1.45 }), h('strong', { fontWeight: 500, color: C.textPrimary }, t(r.what + ' ')), t(r.why))))));
}

export function boards(themes) {
  const T = themes.cadranDark;
  const list = [
    { file: 'DS-Couleurs', title: 'Couleurs', body: colors(themes), w: 1240, h: 1466 },
    { file: 'DS-Typographie', title: 'Typographie et mesures', body: typography(themes), w: 1240, h: 1028 },
    { file: 'DS-Composants', title: 'Composants', body: components(themes), w: 1240, h: 1300 },
  ];
  const m = motion(themes);
  if (m) list.push({ file: 'DS-Mouvement', title: 'Mouvement', body: m, w: 1240, h: 990 });
  return list.map((b) => ({ ...b, T, row: 4, kind: 'fixed' }));
}
