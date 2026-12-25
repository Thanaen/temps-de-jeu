//! Ce qui flotte au-dessus de la fiche ([`Floating`]) : le menu Corriger de
//! l'en-tête, la liste de « Séparer… », « Fusionner avec… », le menu d'une
//! session, ou le champ qui renomme le jeu. Un seul à la fois ; à la
//! fermeture, le focus revient au bouton qui l'avait ouvert.

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, IntoElement,
    ParentElement as _, Styled as _, Window, div,
};
use tdj_core::model::SessionId;
use tdj_store::{GameSession, LibraryOrder};

use super::GameSheet;
use super::correct::GameErasure;
use super::merge::{MergeEvent, MergePicker};
use super::rename::Rename;
use crate::button::{Look, icon_button};
use crate::data::Database;
use crate::i18n::{I18n, Template, Text};
use crate::icon::Icon;
use crate::menu::{Entry, Item, menu, under_button};
use crate::theme::{Colors, size};

/// Jusqu'à trois jeux absorbés, une entrée « Séparer <jeu> » chacun ; au
/// delà, une seule entrée « Séparer… » ouvre leur liste.
const MENU_SPLIT_INLINE: usize = 3;

/// Ce qui flotte au-dessus de la fiche.
pub(super) enum Floating {
    None,
    Menu(Popup),
    /// Le nom devenu champ.
    Rename(Rename),
}

impl Floating {
    pub(super) fn popup(&self) -> Option<&Popup> {
        match self {
            Floating::Menu(popup) => Some(popup),
            Floating::None | Floating::Rename(_) => None,
        }
    }

    pub(super) fn rename(&self) -> Option<&Rename> {
        match self {
            Floating::Rename(rename) => Some(rename),
            Floating::None | Floating::Menu(_) => None,
        }
    }
}

/// Un menu ouvert.
pub(super) enum Popup {
    /// Le menu Corriger du jeu. `others` : un autre jeu existe, avec qui
    /// fusionner.
    Game { others: bool },
    /// La liste de « Séparer… », plus de trois jeux absorbés.
    Split,
    /// « Fusionner avec… ».
    Merge(Entity<MergePicker>),
    /// Le menu d'une session.
    Session(SessionId),
}

/// Le bouton sous lequel un menu s'ouvre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuAnchor {
    /// Le « … » de l'en-tête.
    Header,
    /// Le « … » d'une session.
    Session(SessionId),
}

impl Popup {
    pub(super) fn anchor(&self) -> MenuAnchor {
        match self {
            Popup::Session(id) => MenuAnchor::Session(*id),
            Popup::Game { .. } | Popup::Split | Popup::Merge(_) => MenuAnchor::Header,
        }
    }
}

impl GameSheet {
    /// Le « … » de l'en-tête : ouvre le menu Corriger, ou le ferme.
    pub(super) fn toggle_game_menu(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        if self.floating.popup().is_some() {
            self.close_popup(window, cx);
            return;
        }
        if self.pending.leaving || self.detail().is_none() {
            return;
        }
        let Some(game) = self.game else {
            return;
        };
        // Fusionner avec soi-même serait refusé : l'entrée attend un autre
        // jeu.
        let others = cx
            .global::<Database>()
            .read(|store| store.has_other_game(game))
            .unwrap_or(false);
        self.floating = Floating::Menu(Popup::Game { others });
        self.menu_focus.open(&self.more_focus, window, cx);
        cx.notify();
    }

    /// Le « … » d'une session : ouvre son menu, ou le ferme.
    pub(super) fn toggle_session_menu(
        &mut self,
        session: SessionId,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        if self.floating.popup().is_some() {
            self.close_popup(window, cx);
            return;
        }
        let Some(trigger) = self.sessions.buttons(session).cloned() else {
            return;
        };
        self.floating = Floating::Menu(Popup::Session(session));
        self.menu_focus.open(&trigger, window, cx);
        cx.notify();
    }

    /// « Séparer… » : la liste des jeux absorbés, dans le même menu.
    fn open_split_list(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        self.floating = Floating::Menu(Popup::Split);
        self.menu_focus.focus_first(window, cx);
        cx.notify();
    }

    /// « Fusionner avec… » : les autres jeux, dans l'ordre de l'écran Jeux
    /// par défaut, du plus joué au moins joué.
    pub(super) fn open_merge(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        let (Some(game), Some(source)) = (self.game, self.shown_name()) else {
            return;
        };
        let Some(mut games) = cx.global::<Database>().read(|store| store.library()) else {
            return;
        };
        LibraryOrder::Time.sort(&mut games);
        games.retain(|g| g.id != game);
        let picker = cx.new(|cx| MergePicker::new(source, games, window, cx));
        cx.subscribe_in(&picker, window, |sheet, _, event, window, cx| match event {
            MergeEvent::Chosen(target) => sheet.merge_into(target.clone(), window, cx),
            MergeEvent::Dismissed => sheet.close_popup(window, cx),
        })
        .detach();
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        self.floating = Floating::Menu(Popup::Merge(picker));
        cx.notify();
    }

    /// Ferme le menu ; le focus revient au bouton qui l'avait ouvert.
    pub(super) fn close_popup(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        if self.floating.popup().is_none() {
            return;
        }
        self.floating = Floating::None;
        let trigger = self.menu_focus.trigger().unwrap_or(&self.more_focus);
        window.focus(trigger, cx);
        cx.notify();
    }

    /// Le menu se ferme si ce qu'il visait est parti : la session supprimée
    /// ou repliée, le dernier jeu absorbé séparé.
    pub(super) fn close_gone_popup(&mut self) {
        let gone = match self.floating.popup() {
            Some(Popup::Session(id)) => self.sessions.listing(*id) != Some(true),
            Some(Popup::Split) => self.detail().is_none_or(|d| d.absorbed.is_empty()),
            _ => false,
        };
        if gone {
            self.floating = Floating::None;
        }
    }

    /// Le focus revient au « … » de l'en-tête s'il n'est plus nulle part :
    /// sur une entrée d'un menu fermé, ou sur le bouton d'un message parti.
    pub(super) fn refocus_if_lost(&self, window: &mut Window, cx: &mut App) {
        let lost = match window.focused(cx) {
            None => true,
            Some(focus) => self.menu_focus.holds(&focus) || self.on_gone_message(&focus, cx),
        };
        if lost && self.game.is_some() {
            window.focus(&self.more_focus, cx);
        }
    }

    /// Le menu ouvert, et le bouton sous lequel il se pose.
    pub(super) fn popup_element(
        &mut self,
        colors: &Colors,
        cx: &mut Context<GameSheet>,
    ) -> Option<(MenuAnchor, AnyElement)> {
        let detail = self.detail()?.clone();
        // Le nom envoyé tant que l'agent n'a pas répondu, comme l'en-tête.
        let name = self.shown_name()?;
        let popup = self.floating.popup()?;
        let anchor = popup.anchor();
        let i18n = cx.global::<I18n>();
        let (entries, label) = match popup {
            Popup::Merge(picker) => {
                // Le titre suit le nom lu, comme l'en-tête.
                let picker = picker.clone();
                picker.update(cx, |picker, _| picker.set_source(name));
                return Some((anchor, picker.into_any_element()));
            }
            Popup::Game { others } => {
                let mut entries = vec![Entry::Item(Item::new(
                    "menu-rename",
                    Icon::Pencil,
                    i18n.text(Text::GameRename),
                    cx.listener(|sheet, _: &ClickEvent, window, cx| sheet.start_rename(window, cx)),
                ))];
                if *others {
                    entries.push(Entry::Item(Item::new(
                        "menu-merge",
                        Icon::Merge,
                        i18n.text(Text::GameMerge),
                        cx.listener(|sheet, _: &ClickEvent, window, cx| {
                            sheet.open_merge(window, cx)
                        }),
                    )));
                }
                if detail.absorbed.len() > MENU_SPLIT_INLINE {
                    entries.push(Entry::Item(Item::new(
                        "menu-split-many",
                        Icon::Split,
                        i18n.text(Text::GameSplitMany),
                        cx.listener(|sheet, _: &ClickEvent, window, cx| {
                            sheet.open_split_list(window, cx);
                        }),
                    )));
                } else {
                    for absorbed in &detail.absorbed {
                        let target = absorbed.clone();
                        entries.push(Entry::Item(
                            Item::new(
                                ("menu-split", absorbed.id.0 as u64),
                                Icon::Split,
                                i18n.template(Template::GameSplit {
                                    name: &absorbed.name,
                                }),
                                cx.listener(move |sheet, _: &ClickEvent, window, cx| {
                                    sheet.split(target.clone(), window, cx);
                                }),
                            )
                            .name(absorbed.name.clone()),
                        ));
                    }
                }
                if detail.has_programs {
                    entries.push(Entry::Item(
                        Item::new(
                            "menu-not-game",
                            Icon::Ban,
                            i18n.text(Text::ProgramNotGame),
                            cx.listener(|sheet, _: &ClickEvent, window, cx| {
                                sheet.erase_game(GameErasure::NotGame, window, cx);
                            }),
                        )
                        .tip(i18n.text(Text::GameNotGameTip)),
                    ));
                }
                entries.push(Entry::Separator);
                entries.push(Entry::Item(
                    Item::new(
                        "menu-delete",
                        Icon::Trash,
                        i18n.text(Text::GameDelete),
                        cx.listener(|sheet, _: &ClickEvent, window, cx| {
                            sheet.erase_game(GameErasure::Delete, window, cx);
                        }),
                    )
                    .danger()
                    .tip(i18n.text(Text::GameDeleteTip)),
                ));
                let label = i18n.template(Template::GameCorrectAria { name: &name });
                (entries, label)
            }
            Popup::Split => {
                let title = i18n.template(Template::GameSplitTitle { name: &name });
                let mut entries = vec![Entry::Title(title.clone())];
                for absorbed in &detail.absorbed {
                    let target = absorbed.clone();
                    entries.push(Entry::Item(Item::new(
                        ("menu-split", absorbed.id.0 as u64),
                        Icon::Split,
                        absorbed.name.clone(),
                        cx.listener(move |sheet, _: &ClickEvent, window, cx| {
                            sheet.split(target.clone(), window, cx);
                        }),
                    )));
                }
                (entries, title)
            }
            Popup::Session(session) => {
                let session = *session;
                let entries = vec![Entry::Item(
                    Item::new(
                        "menu-delete-session",
                        Icon::Trash,
                        i18n.text(Text::SessionDelete),
                        cx.listener(move |sheet, _: &ClickEvent, window, cx| {
                            sheet.delete_session(session, window, cx);
                        }),
                    )
                    .danger(),
                )];
                (entries, i18n.text(Text::SessionActions))
            }
        };
        let sheet = cx.entity().downgrade();
        let close = move |window: &mut Window, cx: &mut App| {
            let _ = sheet.update(cx, |sheet, cx| sheet.close_popup(window, cx));
        };
        let element = menu(
            "game-menu",
            label,
            entries,
            &mut self.menu_focus,
            colors,
            close,
            cx,
        );
        Some((anchor, element.into_any_element()))
    }

    /// Le « … » d'une session close, et son menu s'il est ouvert ; une
    /// session ouverte n'en a pas (contracts/ipc.md) : sa place reste vide.
    pub(super) fn session_more(
        &self,
        session: &GameSession,
        aria: &str,
        menu: Option<AnyElement>,
        colors: &Colors,
        cx: &Context<GameSheet>,
    ) -> Option<impl IntoElement + use<>> {
        let focus = self.sessions.buttons(session.id)?;
        let i18n = cx.global::<I18n>();
        let id = session.id;
        let open = menu.is_some();
        let button = icon_button(
            ("game-session-more", id.0 as u64),
            Look::Ghost,
            Icon::More,
            i18n.text(Text::SessionActions),
            focus,
        )
        .aria(i18n.template(Template::SessionActionsAria { session: aria }))
        .open(open)
        .on_click(cx.listener(move |sheet, event: &ClickEvent, window, cx| {
            if event.click_count() == 1 {
                sheet.toggle_session_menu(id, window, cx);
            }
        }))
        .element(colors);
        Some(
            div()
                .relative()
                .child(button)
                .children(menu.map(|menu| under_button(size::CONTROL_HEIGHT, menu))),
        )
    }

    /// Le focus resté sur une entrée d'un menu fermé, ou sur le bouton d'un
    /// message parti sans annulation à attendre, revient au « … » de
    /// l'en-tête, plutôt que sur un élément qui n'est plus dessiné. Le
    /// bouton d'un message encore affiché, de la fiche ou d'un autre écran,
    /// garde le focus.
    pub(super) fn prepare_focus(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        if self.game.is_none() {
            return;
        }
        let Some(focused) = window.focused(cx) else {
            return;
        };
        let menu_gone = self.floating.popup().is_none() && self.menu_focus.holds(&focused);
        if menu_gone || self.on_gone_message(&focused, cx) {
            window.focus(&self.more_focus, cx);
        }
    }

    /// `focus` est sur le bouton d'un message parti, sans annulation à
    /// attendre.
    pub(super) fn on_gone_message(&self, focus: &FocusHandle, cx: &App) -> bool {
        let button_shown = self
            .message
            .upgrade()
            .is_some_and(|message| message.read(cx).shows_button());
        !self.undoing && !button_shown && *focus == self.message_button
    }
}
