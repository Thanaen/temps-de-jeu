// Frontière des données : TDJ_DATA choisit le jeu de données (demo, worst, one, lundi, vide).
// Les écrans ne lisent que ce module ; aucun balisage n'est retouché pour produire un cas limite.
export const dataset = process.env.TDJ_DATA || 'demo';
const src = await import(`./data-${dataset}.mjs`);
export const { games, now, library, sheet, month, unknown, settingsData, weekView, yearView, dismissed } = src;
