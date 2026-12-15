// Pire cas réaliste. Chaque valeur existe quelque part chez un vrai joueur :
// titres à rallonge, nom d'une lettre, titre qui finit par des chiffres, écriture non latine,
// jeu sans jaquette nommé d'après son exécutable, compteurs à quatre ou cinq chiffres, journée marathon.
import * as demo from './data-demo.mjs';

// 230 jeux de remplissage, chacun avec son nom (aucun doublon dans la liste).
const fillerIds = ['asterie', 'rouille', 'orbite', 'phare', 'potager', 'citron', 'glace', 'corvale'];
const NA = ['Station', 'Vallée', 'Archipel', 'Forge', 'Citadelle', 'Lagune', 'Odyssée', 'Colonie', 'Caravane', 'Balise', 'Fabrique', 'Académie', 'Taverne', 'Brigade', 'Expédition', 'Légende'];
const NB2 = ['d’Orion', 'perdue', 'des Brumes', 'de Minuit', 'écarlate', 'du Nord', 'engloutie', 'des Sables', 'd’Ivoire', 'fantôme', 'de Verre', 'des Cendres', 'boréale', 'd’Automne', 'sans retour'];
const fillers = Object.fromEntries(Array.from({ length: 230 }, (_, i) => [`f${i}`, { ...demo.games[fillerIds[i % 8]], name: `${NA[i % 16]} ${NB2[Math.floor(i / 16)]}` }]));

export const games = {
  ...demo.games,
  ...fillers,
  alderia: { name: 'Chroniques d’Aldéria : L’Héritage des Sept Couronnes – Édition définitive', c1: '#5B2333', c2: '#E8B04A', shape: 'beam', ink: '#FBF1E6', tint: '#E8B04A' },
  colonie: { name: 'Colonie 2207', c1: '#22404A', c2: '#9FD9C9', shape: 'arc', ink: '#EEF8F5', tint: '#9FD9C9' },
  n: { name: 'N', c1: '#111111', c2: '#F2F2F2', shape: 'disc', ink: '#FFFFFF', tint: '#CCCCCC' },
  tsuki: { name: '月影のエコー', noCover: true, tint: '#A9B1B9' },
  hyper: { name: 'HYPERDRIVE: OVERCLOCKED™ 4', c1: '#3B0D6B', c2: '#32F5C8', shape: 'band', ink: '#F5EEFF', tint: '#32F5C8' },
  ue: { name: 'UE4-Win64-Shipping', noCover: true, tint: '#A9B1B9' },
  sept: { name: '7 jours à Corvale', c1: '#4A2A5E', c2: '#D98AA6', shape: 'disc', ink: '#F7F0FA', tint: '#C58ADF' },
  donau: { name: 'Donaudampfschifffahrtsgesellschaftskapitän-Simulator', c1: '#1E4D7A', c2: '#F0E4C2', shape: 'band', ink: '#F2F7FB', tint: '#7FB2E0' },
  bang: { name: '!', noCover: true, tint: '#A9B1B9' },
};

// Mercredi 30 septembre 2026, 21 h 36.
export const now = {
  dateLong: 'mercredi 30 septembre',
  playing: { game: 'alderia', sessionMin: 767, since: '08:49' }, // 12 h 47 d'affilée
  todayMin: 872, // 14 h 32
  todayGames: [
    { game: 'alderia', min: 767 }, { game: 'donau', min: 61 }, { game: 'colonie', min: 30 },
    { game: 'n', min: 9 }, { game: 'tsuki', min: 4 }, { game: 'ue', min: 1 },
  ],
  weekMin: 2449, // 40 h 49
  lastWeekMin: 1446, // lundi 21 au mercredi 23 septembre : 0 + 601 + 845
  weekDays: [
    { d: 'lun.', min: 965 }, { d: 'mar.', min: 612 }, { d: 'mer.', min: 872, today: true },
    { d: 'jeu.', min: null }, { d: 'ven.', min: null }, { d: 'sam.', min: null }, { d: 'dim.', min: null },
  ],
  weekByGame: [
    // Mercredi : neuf jeux le même jour, dont quatre de quelques minutes (segments de 3 px et morceau « autres jeux »).
    { game: 'alderia', min: 1904, days: [700, 420, 784] }, { game: 'donau', min: 301, days: [200, 101, 0] }, { game: 'colonie', min: 122, days: [40, 40, 42] },
    { game: 'hyper', min: 60, days: [20, 20, 20] }, { game: 'tsuki', min: 41, days: [5, 31, 5] }, { game: 'n', min: 15, days: [0, 0, 15] },
    { game: 'sept', min: 4, days: [0, 0, 4] }, { game: 'ue', min: 1, days: [0, 0, 1] }, { game: 'bang', min: 1, days: [0, 0, 1] },
  ],
  unknownCount: 14,
};

// 240 jeux, triés par temps de jeu : les premiers portent les cas limites, le reste fait la longueur de la liste.
const dayOf = (n) => (n === 1 ? '1er' : String(n));
export const library = [
  { game: 'alderia', min: 1200004, last: 'aujourd’hui', before: 4312 }, // 20 000 h 04
  { game: 'donau', min: 75005, last: 'aujourd’hui', before: 12 }, // 1 250 h 05
  { game: 'colonie', min: 5999, last: 'aujourd’hui' },
  { game: 'hyper', min: 600, last: '28 sept. 2025', before: 1 },
  { game: 'tsuki', min: 61, last: 'aujourd’hui' },
  { game: 'n', min: 60, last: '1er janv. 2025' },
  { game: 'sept', min: 1, last: '31 déc. 2024' },
  { game: 'ue', min: 1, last: 'aujourd’hui' },
  { game: 'bang', min: 0.4, last: 'lundi' }, // une session de moins d'une minute
  { game: 'potager', min: 0, last: null, before: 310 }, // importé, jamais relancé depuis
  ...Array.from({ length: 230 }, (_, i) => ({ game: `f${i}`, min: Math.max(2, 900 - i * 4), last: `${dayOf((i % 28) + 1)} août`, ...(i % 5 === 0 ? { before: 10 + i } : {}) })),
].sort((a, b) => b.min - a.min);

export const sheet = {
  game: 'alderia',
  totalMin: 1200004, openMin: 1380030, // 23 000 h 30 ouvert, sur les quelque 24 000 h écoulées depuis le 3 janvier 2024
   sessions: 12048, avgMin: 100, first: '3 janv. 2024', last: 'aujourd’hui',
  beforeH: 4312, source: 'Epic Games Store',
  weeks: [
    { w: '10 août', full: 'semaine du 10 août', min: 6030 }, { w: '17', full: 'semaine du 17 août', min: 1 }, { w: '24', full: 'semaine du 24 août', min: 0 }, { w: '31', full: 'semaine du 31 août', min: 2380 }, { w: '7 sept.', full: 'semaine du 7 septembre', min: 59 }, { w: '14', full: 'semaine du 14 septembre', min: 1990 }, { w: '21', full: 'semaine du 21 septembre', min: 610 }, { w: '28', full: 'semaine du 28 septembre', min: 1904, current: true },
  ],
  list: [
    { day: 'Aujourd’hui', spoken: 'd’aujourd’hui', from: '08:49', to: null, min: 767 },
    { day: 'Mar. 29 sept.', spoken: 'du mardi 29 septembre', from: '09:02', to: '18:40', min: 572 },
    { day: 'Lun. 28 sept.', spoken: 'du lundi 28 septembre', from: '13:05', to: '22:29', min: 564 },
    { day: 'Lun. 28 sept.', spoken: 'du lundi 28 septembre', from: '00:00', to: '00:01', min: 1 }, // 767 + 572 + 564 + 1 = 1 904, le total de la semaine
    { day: 'Sam. 26 sept.', spoken: 'du samedi 26 septembre', from: '23:40', to: '02:15', min: 155 }, // passe minuit
    { day: 'Sam. 26 sept.', spoken: 'du samedi 26 septembre', from: '21:30', to: '21:30', min: 0.4 }, // moins d'une minute
  ],
};

const days = [960, 872, 612, 0, 1, 4, 59, 60, 119, 120, 239, 240, 900, 0, 0, 480, 510, 333, 720, 15, 0, 601, 845, 960, 999, 156, 0, 965, 612, 872]; // le 26 : 155 min d'une session qui passe minuit, plus 1 min
export const month = {
  monthName: 'septembre',
  label: 'Septembre 2026', totalMin: days.reduce((a, b) => a + b, 0), prevLabel: 'août', prevMin: 6450, current: true, today: 30,
  days,
  firstWeekday: 1,
  selected: 30,
  selectedLabel: 'Mercredi 30 septembre',
  selectedSessions: [
    { game: 'tsuki', from: '00:05', to: '00:09', min: 4 },
    { game: 'ue', from: '00:10', to: '00:11', min: 1 },
    { game: 'n', from: '00:12', to: '00:21', min: 9 },
    { game: 'colonie', from: '00:30', to: '01:00', min: 30 },
    { game: 'donau', from: '07:40', to: '08:41', min: 61 },
    { game: 'alderia', from: '08:49', to: null, min: 767 },
  ],
};

export const weekView = {
  label: 'Semaine du 28 septembre', totalMin: 2449, prevMin: 1446, current: true,
  days: [
    { d: 'lun. 28', full: 'lundi 28 septembre', min: 965 }, { d: 'mar. 29', full: 'mardi 29 septembre', min: 612 }, { d: 'mer. 30', full: 'mercredi 30 septembre', min: 872, today: true, selected: true },
    { d: 'jeu. 1er', full: 'jeudi 1er octobre', min: null }, { d: 'ven. 2', full: 'vendredi 2 octobre', min: null }, { d: 'sam. 3', full: 'samedi 3 octobre', min: null }, { d: 'dim. 4', full: 'dimanche 4 octobre', min: null },
  ],
  selectedLabel: 'Mercredi 30 septembre',
  selectedSessions: month.selectedSessions,
};

const yearMonths = [36010, 28800, 0, 1, 59, 43200, 44640, 6450, month.totalMin, null, null, null];
export const yearView = {
  label: '2026', totalMin: yearMonths.reduce((a, b) => a + (b || 0), 0), prevLabel: '2025', prevMin: 388001, current: true,
  months: demo.months12(yearMonths, 8),
  note: null,
  byGame: [['alderia', 0], ['donau', 9005], ['colonie', 5999], ['hyper', 600], ['tsuki', 61], ['n', 60], ['sept', 1], ['ue', 1], ['bang', 1]].map(([game, min]) => ({ game, min })),
};

// Le premier jeu porte le reste du total de l'année : la somme des neuf jeux égale le total affiché.
yearView.byGame[0].min = yearView.totalMin - yearView.byGame.slice(1).reduce((a, g) => a + g.min, 0);

export const unknown = [
  { exe: 'Chroniques-d-Alderia-L-Heritage-des-Sept-Couronnes-Win64-Shipping.exe', min: 5700, seen: 'vu 128 fois depuis le 3 janv. 2025' },
  { exe: 'javaw.exe', min: 12004, seen: 'vu 1 204 fois depuis le 28 sept. 2024' },
  { exe: 'x', min: 1, seen: 'vu 1 fois le 30 sept.' },
  { exe: 'a.out', min: 0.4, seen: 'vu 1 fois le 30 sept.' },
  { exe: 'Launcher.exe', min: 61, seen: 'vu 31 fois depuis le 1er sept.' },
  ...Array.from({ length: 9 }, (_, i) => ({ exe: `outil-${i + 1}.exe`, min: 20 + i * 7, seen: `vu ${i + 2} fois depuis le ${i + 2} août` })),
];

export const settingsData = { dismissedCount: 137 };
export const dismissed = [
  'Chroniques-d-Alderia-L-Heritage-des-Sept-Couronnes-Win64-Shipping-Debug.exe', 'y', 'obs64.exe', 'blender.exe',
  ...Array.from({ length: 133 }, (_, i) => `outil-${i + 10}.exe`),
];
