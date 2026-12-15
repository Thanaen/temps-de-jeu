// Tout à exactement 1 : un jeu, une session, un programme, une minute.
import * as demo from './data-demo.mjs';
export const games = demo.games;
export const now = {
  ...demo.now,
  playing: { game: 'orbite', sessionMin: 1, since: '21:35' },
  todayMin: 1, todayGames: [{ game: 'orbite', min: 1 }],
  weekMin: 1, lastWeekMin: null,
  // Le suivi a commencé aujourd'hui : rien n'est écrit pour les jours d'avant.
  weekDays: [{ d: 'lun.', min: null }, { d: 'mar.', min: null }, { d: 'mer.', min: null }, { d: 'jeu.', min: null }, { d: 'ven.', min: null }, { d: 'sam.', min: 1, today: true }, { d: 'dim.', min: null }],
  weekByGame: [{ game: 'orbite', min: 1, days: [0, 0, 0, 0, 0, 1, 0] }],
  unknownCount: 1,
};
export const library = [{ game: 'orbite', min: 1, last: 'aujourd’hui', before: 1 }];
export const sheet = { game: 'orbite', totalMin: 1, openMin: 1, sessions: 1, avgMin: 1, first: '5 déc. 2026', last: 'aujourd’hui', beforeH: 1, source: 'Steam',
  weeks: [{ w: '30 nov.', full: 'semaine du 30 novembre', min: 1, current: true }],
  list: [{ day: 'Aujourd’hui', spoken: 'd’aujourd’hui', from: '21:35', to: null, min: 1 }] };
export const month = { monthName: 'décembre', label: 'Décembre 2026', totalMin: 1, prevLabel: 'novembre', prevMin: null, current: true, first: true, today: 5,
  days: [null, null, null, null, 1, ...Array(26).fill(null)], firstWeekday: 1, selected: 5, selectedLabel: 'Samedi 5 décembre',
  selectedSessions: [{ game: 'orbite', from: '21:35', to: null, min: 1 }] };
export const unknown = [{ exe: 'blender.exe', min: 1, seen: 'vu 1 fois le 5 déc.' }];
export const settingsData = { dismissedCount: 1 };
export const weekView = { label: 'Semaine du 30 novembre', totalMin: 1, prevMin: null, current: true, first: true,
  days: demo.weekView.days.map((d) => ({ ...d, selected: !!d.today, min: d.today ? 1 : null })),
  selectedLabel: 'Samedi 5 décembre', selectedSessions: month.selectedSessions };
export const yearView = { label: '2026', totalMin: 1, prevLabel: '2025', prevMin: null, current: true, first: true,
  months: demo.months12([null, null, null, null, null, null, null, null, null, null, null, 1], 11), note: 'Le suivi a commencé le 5 décembre 2026.', byGame: [{ game: 'orbite', min: 1 }] };
export const dismissed = ['obs64.exe'];
