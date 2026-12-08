//! Les écrans de premier niveau.

use crate::i18n::Text;

/// Trois onglets, plus les Réglages qui ont leur icône.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    History,
    Games,
    Settings,
}

impl Tab {
    /// Dans l'ordre de la barre d'onglets.
    pub const NAV: [Tab; 3] = [Tab::Home, Tab::History, Tab::Games];
    pub const ALL: [Tab; 4] = [Tab::Home, Tab::History, Tab::Games, Tab::Settings];

    /// Le nom de l'écran, aussi son libellé dans la barre.
    pub fn msg(self) -> Text {
        match self {
            Tab::Home => Text::TabHome,
            Tab::History => Text::TabHistory,
            Tab::Games => Text::TabGames,
            Tab::Settings => Text::TabSettings,
        }
    }

    /// Rang dans [`Tab::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }
}

/// L'écran montré : un onglet, ou l'écran des programmes non reconnus, atteint
/// par un lien et non par un onglet (aucun onglet n'est alors actif).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Tab(Tab),
    Unrecognized,
}
