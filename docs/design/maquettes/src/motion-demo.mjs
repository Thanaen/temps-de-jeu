// Démonstration jouable des animations retenues. Une seule source pour l'aperçu local et l'artboard :
// l'état est porté par des classes sur la racine (.is-removed, .is-cover, .is-on, .is-slow, .is-reduce, .pulse-a/b),
// tout le mouvement est dans MOTION_CSS, avec les durées et courbes des tokens.
import { h, t, row, col, icon, dur } from './lib.mjs';
import { cover, monogram } from './components.mjs';
import { D, button, label } from './cadran.mjs';

export const W = 1120, H = 800;

export const motionCss = (T, M = T.motion) => `
.m{--k:1;--fast:calc(${M.fast}ms*var(--k));--base:calc(${M.base}ms*var(--k));--pulse:calc(${M.pulse}ms*var(--k));--out:${M.easeOut};--soft:${M.easeOutSoft};--inout:${M.easeInOut}}
.m.is-slow{--k:4}
.m.no-anim *{transition:none !important;animation:none !important}
.m button{font:inherit}
/* 1. Ligne retirée : le contenu (pas le séparateur) s'efface en 120 ms, la place se referme en 200 ms. La ligne est inerte dès le clic.
   Transitions : un second clic repart de l'état courant. Annulation : la place se rouvre d'abord (200 ms), le contenu revient sur les 120 dernières ms. */
.m .row-x{height:73px;overflow:hidden;transition:height var(--base) var(--out)}
.m .row-c{opacity:1;transition:opacity var(--fast) var(--soft) calc(80ms*var(--k))}
.m.rm-1 .r1,.m.rm-2 .r2,.m.rm-3 .r3{height:0;pointer-events:none;transition:height var(--base) var(--inout)}
.m.rm-1 .r1 .row-c,.m.rm-2 .r2 .row-c,.m.rm-3 .r3 .row-c{opacity:0;transition:opacity var(--fast) var(--soft)}
/* Dernière ligne retirée : la phrase d'état vide apparaît d'un coup à la fin du repli, et disparaît d'un coup à l'annulation. */
.m .empty{opacity:0}
.m.rm-1.rm-2.rm-3 .empty{opacity:1;transition:opacity 0s linear var(--base)}
/* 2. Message d'annulation : entre en 200 ms (fondu + 8 px), sort en 120 ms par le même chemin. */
.m .toast{opacity:0;transform:translateY(8px);pointer-events:none;transition:opacity var(--fast) var(--soft),transform var(--fast) var(--soft)}
.m.is-removed .toast{opacity:1;transform:translateY(0);pointer-events:auto;transition:opacity var(--base) var(--out),transform var(--base) var(--out)}
/* 3. Jaquette téléchargée : fondu de l'image par-dessus les initiales. Le retour à l'état initial est instantané. */
.m .cover-new{opacity:0}
.m.is-cover .cover-new{opacity:1;transition:opacity var(--base) var(--out)}
/* 4. Bascule : seule la pastille se déplace, en 120 ms, courbe douce. Les couleurs changent d'un coup :
   interpolées, la piste et la pastille se croiseraient au même gris et la pastille disparaîtrait un instant.
   Pas d'accent : activée = piste claire, pastille sombre. */
.m .tg{background:${T.color.bgRaised};border-color:${T.color.borderStrong}}
.m .tg-knob{background:${T.color.textSecondary};transform:translateX(0);transition:transform var(--fast) var(--soft)}
.m .hint{opacity:1;transition:opacity 0s linear var(--fast)}
.m.is-removed .hint{opacity:0;transition:none}
.m.is-on .tg{background:${T.color.textPrimary};border-color:${T.color.textPrimary}}
.m.is-on .tg-knob{background:${T.color.bgApp};transform:translateX(16px)}
/* 5. Point « En cours » : trois battements en cosinus puis fixe. Deux noms d'animation identiques pour pouvoir rejouer. */
@keyframes live-pulse-a{0%,100%{opacity:1}50%{opacity:.35}}
@keyframes live-pulse-b{0%,100%{opacity:1}50%{opacity:.35}}
.m .dot{animation:none}
.m.pulse-a .dot{animation:live-pulse-a var(--pulse) ${M.easeSine} 3}
.m.pulse-b .dot{animation:live-pulse-b var(--pulse) ${M.easeSine} 3}
/* Réglages de la démonstration */
.m .seg{background:transparent;color:${T.color.textSecondary};border:1px solid transparent}
.m:not(.is-slow) .seg-real,.m.is-slow .seg-slow,.m:not(.is-reduce) .seg-full,.m.is-reduce .seg-less{background:${T.color.borderStrong};border-color:${T.color.dataBar};color:${T.color.textPrimary}}
.m button:focus-visible{outline:none;box-shadow:0 0 0 2px ${T.color.bgApp},0 0 0 4px ${T.color.focusRing}}
/* Mouvement réduit : moins et plus doux, pas zéro. Plus aucun déplacement ni repli animé ; la ligne part d’un coup et le point reste fixe. Restent les fondus d’arrivée : message d’annulation et jaquette. */
.m.is-reduce .row-x,.m.is-reduce .row-c,.m.is-reduce .empty{transition:none !important}
.m.is-reduce .toast,.m.is-reduce.is-removed .toast{transform:none;transition:opacity var(--fast) var(--soft)}
.m.is-reduce .tg-knob{transition:none}
.m.is-reduce .dot{animation:none}
@media (prefers-reduced-motion: reduce){
.m .row-x,.m .row-c,.m .empty{transition:none !important}
.m .toast,.m.is-removed .toast{transform:none;transition:opacity var(--fast) var(--soft)}
.m .tg-knob{transition:none}
.m .dot{animation:none !important}
}
`;

// État → classes. Le même texte de fonction sert à l'aperçu et à l'artboard.
export const CLS_FN = `function clsOf(s){return ['m',s.r1&&'rm-1',s.r2&&'rm-2',s.r3&&'rm-3',(s.r1||s.r2||s.r3)&&'is-removed',s.cover&&'is-cover',s.on&&'is-on',s.slow&&'is-slow',s.reduce&&'is-reduce',s.pulse&&(s.pulse%2?'pulse-b':'pulse-a')].filter(Boolean).join(' ')}`;
const NAMES = ['TerraNova.x86_64', 'blender.exe', 'Launcher.exe'];
const MSG1 = ' ne sera plus proposé. Temps observé effacé.';
// Texte du message : un nom pour un programme, un compte au-delà. Il ne change pas pendant que le message sort.
export const TOAST_FN = `function toastOf(s){var n=${JSON.stringify(NAMES)}.filter(function(_,i){return s['r'+(i+1)]});return n.length>1?n.length+'\\u00a0programmes ne seront plus proposés. Temps observé effacé.':n[0]+${JSON.stringify(MSG1)}}`;
export const UNDO_FN = `function undoOf(s){return (s.r1?1:0)+(s.r2?1:0)+(s.r3?1:0)>1?'Tout annuler':'Annuler'}`;
export const INITIAL = { r1: false, r2: false, r3: false, msg: NAMES[1] + MSG1, cover: true, on: true, slow: false, reduce: false, pulse: 0 };

export function demo(T) {
  const C = T.color, M = T.motion;
  const tx = (size, extra = {}) => ({ fontFamily: T.font.text, fontSize: T.type[size], lineHeight: 1.35, ...extra });
  const act = (name) => ({ onClick: `{{ ${name} }}`, 'data-act': name });
  const btn = (kind, content, name, aria) => {
    const base = { display: 'inline-flex', alignItems: 'center', justifyContent: 'center', gap: T.space[2], height: 32, boxSizing: 'border-box', padding: `0 ${T.space[3]}px`, borderRadius: T.radius.md, cursor: 'pointer', whiteSpace: 'nowrap', ...tx('small', { fontWeight: 500, lineHeight: 1 }) };
    const kinds = { secondary: { background: C.bgRaised, color: C.textPrimary, border: `1px solid ${C.borderStrong}` }, ghost: { background: 'transparent', color: C.textSecondary, border: `1px solid ${C.borderSubtle}` } };
    return h('button', { $: { type: 'button', ...(aria ? { 'aria-label': aria } : {}), ...act(name) }, ...base, ...kinds[kind] }, t(content));
  };
  const seg = (items, ariaLabel) => h('div', { $: { role: 'group', 'aria-label': ariaLabel }, display: 'inline-flex', padding: 2, gap: 2, background: C.bgRaised, border: `1px solid ${C.borderSubtle}`, borderRadius: T.radius.md },
    ...items.map(([cls, text, name]) => h('button', { $: { type: 'button', class: `seg ${cls}`, ...act(name) }, height: 26, padding: `0 ${T.space[3]}px`, border: 'none', borderRadius: T.radius.md - 2, cursor: 'pointer', ...tx('small', { fontWeight: 500, lineHeight: 1 }) }, t(text))));
  const card = (title, spec, reduced, ...body) => h('section', { display: 'flex', flexDirection: 'column', gap: T.space[4], padding: T.space[5], background: C.bgSurface, border: `1px solid ${C.borderSubtle}`, borderRadius: T.radius.lg, minWidth: 0, boxSizing: 'border-box' },
    col({ gap: T.space[1] },
      h('h2', { margin: 0, ...tx('lead', { fontWeight: 600, color: C.textPrimary }) }, t(title)),
      h('p', { margin: 0, ...tx('small', { color: C.textSecondary, lineHeight: 1.45 }) }, t(spec)),
      h('p', { margin: 0, ...tx('caption', { color: C.textTertiary, lineHeight: 1.45 }) }, t(`Mouvement réduit : ${reduced}`))),
    ...body);
  // Le séparateur appartient à la ligne mais pas au contenu : il reste net pendant que le contenu s'efface.
  const unknownRow = (i, min) => h('li', { $: { class: `row-x r${i}` } },
    h('div', { height: 73, boxSizing: 'border-box', borderTop: `1px solid ${C.borderSubtle}` },
      h('div', { $: { class: 'row-c' }, height: '100%', display: 'flex', alignItems: 'center', gap: T.space[4] },
        h('span', { $: { 'aria-hidden': 'true' }, display: 'flex', alignItems: 'center', justifyContent: 'center', width: 40, height: 40, borderRadius: T.radius.md, background: C.bgRaised, border: `1px solid ${C.borderSubtle}`, boxSizing: 'border-box', color: C.textSecondary, flex: 'none' }, icon('help', 18)),
        col({ flex: 1, minWidth: 0, gap: 2 },
          h('span', tx('lead', { fontWeight: 500, color: C.textPrimary, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }), t(NAMES[i - 1])),
          h('span', tx('small', { color: C.textSecondary }), t(`Temps observé : ${dur(min)}`))),
        btn('secondary', 'Ce n’est pas un jeu', `dismiss${i}`, `Ce n’est pas un jeu : ${NAMES[i - 1]}`))));
  const dotCard = card('5 · Point « En cours »', `Opacité 1 → 0,35 → 1 en ${M.pulse / 1000} s, trois fois, puis fixe. Seulement quand une session démarre alors que la fenêtre est visible.`, 'point fixe.',
    row({ gap: T.space[4], justifyContent: 'space-between' },
      row({ gap: T.space[3], minWidth: 0 },
        h('span', { $: { class: 'dot', 'aria-hidden': 'true' }, display: 'block', width: 8, height: 8, borderRadius: '50%', background: C.accent, flex: 'none' }),
        h('span', tx('small', { fontWeight: 600, color: C.accentText, whiteSpace: 'nowrap' }), t('En cours')),
        h('span', tx('lead', { fontWeight: 600 }), t('Astérie')),
        h('span', { display: 'flex' }, D(T, 84, T.type.lead, { weight: 500 }))),
      btn('ghost', 'Rejouer', 'replayDot', 'Rejouer la pulsation du point')));

  return h('div', { $: { class: '{{cls}}' }, minHeight: '100vh', boxSizing: 'border-box', background: C.bgApp, color: C.textPrimary, fontFamily: T.font.text, padding: T.space[8] },
    col({ gap: T.space[6], maxWidth: 1200, margin: '0 auto' },
      h('div', { display: 'flex', flexWrap: 'wrap', alignItems: 'flex-end', justifyContent: 'space-between', gap: `${T.space[4]}px ${T.space[6]}px` },
        col({ gap: T.space[1], flex: '1 1 380px', minWidth: 0 },
          h('h1', { margin: 0, ...tx('title', { fontWeight: 600, lineHeight: 1.2 }) }, t('Les animations retenues, à essayer')),
          h('p', { margin: 0, maxWidth: 560, ...tx('body', { color: C.textSecondary, lineHeight: 1.5 }) }, t('Tout le reste de l’app s’affiche d’un coup. Le ralenti ×4 sert à juger le ressenti : une animation juste reste agréable quand on la ralentit.'))),
        row({ gap: T.space[3], flexWrap: 'wrap' },
          seg([['seg-real', 'Vitesse réelle', 'real'], ['seg-slow', 'Ralenti ×4', 'slow']], 'Vitesse'),
          seg([['seg-full', 'Mouvement normal', 'full'], ['seg-less', 'Mouvement réduit', 'less']], 'Réduction du mouvement'))),
      h('div', { display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: T.space[5], alignItems: 'start' },
        col({ gap: T.space[5], minWidth: 0 },
        card('1 et 2 · Ligne retirée, message d’annulation',
          `Le contenu de la ligne s’efface en ${M.fast} ms pendant que sa place se referme en ${M.base} ms : on voit quelle ligne part, et la suivante ne saute pas sous le curseur. Le message, ancré en bas de la fenêtre, entre en ${M.base} ms avec 8 px de montée et sort en ${M.fast} ms. Les trois lignes se retirent : le texte du message est remplacé sur place, et « Annuler » les fait toutes revenir. Pendant un repli, les autres lignes ignorent les clics : la suivante arrive sous le curseur. Cette démonstration, en CSS, raccourcit les retours quand on annule en route ; dans l’app, la règle de la planche Mouvement fait foi.`,
          'la ligne disparaît d’un coup, le message garde son fondu sans monter.',
          // Hauteur réservée : la carte ne rétrécit pas, le message reste à sa place comme en bas de la fenêtre.
          h('div', { position: 'relative', minHeight: 217 },
            h('p', { $: { class: 'empty' }, position: 'absolute', top: T.space[3], left: 0, right: 0, margin: 0, ...tx('body', { color: C.textSecondary, lineHeight: 1.5 }) }, t('Aucun programme non reconnu pour l’instant.')),
            h('ul', { position: 'relative', listStyle: 'none', margin: 0, padding: 0, borderBottom: `1px solid ${C.borderSubtle}` }, unknownRow(1, 200), unknownRow(2, 95), unknownRow(3, 61))),
          h('div', { position: 'relative', minHeight: 48, display: 'flex', justifyContent: 'center', alignItems: 'center' },
            h('span', { $: { class: 'hint', 'aria-hidden': 'true' }, ...tx('caption', { color: C.textTertiary }) }, t('Le message d’annulation apparaît ici.')),
            h('div', { $: { class: 'toast', role: 'status' }, position: 'absolute', left: 0, bottom: 0, maxWidth: '100%', boxSizing: 'border-box', display: 'inline-flex', alignItems: 'center', gap: T.space[4], padding: `${T.space[2]}px ${T.space[2]}px ${T.space[2]}px ${T.space[4]}px`, background: C.bgRaised, border: `1px solid ${C.borderStrong}`, borderRadius: T.radius.md, boxShadow: `0 8px 24px ${T.mode === 'dark' ? 'rgba(0,0,0,0.45)' : 'rgba(16,19,22,0.14)'}` },
              h('span', { $: { class: 'toast-text' }, ...tx('small', { color: C.textPrimary }) }, '{{ toastText }}'),
              h('button', { $: { type: 'button', ...act('undo') }, display: 'inline-flex', alignItems: 'center', justifyContent: 'center', height: 32, boxSizing: 'border-box', padding: `0 ${T.space[3]}px`, borderRadius: T.radius.md, cursor: 'pointer', whiteSpace: 'nowrap', flex: 'none', background: C.bgRaised, color: C.textPrimary, border: `1px solid ${C.borderStrong}`, ...tx('small', { fontWeight: 500, lineHeight: 1 }) }, h('span', { $: { class: 'undo-text' } }, '{{ undoLabel }}'))))),
          dotCard),
        col({ gap: T.space[5], minWidth: 0 },
          card('3 · Jaquette téléchargée', `L’image arrive en fondu de ${M.base} ms par-dessus les initiales, une seule fois par jaquette. Une image déjà en cache s’affiche d’un coup.`, 'le fondu reste, rien ne se déplace.',
            row({ gap: T.space[4], justifyContent: 'space-between' },
              row({ gap: T.space[4], minWidth: 0 },
                h('span', { position: 'relative', display: 'flex', flex: 'none' }, monogram(T, 'Orbite basse', 40), h('span', { $: { class: 'cover-new' }, position: 'absolute', inset: 0, display: 'flex' }, cover('orbite', 40, T.radius.cover, C.borderSubtle))),
                col({ gap: 2, minWidth: 0 }, h('span', tx('lead', { fontWeight: 500 }), t('Orbite basse')), h('span', { display: 'flex' }, D(T, 110, T.type.small)))),
              btn('ghost', 'Rejouer', 'replayCover', 'Rejouer l’arrivée de la jaquette'))),
          card('4 · Bascule des réglages', `La pastille glisse en ${M.fast} ms sur une courbe douce ; les couleurs changent d’un coup. Un clic pendant le trajet repart de la position courante.`, 'changement instantané.',
            row({ gap: T.space[4], justifyContent: 'space-between' },
              h('span', tx('body', { fontWeight: 500 }), t('Accès à Internet')),
              h('button', { $: { type: 'button', class: 'tg', role: 'switch', 'aria-checked': '{{ onStr }}', 'aria-label': 'Accès à Internet', ...act('toggle') }, position: 'relative', width: 40, height: 24, borderRadius: T.radius.full, borderWidth: 1, borderStyle: 'solid', cursor: 'pointer', padding: 0, flex: 'none', boxSizing: 'border-box' },
                h('span', { $: { class: 'tg-knob' }, position: 'absolute', top: 3, left: 3, width: 16, height: 16, borderRadius: '50%' }))))))));
}

// Script de l'aperçu local : mêmes états, délégation de clics. ?state=removed,cover&at=0.5 fige les transitions à 50 %.
export const previewScript = `
${CLS_FN}
${TOAST_FN}
${UNDO_FN}
var s=${JSON.stringify(INITIAL)},root=document.querySelector('.m');
var still=true;
function paint(){root.className=clsOf(s)+(still?' no-anim':'');var tg=root.querySelector('.tg');if(tg)tg.setAttribute('aria-checked',String(s.on));root.querySelector('.toast-text').textContent=s.msg;if(s.r1||s.r2||s.r3)root.querySelector('.undo-text').textContent=undoOf(s)}
function dismiss(i){s['r'+i]=true;s.msg=toastOf(s)}
var lock=0;function span(){return 200*(s.slow?4:1)}
function click(i){return function(){var n=Date.now();if(n<lock)return;lock=n+span();dismiss(i)}}
var acts={dismiss1:click(1),dismiss2:click(2),dismiss3:click(3),undo:function(){lock=Date.now()+span();s.r1=s.r2=s.r3=false},toggle:function(){s.on=!s.on},real:function(){s.slow=false},slow:function(){s.slow=true},full:function(){s.reduce=false},less:function(){s.reduce=true},
replayCover:function(){s.cover=false;paint();setTimeout(function(){s.cover=true;paint()},60)},replayDot:function(){s.pulse++}};
document.addEventListener('click',function(e){var b=e.target.closest('[data-act]');if(!b)return;acts[b.getAttribute('data-act')]();paint()});
function flush(){document.querySelectorAll('.m *').forEach(function(e){var c=getComputedStyle(e);c.opacity;c.transform;c.height});return root.offsetWidth}
// L'état de départ se pose sans animation : rien ne joue au chargement, et une capture part toujours d'un état au repos.
paint();
// Capture d'images clés : ?pre=… pose un état sans animation, ?state=… déclenche, ?at=0.5&span=200 fige à 100 ms.
function apply(k){if(k==='removed')dismiss(2);else if(/^d[123]$/.test(k))dismiss(+k.charAt(1));else if(k==='all'){dismiss(1);dismiss(2);dismiss(3)}else if(k==='off')s.on=false;else if(k==='on')s.on=true;else if(k==='nocover')s.cover=false;else if(k==='undo')acts.undo();else if(k==='pulse')s.pulse++;else s[k]=true}
// Rectangles des cartes, pour que film.sh recadre sans coordonnées en dur.
document.documentElement.setAttribute('data-cards',Array.prototype.map.call(document.querySelectorAll('section'),function(c){var b=c.getBoundingClientRect();return [b.left,b.top,b.width,b.height].map(Math.round).join(',')}).join(';'));
var q=new URLSearchParams(location.search);
if(q.get('pre')){q.get('pre').split(',').forEach(apply);paint()}
flush();still=false;paint();flush();
if(q.get('state')){
q.get('state').split(',').forEach(apply);paint();
var at=parseFloat(q.get('at')||'1'),span=parseFloat(q.get('span')||'200');
flush();
document.getAnimations().forEach(function(a){a.pause();a.currentTime=Math.min(at*span,a.effect.getComputedTiming().endTime)});
// Trace vérifiable : position de la pastille au moment figé.
document.documentElement.setAttribute('data-anim',document.getAnimations().map(function(a){return a.effect.target.className+'@'+a.currentTime}).join(' ')+' knob='+getComputedStyle(root.querySelector('.tg-knob')).transform)}
`;

// Logique de l'artboard (classe DCLogic) : mêmes états.
export const dcLogic = `
${CLS_FN}
${TOAST_FN}
${UNDO_FN}
var lock = 0;
class Component extends DCLogic {
state = ${JSON.stringify(INITIAL)};
renderVals() {
var self = this, s = this.state;
function span() { return 200 * (self.state.slow ? 4 : 1); }
function dismiss(i) { return function () { var now = Date.now(); if (now < lock) return; lock = now + span(); var n = Object.assign({}, self.state); n['r' + i] = true; n.msg = toastOf(n); n.undo = undoOf(n); self.setState(n); }; }
return {
cls: clsOf(s), onStr: String(s.on), toastText: s.msg, undoLabel: s.undo || 'Annuler',
dismiss1: dismiss(1), dismiss2: dismiss(2), dismiss3: dismiss(3),
undo: function () { lock = Date.now() + span(); self.setState({ r1: false, r2: false, r3: false }); },
toggle: function () { self.setState({ on: !self.state.on }); },
real: function () { self.setState({ slow: false }); },
slow: function () { self.setState({ slow: true }); },
full: function () { self.setState({ reduce: false }); },
less: function () { self.setState({ reduce: true }); },
replayCover: function () { self.setState({ cover: false }); setTimeout(function () { self.setState({ cover: true }); }, 60); },
replayDot: function () { self.setState({ pulse: self.state.pulse + 1 }); }
};
}
}
`;
