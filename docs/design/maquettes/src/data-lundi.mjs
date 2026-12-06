// Lundi matin : une bibliothèque bien remplie, mais rien de joué cette semaine ni ce mois-ci,
// aucun jeu en cours, plus aucun programme en attente. Tout le monde voit cet état chaque semaine.
import * as demo from './data-demo.mjs';
export const games = demo.games;
export const now = {
  ...demo.now, dateLong: 'lundi 1er février', playing: null,
  todayMin: 0, todayGames: [], weekMin: 0, lastWeekMin: 0,
  weekDays: [{ d: 'lun.', min: 0, today: true }, ...['mar.', 'mer.', 'jeu.', 'ven.', 'sam.', 'dim.'].map((d) => ({ d, min: null }))],
  weekByGame: [], unknownCount: 0,
};
// Lundi 1er février 2027 : aucune « dernière session » ne peut dire « aujourd’hui » ou « hier ».
// Totaux au 5 décembre + fin décembre + janvier 2027 (seuls trois jeux ont été lancés en 2027 : voir yearView).
export const library = [
  { game: 'asterie', min: 4310, last: 'samedi', before: 118 }, // 2 535 + 455 + 1 320
  { game: 'rouille', min: 2635, last: 'vendredi', before: 64 }, // 1 640 + 290 + 705
  { game: 'orbite', min: 1670, last: '24 janv.' }, // 1 105 + 180 + 385
  { game: 'phare', min: 665, last: '19 déc. 2026' },
  { game: 'citron', min: 219, last: '15 nov. 2026' },
  { game: 'glace', min: 215, last: '8 nov. 2026' },
  { game: 'corvale', min: 95, last: '24 oct. 2026' },
  { game: 'lumen', min: 45, last: '3 nov. 2026' },
  { game: 'potager', min: 0, last: null, before: 210 }, // importé, jamais relancé depuis
];
export const sheet = { ...demo.sheet, game: 'potager', totalMin: 0, openMin: 0, sessions: 0, avgMin: 0, first: null, last: null, beforeH: 210, source: 'Steam', weeks: demo.sheet.weeks.map((w) => ({ ...w, min: 0 })), list: [] };
export const month = { monthName: 'février', label: 'Février 2027', totalMin: 0, prevLabel: 'janvier', prevMin: 0, current: true, today: 1, // « à ce stade » : le 1er janvier, 0 min aussi
  days: [0, ...Array(27).fill(null)], firstWeekday: 0, selected: 1, selectedLabel: 'Lundi 1er février', selectedSessions: [] };
export const unknown = [];
export const settingsData = { dismissedCount: 0 };
export const weekView = { label: 'Semaine du 1er février', totalMin: 0, prevMin: 0, current: true,
  days: [['lun. 1er', 'lundi 1er février'], ['mar. 2', 'mardi 2 février'], ['mer. 3', 'mercredi 3 février'], ['jeu. 4', 'jeudi 4 février'], ['ven. 5', 'vendredi 5 février'], ['sam. 6', 'samedi 6 février'], ['dim. 7', 'dimanche 7 février']].map(([d, full], i) => ({ d, full, min: i ? null : 0, ...(i ? {} : { today: true, selected: true }) })),
  selectedLabel: 'Lundi 1er février', selectedSessions: [] };
export const yearView = { label: '2027', totalMin: 2410, prevLabel: '2026', prevMin: null, current: true,
  months: demo.months12([2410, 0, null, null, null, null, null, null, null, null, null, null], 1), note: null,
  byGame: [{ game: 'asterie', min: 1320 }, { game: 'rouille', min: 705 }, { game: 'orbite', min: 385 }] };
export const dismissed = [];
