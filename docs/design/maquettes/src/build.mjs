import fs from 'node:fs';
import path from 'node:path';
import { previewPage, dcPage, contrast } from './lib.mjs';
import * as themes from './themes.mjs';
import { homeB, homeC } from './directions.mjs';
import * as A from './cadran.mjs';
import { now, dataset } from './data.mjs';
import * as MD from './motion-demo.mjs';
let ds = {};
try { ds = await import('./ds.mjs'); } catch (e) { if (e.code !== 'ERR_MODULE_NOT_FOUND') throw e; }

const OUT = path.resolve(import.meta.dirname, '../out');
const D = themes.cadranDark, L = themes.cadranLight;
const anim = fs.existsSync(path.resolve(import.meta.dirname, 'motion.css')) ? fs.readFileSync(path.resolve(import.meta.dirname, 'motion.css'), 'utf8') : '';

// Hauteurs mesurées dans Chrome par measure.mjs (contenu réel de chaque planche à sa largeur). Absentes au premier passage.
const HS = fs.existsSync(`${OUT}/heights.json`) ? JSON.parse(fs.readFileSync(`${OUT}/heights.json`, 'utf8')) : {};
// Jeux de données autres que la démo : aperçus seulement, aux trois largeurs réelles, puis on s'arrête.
if (dataset !== 'demo') {
  const dir = `${OUT}/variants/${dataset}`;
  fs.mkdirSync(dir, { recursive: true });
  const screens = { Accueil: () => A.home(D), 'Accueil-4': () => A.home(D, { top: 4 }), 'Accueil-deplie': () => A.home(D, { expanded: true }), 'Accueil-clair': () => A.home(L), 'Fiche-jeu': () => A.gameSheet(D), Historique: () => A.history(D), 'Historique-semaine': () => A.historyWeek(D), 'Historique-annee': () => A.historyYear(D), Jeux: () => A.gamesList(D), 'Jeux-extrait': () => A.gamesList(D, { limit: 12 }), 'Non-reconnus': () => A.unknownScreen(D), 'Programmes-ecartes': () => A.dismissedScreen(D), Reglages: () => A.settings(D), 'Zone-notification': () => A.tray(D) };
  for (const [name, make] of Object.entries(screens)) {
    const T = name.endsWith('clair') ? L : D;
    let body;
    try { body = make(); } catch (e) { console.log(`PLANTE ${dataset}/${name} : ${e.message}`); continue; }
    fs.writeFileSync(`${dir}/${name}.html`, previewPage({ title: `${name} (${dataset})`, body, bg: T.color.bgApp, fontCss: '../../../fonts/all.css', extraCss: anim }));
    const hh = 760;
    fs.writeFileSync(`${dir}/${name}.dc.html`, dcPage({ title: `${name} (${dataset})`, body, bg: T.color.bgApp, fontsHref: T.fontsHref, w: 1120, h: hh, extraCss: anim }));
  }
  console.log(`${dataset} : ${Object.keys(screens).length} écrans dans ${dir}`);
  process.exit(0);
}

// kind: 'page' = écran fluide (expand fill) ; 'fixed' = planche de taille fixe.
export const boards = [
  { file: 'Main', title: 'A · Cadran : accueil', T: D, body: A.home(D), w: 1120, h: 720, row: 0 },
  { file: 'B-Releve-Accueil', title: 'B · Relevé : accueil', T: themes.releve, body: homeB(themes.releve), w: 1120, h: 720, row: 0 },
  { file: 'C-Jaquette-Accueil', title: 'C · Jaquette : accueil', T: themes.jaquette, body: homeC(themes.jaquette), w: 1120, h: 720, row: 0 },
  { file: 'A-Accueil-clair', title: 'Accueil, thème clair', T: L, body: A.home(L), w: 1120, h: 720, row: 1 },
  { file: 'A-Accueil-vide', title: 'Accueil, premier lancement', T: D, body: A.home(D, { playing: null, empty: true }), w: 1120, h: 720, row: 1 },
  { file: 'A-Accueil-etroit', title: 'Accueil, fenêtre minimale 820 × 660', T: D, body: A.home(D, { top: 4 }), w: 820, h: 660, row: 1, strict: true },
  { file: 'A-Zone-notification', title: 'Zone de notification', T: D, body: A.tray(D), w: 360, h: 300, row: 1, kind: 'fixed' },
  { file: 'A-Accueil-attente', title: 'Premier lancement, un programme non reconnu attend', T: D, body: A.home(D, { playing: null, empty: true, waiting: 1 }), w: 1120, h: 720, row: 1 },
  { file: 'A-Fiche-jeu', title: 'Fiche d’un jeu', T: D, body: A.gameSheet(D), w: 1120, h: 760, row: 2 },
  { file: 'A-Historique', title: 'Historique', T: D, body: A.history(D), w: 1120, h: 760, row: 2 },
  { file: 'A-Jeux', title: 'Jeux', T: D, body: A.gamesList(D), w: 1120, h: 840, row: 2 },
  { file: 'A-Historique-semaine', title: 'Historique, par semaine', T: D, body: A.historyWeek(D), w: 1120, h: 760, row: 2 },
  { file: 'A-Historique-annee', title: 'Historique, par année', T: D, body: A.historyYear(D), w: 1120, h: 760, row: 2 },
  { file: 'A-Jeux-recherche', title: 'Jeux, recherche en cours', T: D, body: A.gamesList(D, { query: 'or', focus: true }), w: 1120, h: 520, row: 2 },
  { file: 'A-Jeux-recherche-vide', title: 'Jeux, recherche sans résultat (820 px)', T: D, body: A.gamesList(D, { query: 'donjon', focus: true }), w: 820, h: 520, row: 2 },
  { file: 'A-Non-reconnus', title: 'Programmes non reconnus', T: D, body: A.unknownScreen(D), w: 1120, h: 520, row: 3 },
  { file: 'A-Reglages', title: 'Réglages', T: D, body: A.settings(D), w: 1120, h: 894, row: 3 },
  { file: 'A-Non-reconnus-message', title: 'Après « Ce n’est pas un jeu » : message d’annulation', T: D, body: A.unknownScreen(D, { message: 'blender.exe ne sera plus proposé. Temps observé effacé.', without: 'blender.exe' }), w: 1120, h: 520, row: 3 },
  { file: 'A-Programmes-ecartes', title: 'Programmes écartés', T: D, body: A.dismissedScreen(D), w: 1120, h: 520, row: 3 },
  { file: 'A-Programmes-ecartes-message', title: 'Après « Proposer de nouveau » : message sans bouton', T: D, body: A.dismissedScreen(D, { message: 'obs64.exe sera de nouveau proposé à son prochain lancement.', without: 'obs64.exe' }), w: 1120, h: 520, row: 3 },
  { file: 'A-Historique-clair', title: 'Historique, thème clair', T: L, body: A.history(L), w: 1120, h: 760, row: 3 },
  { file: 'A-Fiche-jeu-clair', title: 'Fiche d’un jeu, thème clair', T: L, body: A.gameSheet(L), w: 1120, h: 760, row: 3 },
  { file: 'A-Jeux-etroit', title: 'Jeux, largeur minimale de 820 px', T: D, body: A.gamesList(D), w: 820, h: 660, row: 3 },
  { file: 'A-Reglages-effacer', title: 'Effacer toutes les données : confirmation (thème clair)', T: L, body: A.withDialog(L, A.settings(L, { idle: true }), A.eraseAllDialog(L)), w: 1120, h: 918, row: 3 },
  { file: 'A-Reglages-efface', title: 'Après « Tout effacer » : message sans bouton (thème clair)', T: L, body: A.settings(L, { erased: true }), w: 1120, h: 940, row: 3 },
  { file: 'A-Reglages-non-enregistre', title: 'Réglages, changement non enregistré : message sans bouton', T: D, body: A.settings(D, { message: 'L’accès à Internet est resté actif\u00a0: le changement n’a pas pu être enregistré.' }), w: 1120, h: 940, row: 3 },
  { file: 'A-Reglages-export', title: 'Réglages, export CSV réussi : message sans bouton', T: D, body: A.settings(D, { message: 'Historique exporté dans Documents\u00a0: 2\u00a0fichiers CSV.' }), w: 1120, h: 940, row: 3 },
  { file: 'A-Reglages-demarrage', title: 'Réglages, lancement au démarrage coupé depuis le système (thème clair)', T: L, body: A.settings(L, { autostartOff: true, idle: true }), w: 1120, h: 918, row: 3 },
  ...(ds.boards ? ds.boards(themes) : []),
  { file: 'A-Mouvement-demo', title: 'Animations à essayer (vitesse réelle ou ralenti ×4)', T: D, body: MD.demo(D), w: MD.W, h: MD.H, row: 5, css: MD.motionCss(D), logic: MD.dcLogic, script: MD.previewScript },
  // Écrans rendus avec les jeux de données extrêmes (générés avant, par TDJ_DATA=… node build.mjs).
  ...[['worst', 'Accueil', 'E-Pire-Accueil', 'Pire cas : accueil'], ['worst', 'Accueil-deplie', 'E-Pire-Accueil-deplie', 'Pire cas : accueil, liste dépliée'], ['worst', 'Fiche-jeu', 'E-Pire-Fiche-jeu', 'Pire cas : fiche d’un jeu'], ['worst', 'Jeux-extrait', 'E-Pire-Jeux', 'Pire cas : 240 jeux (début de la liste)'], ['worst', 'Non-reconnus', 'E-Pire-Non-reconnus', 'Pire cas : 14 programmes'], ['worst', 'Historique', 'E-Pire-Historique', 'Pire cas : un mois de marathons'],
    ['lundi', 'Accueil', 'E-Lundi-Accueil', 'Lundi matin : rien joué cette semaine'], ['lundi', 'Fiche-jeu', 'E-Lundi-Fiche-jeu', 'Jeu importé, jamais relancé'], ['vide', 'Jeux', 'E-Vide-Jeux', 'Aucun jeu']]
    .filter(([d, n]) => fs.existsSync(`${OUT}/variants/${d}/${n}.dc.html`))
    .map(([d, n, file, title]) => ({ file, title, T: D, w: 1120, h: 520, row: 5, from: `${OUT}/variants/${d}/${n}` })),
];
// Une planche fixe prend la hauteur de son contenu ; un écran ne descend jamais sous sa hauteur déclarée.
for (const b of boards) {
  const m = HS[b.file];
  if (!m) continue;
  if (b.strict && m > b.h) console.log(`DEBORDE ${b.file} : contenu ${m} px pour ${b.h} px`);
  b.h = b.kind === 'fixed' ? m : Math.max(b.h, m);
}

fs.mkdirSync(`${OUT}/preview`, { recursive: true });
fs.mkdirSync(`${OUT}/project`, { recursive: true });
for (const b of boards) {
  const bg = b.bg || b.T.color.bgApp;
  if (b.from) { // copie d'un écran déjà rendu avec un autre jeu de données
    fs.writeFileSync(`${OUT}/preview/${b.file}.html`, fs.readFileSync(`${b.from}.html`, 'utf8').replace('../../../fonts/all.css', '../../fonts/all.css'));
    fs.writeFileSync(`${OUT}/project/${b.file}.dc.html`, fs.readFileSync(`${b.from}.dc.html`, 'utf8').replace(/<title>[^<]*<\/title>/, `<title>${b.title}</title>`).replace(/"height":\d+/, `"height":${b.h}`));
    continue;
  }
  const css = anim + (b.css || '');
  // Dans l'aperçu local, les trous {{…}} de l'artboard sont remplacés et les gestionnaires retirés.
  const prevBody = b.logic ? b.body.replace(/ onClick="\{\{[^}]*\}\}"/g, '').replace('{{cls}}', 'm').replace('{{ onStr }}', 'true').replace('{{ toastText }}', '').replace('{{ undoLabel }}', 'Annuler') : b.body;
  fs.writeFileSync(`${OUT}/preview/${b.file}.html`, previewPage({ title: b.title, body: prevBody, bg, fontCss: '../../fonts/all.css', extraCss: css, script: b.script }));
  fs.writeFileSync(`${OUT}/project/${b.file}.dc.html`, dcPage({ title: b.title, body: b.body, bg, fontsHref: b.T.fontsHref, w: b.w, h: b.h, extraCss: css, logic: b.logic }));
}

// Index du canvas : rangées avec un titre au-dessus de chacune.
const rowTitles = ['Trois directions pour l’accueil', 'A · Cadran : l’accueil dans tous ses états', 'A · Cadran : les autres écrans', 'A · Cadran : corrections, réglages, thème clair et fenêtre étroite', 'Design system Cadran', 'Cadran à l’épreuve : animations à essayer et données extrêmes'];
const idx = { v: 3, createdOnFiles: { v: 1, at: new Date().toISOString().replace(/\.\d+Z$/, 'Z') }, title: 'Temps de Jeu : directions artistiques et design system', launch: { view: 'canvas' }, pages: [], boards: {}, order: [], notes: {}, designSystems: [] };
let y = 0;
const rows = [...new Set(boards.map((b) => b.row))].sort((a, b) => a - b);
for (const r of rows) {
  let x = 0, maxH = 0;
  const inRow = boards.filter((b) => b.row === r);
  for (const b of inRow) {
    const key = `${b.file}.dc.html`;
    idx.boards[key] = { x, y, w: b.w, h: b.h, title: b.title, ...(b.kind === 'fixed' ? {} : { expand: 'fill', is_interactive: true }) };
    idx.order.push(key);
    x += b.w + 80; maxH = Math.max(maxH, b.h);
  }
  idx.notes[`titre-${r}`] = { x: 0, y: y - 260, text: rowTitles[r] || '', kind: 'title1', maxW: x - 80 };
  y += maxH + 420;
}
fs.writeFileSync(`${OUT}/project/canvas.json`, JSON.stringify(idx, null, 1));
fs.writeFileSync(`${OUT}/boards.json`, JSON.stringify(boards.map(({ file, title, w, h }) => ({ file, title, w, h })), null, 1));

// Contrôle des contrastes (WCAG AA) : texte 4,5:1, éléments graphiques 3:1.
let bad = 0;
const check = (name, fg, bg, min) => { const r = contrast(fg, bg); if (r < min) { bad++; console.log(`CONTRASTE ${name} = ${r.toFixed(2)} (< ${min})`); } };
for (const T of Object.values(themes)) {
  const C = T.color, n = `${T.name}/${T.mode}`;
  for (const fg of ['textPrimary', 'textSecondary', 'textTertiary', 'accentText']) for (const bg of ['bgApp', 'bgSurface', 'bgRaised', 'bgHover']) check(`${n} ${fg} sur ${bg}`, C[fg], C[bg], 4.5);
  check(`${n} onAccent sur accent`, C.onAccent, C.accent, 4.5);
  for (const bg of ['bgApp', 'bgSurface']) { check(`${n} dataBar sur ${bg}`, C.dataBar, C[bg], 3); check(`${n} accent sur ${bg}`, C.accent, C[bg], 3); }
  if (C.danger) check(`${n} danger sur bgApp`, C.danger, C.bgApp, 4.5);
  if (C.focusRing) check(`${n} focusRing sur bgApp`, C.focusRing, C.bgApp, 3);
}
console.log(`${boards.length} artboards, ${bad} défauts de contraste`);
