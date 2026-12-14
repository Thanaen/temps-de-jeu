//! Les écrans de premier niveau.

use tdj_core::model::GameId;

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

/// L'écran montré : un onglet, l'écran des programmes non reconnus, atteint
/// par un lien et non par un onglet (il appartient à l'onglet Jeux, alors
/// actif, où son lien de retour ramène), celui des programmes écartés, de
/// même sous Réglages, ou la fiche d'un jeu, sous l'onglet d'où elle a été
/// ouverte : il reste actif et le lien de retour y ramène.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Tab(Tab),
    Unrecognized,
    Dismissed,
    Game(GameId, Tab),
}

impl Screen {
    /// L'onglet marqué actif dans la barre.
    pub fn tab(self) -> Tab {
        match self {
            Screen::Tab(tab) => tab,
            Screen::Unrecognized => Tab::Games,
            Screen::Dismissed => Tab::Settings,
            Screen::Game(_, from) => from,
        }
    }
}
