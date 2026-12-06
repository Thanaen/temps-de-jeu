// Premier lancement : rien du tout.
import * as lundi from './data-lundi.mjs';
export const games = lundi.games;
export const now = { ...lundi.now };
export const library = [];
export const sheet = lundi.sheet;
export const month = { ...lundi.month, first: true };
export const unknown = [];
export const settingsData = { dismissedCount: 0 };
export const weekView = { ...lundi.weekView, first: true };
export const yearView = { ...lundi.yearView, totalMin: 0, prevMin: null, first: true, note: 'Le suivi a commencé le 1er février 2027.', months: lundi.yearView.months.map((m) => ({ ...m, min: m.current ? 0 : null })), byGame: [] };
export const dismissed = [];
