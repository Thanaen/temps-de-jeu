// Directions B « Relevé » et C « Jaquette » : écran d'accueil seulement.
import { h, t, row, col, icon, dur, cover, bigDur, liveDot } from './components.mjs';
import { games, now } from './data.mjs';

const NB = ' ';
const delta = now.weekMin - now.lastWeekMin;
const deltaText = `${dur(delta)} de plus que la semaine dernière à ce stade`;
const unknownText = `${now.unknownCount}${NB}programmes non reconnus`;

// ───────────────────────────── B. Relevé ─────────────────────────────
export function homeB(T) {
  const C = T.color;
  const tab = (labelTxt, on) => h('a', { $: { href: '#', ...(on ? { 'aria-current': 'page' } : {}) }, display: 'flex', alignItems: 'center', height: 40, boxSizing: 'border-box', borderBottom: `2px solid ${on ? C.textPrimary : 'transparent'}`, borderTop: '2px solid transparent', fontFamily: T.font.text, fontSize: 14, fontWeight: 500, color: on ? C.textPrimary : C.textSecondary, textDecoration: 'none' }, t(labelTxt));
  const strong = (s) => h('strong', { fontWeight: 600, color: C.textPrimary }, t(s));
  const H = 112;
  const g = games[now.playing.game];
  const max = Math.max(...now.weekDays.map((d) => d.min || 0));
  const colStyle = { flex: '1 1 0', minWidth: 0, maxWidth: 64 };
  const bars = now.weekDays.map((d) => col({ ...colStyle, justifyContent: 'flex-end', gap: 4 },
    h('span', { textAlign: 'center', fontSize: 12, lineHeight: 1.3, minHeight: 16, color: d.today ? C.accentText : C.textSecondary, fontWeight: d.today ? 600 : 400, fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }, t(d.min === null ? '' : dur(d.min))),
    d.min === null ? '' : d.min === 0 ? h('div', { height: 2, background: C.dataBarMuted }) : h('div', { height: Math.round((d.min / max) * H), background: d.today ? C.accent : C.dataBar, borderRadius: '2px 2px 0 0' })));
  const labels = now.weekDays.map((d) => h('span', { ...colStyle, textAlign: 'center', fontSize: 12, color: d.today ? C.textPrimary : C.textTertiary, fontWeight: d.today ? 600 : 400 }, t(d.d)));
  const cell = { padding: '10px 0', borderTop: `1px solid ${C.borderSubtle}` };
  const rows = now.weekByGame.map((it, i) => h('a', { $: { href: '#' }, display: 'flex', alignItems: 'center', gap: 12, textDecoration: 'none', color: C.textPrimary, ...cell },
    h('span', { width: 16, color: C.textTertiary, fontSize: 13, fontVariantNumeric: 'tabular-nums' }, t(String(i + 1))),
    h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, cover(it.game, 28, 2)),
    h('span', { flex: 1, minWidth: 0, fontSize: 15, fontWeight: 500, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }, t(games[it.game].name)),
    h('span', { $: { title: `${Math.round((it.min / now.weekMin) * 100)}${NB}% du temps de jeu de la semaine` }, width: 48, textAlign: 'right', color: C.textTertiary, fontSize: 13, fontVariantNumeric: 'tabular-nums' }, t(`${Math.round((it.min / now.weekMin) * 100)}${NB}%`)),
    h('span', { width: 64, textAlign: 'right', fontSize: 15, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }, t(dur(it.min)))));
  return col({ minHeight: '100vh', background: C.bgApp, color: C.textPrimary, fontFamily: T.font.text },
    h('nav', { $: { 'aria-label': 'Navigation principale' }, display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '0 16px', padding: '8px 40px' },
      row({ gap: 24 }, tab('Accueil', true), tab('Historique'), tab('Jeux')),
      row({ gap: 12, marginRight: -7 },
        h('a', { $: { href: '#' }, display: 'flex', alignItems: 'center', gap: 4, minHeight: 32, fontSize: 13, fontWeight: 500, color: C.textSecondary, textDecoration: 'none' }, t(unknownText), icon('chevronRight', 14)),
        h('a', { $: { href: '#', 'aria-label': 'Réglages', title: 'Réglages' }, color: C.textSecondary, display: 'flex', width: 32, height: 32, alignItems: 'center', justifyContent: 'center' }, icon('settings', 18)))),
    h('main', { padding: '20px 40px 40px', display: 'flex', flexDirection: 'column', gap: 32, maxWidth: 1200, boxSizing: 'border-box' },
      col({ gap: 12 },
        h('div', { fontSize: 13, color: C.textTertiary }, t(`Samedi 5${NB}décembre`)),
        h('h1', { margin: 0, fontFamily: T.font.display, fontSize: 'clamp(40px, 5.4vw, 60px)', lineHeight: 1.04, fontWeight: 700, color: C.textPrimary }, t('Aujourd’hui, '), h('span', { color: C.accentText, whiteSpace: 'nowrap' }, t(dur(now.todayMin))), t(`${NB}de${NB}jeu.`)),
        h('p', { margin: 0, fontSize: 16, lineHeight: 1.5, color: C.textSecondary, maxWidth: 640 }, t('Cette semaine, '), strong(dur(now.weekMin)), t(`. C’est ${deltaText}.`))),
      h('a', { $: { href: '#' }, display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap', padding: '10px 16px', background: C.bgSurface, border: `1px solid ${C.borderSubtle}`, borderRadius: T.radius.md, textDecoration: 'none', color: C.textPrimary },
        liveDot(T), h('span', { fontSize: 13, fontWeight: 600, color: C.accentText }, t('En cours')),
        h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, cover(now.playing.game, 28, 2)),
        h('span', { fontSize: 15, fontWeight: 600 }, t(g.name)),
        h('span', { fontSize: 15, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }, t(dur(now.playing.sessionMin))),
        h('span', { fontSize: 13, color: C.textSecondary }, t(`depuis ${now.playing.since}`))),
      h('div', { display: 'flex', flexWrap: 'wrap', gap: '32px 48px', alignItems: 'flex-start' },
        col({ flex: '1 1 320px', gap: 8, minWidth: 0 },
          h('div', { $: { role: 'img', 'aria-label': 'Temps de jeu par jour cette semaine' }, display: 'flex', alignItems: 'flex-end', gap: 12, height: H + 20, borderBottom: `1px solid ${C.textSecondary}` }, ...bars),
          h('div', { $: { 'aria-hidden': 'true' }, display: 'flex', gap: 12 }, ...labels)),
        col({ flex: '1 1 300px', gap: 8, minWidth: 0 },
          h('h2', { margin: 0, fontFamily: T.font.text, fontSize: 14, fontWeight: 600 }, t('Les plus joués cette semaine')),
          col({}, ...rows)))));
}

// ──────────────────────────── C. Jaquette ────────────────────────────
export function homeC(T) {
  const C = T.color;
  const g = games[now.playing.game];
  const heroBg = '#0A4340'; // couleur de la jaquette ramenée à une clarté fixe
  const railBtn = (name, lbl, on) => h('a', { $: { href: '#', ...(on ? { 'aria-current': 'page' } : {}) }, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: 4, width: 72, height: 56, borderRadius: T.radius.md, background: on ? C.bgRaised : 'transparent', color: on ? C.textPrimary : C.textSecondary, textDecoration: 'none', fontSize: 12, fontWeight: 600 }, icon(name, 20), t(lbl));
  const H = 72;
  const max = Math.max(...now.weekDays.map((d) => d.min || 0));
  const stacked = now.weekDays.map((d, i) => {
    const segs = now.weekByGame.filter((x) => x.days[i] > 0);
    const body = d.min === null ? '' : segs.length === 0 ? h('div', { width: 24, height: 2, background: C.dataBar }) : segs.map((x, k) => h('div', { $: { title: `${games[x.game].name} : ${dur(x.days[i])}` }, width: 24, height: Math.max(4, Math.round((x.days[i] / max) * H)), background: games[x.game].tint, borderRadius: k === segs.length - 1 ? '4px 4px 0 0' : 0 }));
    return col({ alignItems: 'center', gap: 6 },
      h('div', { width: 24, height: H, display: 'flex', flexDirection: 'column-reverse', gap: 2 }, body),
      h('span', { fontSize: 12, fontWeight: d.today ? 700 : 500, color: d.today ? C.textPrimary : C.textTertiary }, t(d.d.slice(0, 2))));
  });
  const tile = (flex, ...c) => col({ flex, minWidth: 0, background: C.bgSurface, border: `1px solid ${C.borderSubtle}`, borderRadius: T.radius.lg, padding: 20, gap: 8, boxSizing: 'border-box' }, ...c);
  const big = (min, size) => bigDur(T, min, size, { family: T.font.text, weight: 800, unitColor: C.textPrimary });
  return h('div', { display: 'flex', minHeight: '100vh', background: C.bgApp, color: C.textPrimary, fontFamily: T.font.text },
    h('nav', { $: { 'aria-label': 'Navigation principale' }, display: 'flex', flexDirection: 'column', justifyContent: 'space-between', alignItems: 'center', padding: '16px 8px', flex: 'none', position: 'sticky', top: 0, height: '100vh', boxSizing: 'border-box' },
      col({ gap: 4 }, railBtn('home', 'Accueil', true), railBtn('calendar', 'Historique'), railBtn('grid', 'Jeux')),
      railBtn('settings', 'Réglages')),
    h('main', { flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 16, padding: '16px 24px 24px 8px', maxWidth: 1200, boxSizing: 'border-box' },
      h('div', { display: 'flex', flexWrap: 'wrap', gap: 16 },
        tile('1 1 260px',
          h('div', { fontSize: 13, fontWeight: 600, color: C.textSecondary }, t('Aujourd’hui')),
          big(now.todayMin, T.type.hero),
          h('div', { fontSize: 13, color: C.textSecondary }, t(`2${NB}jeux`))),
        tile('1.4 1 360px',
          row({ justifyContent: 'space-between', alignItems: 'flex-end', gap: 16, flexWrap: 'wrap' },
            col({ gap: 8 },
              h('div', { fontSize: 13, fontWeight: 600, color: C.textSecondary }, t('Cette semaine')),
              big(now.weekMin, 40),
              h('div', { fontSize: 13, color: C.textSecondary, maxWidth: 220 }, t(deltaText))),
            h('div', { $: { role: 'img', 'aria-label': 'Temps de jeu par jour et par jeu cette semaine' }, display: 'flex', gap: 8, alignItems: 'flex-end' }, ...stacked)))),
      h('a', { $: { href: '#' }, display: 'flex', alignItems: 'center', gap: 16, flexWrap: 'wrap', padding: 16, borderRadius: T.radius.lg, background: `linear-gradient(100deg, ${heroBg} 0%, ${C.bgSurface} 85%)`, textDecoration: 'none', color: C.textPrimary },
        h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, cover(now.playing.game, 48, 6)),
        col({ gap: 4, flex: 1, minWidth: 160 },
          row({ gap: 8 }, h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 8, height: 8, borderRadius: '50%', background: C.textPrimary }), h('span', { fontSize: 13, fontWeight: 700 }, t('En cours'))),
          h('div', { fontSize: T.type.title, fontWeight: 800, lineHeight: 1.2 }, t(g.name))),
        row({ gap: 12, alignItems: 'baseline' }, big(now.playing.sessionMin, 32), h('span', { fontSize: 13, color: C.textSecondary }, t(`depuis ${now.playing.since}`)))),
      col({ gap: 12 },
        row({ justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' },
          h('div', { fontSize: 13, fontWeight: 600, color: C.textSecondary }, t('Les plus joués cette semaine')),
          h('a', { $: { href: '#' }, display: 'flex', alignItems: 'center', gap: 4, minHeight: 32, fontSize: 13, fontWeight: 600, color: C.textSecondary, textDecoration: 'none' }, t(unknownText), icon('chevronRight', 14))),
        h('div', { display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(min(200px, 100%), 1fr))', gap: 16 }, ...now.weekByGame.map((it) => h('a', { $: { href: '#' }, display: 'flex', alignItems: 'center', gap: 12, minWidth: 0, padding: 12, borderRadius: T.radius.lg, background: C.bgSurface, border: `1px solid ${C.borderSubtle}`, textDecoration: 'none', color: C.textPrimary },
          h('span', { $: { 'aria-hidden': 'true' }, display: 'flex' }, cover(it.game, 48, 6)),
          col({ gap: 4, minWidth: 0 },
            h('span', { fontSize: 14, fontWeight: 700, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }, t(games[it.game].name)),
            row({ gap: 8 }, h('span', { $: { 'aria-hidden': 'true' }, display: 'block', width: 8, height: 8, borderRadius: 2, background: games[it.game].tint }), h('span', { fontSize: 14, fontWeight: 600, color: C.textPrimary, fontVariantNumeric: 'tabular-nums' }, t(dur(it.min)))))))))));
}
