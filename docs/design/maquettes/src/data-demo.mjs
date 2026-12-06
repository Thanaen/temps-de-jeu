// Jeu de données fictif, cohérent d'un écran à l'autre.
// Nous sommes le samedi 5 décembre 2026, 21 h 36. Les jeux sont inventés.

export const games = {
  asterie: { name: 'Astérie', c1: '#0E6B66', c2: '#F2A65A', shape: 'disc', ink: '#F4FBFA', tint: '#2FB8AE' },
  rouille: { name: 'Rouille & Braise', c1: '#8C2F17', c2: '#1E1512', shape: 'band', ink: '#FBEFE9', tint: '#E0653A' },
  orbite: { name: 'Orbite basse', c1: '#1C2B6E', c2: '#E8C547', shape: 'arc', ink: '#EEF1FB', tint: '#6C86F0' },
  phare: { name: 'Le Dernier Phare', c1: '#3A4552', c2: '#F3E9B5', shape: 'beam', ink: '#F2F4F6', tint: '#D9CF8F' },
  potager: { name: 'Petit Potager', c1: '#3F7A34', c2: '#F1E6C8', shape: 'disc', ink: '#F4FAF1', tint: '#7CC56B' },
  citron: { name: 'Kart Citron', c1: '#D9A90F', c2: '#2B2410', shape: 'band', ink: '#1F1A08', tint: '#E6C13A' },
  lumen: { name: 'Prototype Lumen', noCover: true, tint: '#A9B1B9' },
  glace: { name: 'Sous la glace', c1: '#5E8FB0', c2: '#E9F3F8', shape: 'arc', ink: '#F3F8FB', tint: '#8EC1E3' },
  corvale: { name: 'Minuit à Corvale', c1: '#4A2A5E', c2: '#D98AA6', shape: 'beam', ink: '#F7F0FA', tint: '#C58ADF' },
};

export const now = {
  dateLong: 'samedi 5 décembre',
  playing: { game: 'asterie', sessionMin: 84, since: '20:12' },
  todayMin: 125, // Astérie 84 + Orbite basse 41
  todayGames: [
    { game: 'asterie', min: 84 },
    { game: 'orbite', min: 41 },
  ],
  weekMin: 700, // 11 h 40
  lastWeekMin: 555, // 9 h 15
  // lun → dim ; null = jour à venir
  weekDays: [
    { d: 'lun.', min: 90 },
    { d: 'mar.', min: 0 },
    { d: 'mer.', min: 130 },
    { d: 'jeu.', min: 75 },
    { d: 'ven.', min: 280 },
    { d: 'sam.', min: 125, today: true },
    { d: 'dim.', min: null },
  ],
  // Répartition par jeu et par jour (pour les barres empilées), en minutes.
  weekByGame: [
    { game: 'asterie', min: 310, days: [60, 0, 0, 0, 166, 84, 0] },
    { game: 'rouille', min: 215, days: [30, 0, 130, 0, 55, 0, 0] },
    { game: 'orbite', min: 110, days: [0, 0, 0, 10, 59, 41, 0] },
    { game: 'phare', min: 65, days: [0, 0, 0, 65, 0, 0, 0] },
  ],
  unknownCount: 2,
};

// Bibliothèque : temps actif total mesuré par l'app (min), temps avant suivi (h, importé).
export const library = [
  { game: 'asterie', min: 2535, last: 'aujourd’hui', before: 118 },
  { game: 'rouille', min: 1640, last: 'hier', before: 64 },
  { game: 'orbite', min: 1105, last: 'aujourd’hui' },
  { game: 'phare', min: 545, last: 'jeudi' },
  { game: 'potager', min: 420, last: '22 nov.', before: 210 },
  { game: 'citron', min: 219, last: '15 nov.' },
  { game: 'glace', min: 215, last: '8 nov.' },
  { game: 'corvale', min: 95, last: '24 oct.' },
  { game: 'lumen', min: 45, last: '3 nov.' },
];

export const sheet = {
  game: 'asterie',
  totalMin: 2535, openMin: 2822, sessions: 31, avgMin: 82, first: '12 oct. 2026', last: 'aujourd’hui',
  beforeH: 118, source: 'Steam',
  weeks: [
    { w: '12 oct.', full: 'semaine du 12 octobre', min: 325 }, { w: '19', full: 'semaine du 19 octobre', min: 440 }, { w: '26', full: 'semaine du 26 octobre', min: 510 }, { w: '2 nov.', full: 'semaine du 2 novembre', min: 150 }, { w: '9', full: 'semaine du 9 novembre', min: 0 }, { w: '16', full: 'semaine du 16 novembre', min: 420 }, { w: '23', full: 'semaine du 23 novembre', min: 380 }, { w: '30', full: 'semaine du 30 novembre', min: 310, current: true },
  ],
  list: [
    { day: 'Aujourd’hui', spoken: 'd’aujourd’hui', from: '20:12', to: null, min: 84 },
    { day: 'Ven. 4 déc.', spoken: 'du vendredi 4 décembre', from: '20:40', to: '23:41', min: 166 },
    { day: 'Lun. 30 nov.', spoken: 'du lundi 30 novembre', from: '21:10', to: '22:14', min: 60 },
    { day: 'Dim. 29 nov.', spoken: 'du dimanche 29 novembre', from: '14:02', to: '17:20', min: 185 },
    { day: 'Sam. 28 nov.', spoken: 'du samedi 28 novembre', from: '21:30', to: '23:02', min: 88 },
  ],
};

// Novembre 2026 : le 1er est un dimanche.
export const month = {
  monthName: 'novembre',
  label: 'Novembre 2026', totalMin: 2917, prevLabel: 'octobre', prevMin: 3292, current: false, today: null,
  days: [185, 0, 60, 0, 95, 240, 220, 150, 0, 0, 45, 0, 200, 172, 120, 0, 75, 0, 0, 180, 255, 90, 0, 95, 0, 58, 210, 192, 185, 90],
  firstWeekday: 6, // 0 = lundi
  selected: 28,
  selectedLabel: 'Samedi 28 novembre',
  selectedSessions: [
    { game: 'rouille', from: '14:10', to: '16:02', min: 104 },
    { game: 'asterie', from: '21:30', to: '23:02', min: 88 },
  ],
};

export const unknown = [
  { exe: 'TerraNova.x86_64', min: 200, seen: 'vu 4 fois depuis le 28 nov.' },
  { exe: 'blender.exe', min: 95, seen: 'vu 2 fois depuis le 1er déc.' },
];

export const settingsData = { dismissedCount: 3 };

// Semaine en cours (lundi 30 novembre → dimanche 6 décembre), vendredi choisi.
export const weekView = {
  label: 'Semaine du 30 novembre', totalMin: 700, prevMin: 555, current: true,
  days: [
    { d: 'lun. 30', full: 'lundi 30 novembre', min: 90 }, { d: 'mar. 1er', full: 'mardi 1er décembre', min: 0 }, { d: 'mer. 2', full: 'mercredi 2 décembre', min: 130 },
    { d: 'jeu. 3', full: 'jeudi 3 décembre', min: 75 }, { d: 'ven. 4', full: 'vendredi 4 décembre', min: 280, selected: true }, { d: 'sam. 5', full: 'samedi 5 décembre', min: 125, today: true }, { d: 'dim. 6', full: 'dimanche 6 décembre', min: null },
  ],
  selectedLabel: 'Vendredi 4 décembre',
  selectedSessions: [
    { game: 'orbite', from: '18:05', to: '19:04', min: 59 },
    { game: 'rouille', from: '19:30', to: '20:25', min: 55 },
    { game: 'asterie', from: '20:40', to: '23:41', min: 166 },
  ],
};

// Année en cours. Le suivi a commencé le 12 octobre : les mois d'avant n'ont pas de mesure.
// Douze colonnes étroites : l'initiale du mois sous la barre, le nom complet dans l'infobulle et le texte lu.
const M12 = [['J', 'janvier'], ['F', 'février'], ['M', 'mars'], ['A', 'avril'], ['M', 'mai'], ['J', 'juin'], ['J', 'juillet'], ['A', 'août'], ['S', 'septembre'], ['O', 'octobre'], ['N', 'novembre'], ['D', 'décembre']];
export const months12 = (values, currentIndex) => M12.map(([d, full], i) => ({ d, full, min: values[i], ...(i === currentIndex ? { current: true } : {}) }));
export const yearView = {
  label: '2026', totalMin: 6819, prevLabel: '2025', prevMin: null, current: true, first: true,
  months: months12([null, null, null, null, null, null, null, null, null, 3292, 2917, 610], 11),
  note: 'Le suivi a commencé le 12 octobre 2026.',
  byGame: library.map(({ game, min }) => ({ game, min })),
};

export const dismissed = ['obs64.exe', 'Godot_v4.3-stable_win64.exe', 'RenderDoc.exe'];
