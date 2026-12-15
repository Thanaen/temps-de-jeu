// Tokens des trois directions. Les noms sont sémantiques et identiques d'une
// direction à l'autre : seules les valeurs changent.

const scale = {
  space: { 1: 4, 2: 8, 3: 12, 4: 16, 5: 20, 6: 24, 8: 32, 10: 40, 12: 48, 16: 64 },
  motion: {
    fast: 120, base: 200, pulse: 2000,
    easeOut: 'cubic-bezier(0.23, 1, 0.32, 1)', // quint : 1 - (1 - t)^5
    easeInOut: 'cubic-bezier(0.77, 0, 0.175, 1)', // quart
    easeOutSoft: 'cubic-bezier(0.215, 0.61, 0.355, 1)', // cubic : 1 - (1 - t)^3, pour ce qui dure 120 ms
    easeSine: 'cubic-bezier(0.37, 0, 0.63, 1)', // demi-période de cosinus, pour le point « En cours »
  },
};

// A. « Cadran » : l'instrument de mesure.
export const cadranDark = {
  id: 'cadran', mode: 'dark', name: 'Cadran', ...scale,
  font: { text: "'Instrument Sans', 'Segoe UI', system-ui, sans-serif", num: "'Azeret Mono', 'Cascadia Mono', ui-monospace, monospace" },
  fontsHref: 'https://fonts.googleapis.com/css2?family=Azeret+Mono:wght@400;500&family=Instrument+Sans:wght@400;500;600;700&display=swap',
  color: {
    bgApp: '#0D0F11', bgSurface: '#14171A', bgRaised: '#1B1F23', bgHover: '#20252A',
    borderSubtle: '#23282E', borderStrong: '#39414A',
    textPrimary: '#F3F5F6', textSecondary: '#A9B1B9', textTertiary: '#868F99',
    accent: '#FF7A1A', accentHover: '#FF8F3D', accentText: '#FF8A33', onAccent: '#140A02',
    dataBar: '#66717D', dataBarMuted: '#3A424A', dataTrack: '#23282E',
    heat: ['#0D0F11', '#333B43', '#4F5A65', '#7B8793', '#B4BDC6'],
    danger: '#FF7B6E', focusRing: '#F3F5F6',
    // Ombre de ce qui flotte (infobulle, message d'annulation), en #RRGGBBAA.
    shadow: '#00000073',
    // Voile sous la fenêtre de confirmation : le reste de l'app, sans flou.
    veil: '#00000099',
  },
  radius: { sm: 2, md: 6, lg: 10, cover: 4, full: 999 },
  type: { hero: 88, display: 40, h1: 24, title: 20, lead: 16, body: 14, small: 13, caption: 12 },
  weight: { regular: 400, medium: 500, semibold: 600 },
};

export const cadranLight = {
  ...cadranDark, mode: 'light',
  color: {
    bgApp: '#F5F6F7', bgSurface: '#FFFFFF', bgRaised: '#FFFFFF', bgHover: '#ECEEF0',
    borderSubtle: '#E1E4E8', borderStrong: '#C3C9D0',
    textPrimary: '#101316', textSecondary: '#4A535D', textTertiary: '#626B75',
    accent: '#C74A07', accentHover: '#B04105', accentText: '#B4430A', onAccent: '#FFFFFF',
    dataBar: '#7F8892', dataBarMuted: '#C3C9D0', dataTrack: '#E1E4E8',
    heat: ['#F5F6F7', '#C9CFD6', '#A3ACB6', '#76818D', '#48525D'],
    danger: '#C6281C', focusRing: '#101316',
    shadow: '#10131624',
    veil: '#10131666',
  },
};

// B. « Relevé » : l'éditorial clair.
export const releve = {
  id: 'releve', mode: 'light', name: 'Relevé', ...scale,
  font: { text: "'Inter', 'Segoe UI', system-ui, sans-serif", display: "'Bricolage Grotesque', 'Inter', system-ui, sans-serif" },
  fontsHref: 'https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:opsz,wght@12..96,500;12..96,700&family=Inter:wght@400;500;600;700&display=swap',
  color: {
    bgApp: '#FAFAF8', bgSurface: '#FFFFFF', bgRaised: '#FFFFFF', bgHover: '#F0F0EC',
    borderSubtle: '#E4E4DE', borderStrong: '#14161C',
    textPrimary: '#14161C', textSecondary: '#4C505B', textTertiary: '#666A75',
    accent: '#2440E6', accentText: '#2440E6', onAccent: '#FFFFFF', accentSubtle: '#E6EAFD',
    dataBar: '#8B8E98', dataBarMuted: '#C9CAC4', dataTrack: '#ECECE7',
  },
  radius: { sm: 2, md: 4, lg: 6, cover: 2, full: 999 },
  type: { hero: 60, display: 22, title: 16, body: 15, small: 13, caption: 12 },
};

// C. « Jaquette » : la couleur vient des jeux.
export const jaquette = {
  id: 'jaquette', mode: 'dark', name: 'Jaquette', ...scale,
  font: { text: "'Manrope', 'Segoe UI', system-ui, sans-serif" },
  fontsHref: 'https://fonts.googleapis.com/css2?family=Manrope:wght@400;500;600;700;800&display=swap',
  color: {
    bgApp: '#121114', bgSurface: '#1B1A1F', bgRaised: '#24232A', bgHover: '#2B2A32',
    borderSubtle: '#2B2A32', borderStrong: '#45434F',
    textPrimary: '#F6F5F8', textSecondary: '#B4B1BD', textTertiary: '#9794A1',
    // L'accent est dérivé de la jaquette du jeu mis en avant (ici Astérie).
    accent: '#2FB8AE', accentText: '#4FD1C7', onAccent: '#06201E', accentSubtle: '#12302E',
    dataBar: '#75728A', dataBarMuted: '#34323C', dataTrack: '#24232A',
  },
  radius: { sm: 6, md: 10, lg: 16, cover: 8, full: 999 },
  type: { hero: 64, display: 32, title: 18, body: 14, small: 13, caption: 12 },
};
