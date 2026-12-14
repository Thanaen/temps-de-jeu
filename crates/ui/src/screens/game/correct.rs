//! Le menu Corriger de la fiche (T067, FR-022, FR-023, FR-025, FR-026 ;
//! design-system.md, « Corriger en un geste », « Défaire une fusion ») :
//! ce qui est ouvert, les commandes envoyées à l'agent et ce que la fiche
//! en dit.
//!
//! Chaque correction passe par l'agent ([`Commands`]) et la fiche relit la
//! base à sa réponse : c'est la base qui dit ce qui a eu lieu, pour le jeu
//! que visait la demande, même si une autre fiche est ouverte entre-temps
//! ([`Verdict`]). Une demande refusée ou sans réponse le dit dans un
//! message, jamais en silence ([`Teller`]). Les suppressions, « Ce n'est
//! pas un jeu », les fusions et les séparations se défont : leur message
//! propose « Annuler », ou « Tout annuler » quand plusieurs sont dans le
//! délai, et ce que la fiche a d'autre à dire attend qu'il s'en aille.

use std::mem::discriminant;
use std::time::Duration;

use gpui::{App, Context, Window};
use tdj_core::model::{GameId, SessionId};
use tdj_core::protocol::{NotGameTarget, Outcome, UiMessage, Undo};
use tdj_core::undo::UNDO_DELAY;
use tdj_store::{AbsorbedGame, GameDetail, LibraryGame, LibraryOrder};

use super::GameSheet;
use super::merge::Merge;
use crate::clock::Clock;
use crate::commands::Commands;
use crate::data::Database;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::message::{MessageEvent, Notice, Subject, UndoScope};
use crate::name::message_cut;
use crate::screens::teller;
use crate::tab::Screen;

#[cfg(test)]
mod tests;

/// Ce qui flotte au-dessus de la fiche.
pub(super) enum Popup {
    /// Le menu Corriger du jeu. `others` : un autre jeu existe, avec qui
    /// fusionner.
    Game { others: bool },
    /// La liste de « Séparer… », plus de trois jeux absorbés.
    Split,
    /// « Fusionner avec… ».
    Merge(Merge),
    /// Le menu d'une session.
    Session(SessionId),
}

/// Un jeu tel que les messages le nomment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Named {
    pub(super) id: GameId,
    pub(super) name: String,
}

impl From<AbsorbedGame> for Named {
    fn from(game: AbsorbedGame) -> Named {
        Named {
            id: game.id,
            name: game.name,
        }
    }
}

/// Une action que l'agent sait défaire : ce qu'elle a changé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    SessionDeleted {
        id: SessionId,
        /// Le jeu de la fiche d'où elle a été supprimée.
        game: GameId,
    },
    GameDeleted {
        game: Named,
        /// Il tournait : sa session en cours repart de zéro.
        playing: bool,
    },
    /// « Ce n'est pas un jeu ».
    NotGame(Named),
    /// `source` a rejoint `target`.
    Merged { source: Named, target: Named },
    /// `game` est séparé de `target`, qui l'avait absorbé.
    Split { game: Named, target: Named },
}

impl Change {
    /// La base le montre de nouveau comme avant : l'annulation a abouti.
    /// `None` : base illisible.
    fn is_back(&self, cx: &App) -> Option<bool> {
        let detail = |id: GameId| cx.global::<Database>().read(|store| store.game_detail(id));
        match self {
            Change::SessionDeleted { id, game } => {
                detail(*game).map(|d| d.is_some_and(|d| d.sessions.iter().any(|s| s.id == *id)))
            }
            Change::GameDeleted { game, .. }
            | Change::NotGame(game)
            | Change::Merged { source: game, .. } => detail(game.id).map(|d| d.is_some()),
            Change::Split { game, target } => detail(target.id)
                .map(|d| d.is_some_and(|d| d.absorbed.iter().any(|a| a.id == game.id))),
        }
    }

    /// Ce que dit le message d'une seule action, avec ou sans bouton.
    fn done_text(&self, i18n: &I18n) -> String {
        let cut = |name: &str| message_cut(name);
        match self {
            Change::SessionDeleted { .. } => i18n.text(Text::SessionDeleted),
            Change::GameDeleted {
                game,
                playing: false,
            } => i18n.template(Template::GameDeleted {
                name: &cut(&game.name),
            }),
            Change::GameDeleted {
                game,
                playing: true,
            } => i18n.template(Template::GameDeletedPlaying {
                name: &cut(&game.name),
            }),
            Change::NotGame(game) => i18n.template(Template::GameDismissed {
                name: &cut(&game.name),
            }),
            Change::Merged { source, target } => i18n.template(Template::GameMerged {
                source: &cut(&source.name),
                target: &cut(&target.name),
            }),
            Change::Split { game, target } => i18n.template(Template::GameSplitDone {
                name: &cut(&game.name),
                target: &cut(&target.name),
            }),
        }
    }

    /// Ce que dit le message d'une action défaite à la demande, restée en
    /// place.
    fn not_undone_text(&self, i18n: &I18n) -> String {
        let cut = |name: &str| message_cut(name);
        match self {
            Change::SessionDeleted { .. } => i18n.text(Text::SessionStillDeleted),
            Change::GameDeleted { game, .. } => i18n.template(Template::GameStillDeleted {
                name: &cut(&game.name),
            }),
            Change::NotGame(game) => i18n.template(Template::GameStillDismissed {
                name: &cut(&game.name),
            }),
            Change::Merged { source, target } => i18n.template(Template::GameStillMerged {
                name: &cut(&source.name),
                target: &cut(&target.name),
            }),
            Change::Split { game, target } => i18n.template(Template::GameStillSplit {
                name: &cut(&game.name),
                target: &cut(&target.name),
            }),
        }
    }
}

/// Plusieurs actions de même sorte comptées, ou `mixed` pour un mélange.
fn counted(changes: &[&Change], mixed: Counted, kind: impl Fn(&Change) -> Counted) -> Counted {
    let first = changes[0];
    if changes
        .iter()
        .any(|change| discriminant(*change) != discriminant(first))
    {
        mixed
    } else {
        kind(first)
    }
}

/// Ce que dit le message de plusieurs actions du délai : un compte de leur
/// sorte, ou « 3 modifications effectuées. » pour un mélange.
fn offer_text(changes: &[&Change], i18n: &I18n) -> String {
    if let [one] = changes {
        return one.done_text(i18n);
    }
    // Un jeu qui tourne ne sera pas « de nouveau suivi s'il est relancé » :
    // sa session repart de zéro.
    let playing = changes
        .iter()
        .any(|change| matches!(change, Change::GameDeleted { playing: true, .. }));
    let message = counted(changes, Counted::ChangesDone, |change| match change {
        Change::SessionDeleted { .. } => Counted::SessionsDeleted,
        Change::GameDeleted { .. } if playing => Counted::GamesDeletedPlaying,
        Change::GameDeleted { .. } => Counted::GamesDeleted,
        Change::NotGame(_) => Counted::GamesDismissed,
        Change::Merged { .. } => Counted::GamesMerged,
        Change::Split { .. } => Counted::GamesSplit,
    });
    i18n.count(message, changes.len() as u64)
}

/// Comment l'agent défait une action : son jeton, ou la commande inverse
/// (une fusion se défait en séparant, une séparation en fusionnant).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reverse {
    Token(String),
    Split(GameId),
    Merge { source: GameId, target: GameId },
}

impl Reverse {
    fn message(&self) -> UiMessage {
        match self {
            Reverse::Token(token) => UiMessage::Undo {
                request_id: 1,
                undo_token: token.clone(),
            },
            Reverse::Split(game) => UiMessage::SplitGame {
                request_id: 1,
                game_id: *game,
            },
            Reverse::Merge { source, target } => UiMessage::MergeGames {
                request_id: 1,
                source_id: *source,
                target_id: *target,
            },
        }
    }
}

/// Une action que l'agent peut défaire jusqu'à `until`, en millisecondes
/// UTC.
struct Undoable {
    change: Change,
    reverse: Reverse,
    until: i64,
}

/// Le message qui propose de défaire, tant qu'il est affiché. `_expiry` le
/// refait sans le premier jeton échu, à son échéance.
pub(super) struct Offer {
    undoable: Vec<Undoable>,
    _expiry: gpui::Task<()>,
}

/// Un message sans bouton : ce qui a eu lieu, ou non.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Told {
    /// Fait, sans rien pour le défaire : la réponse s'est perdue en route.
    Done(Change),
    /// Une fusion qu'« Annuler » ne déferait pas exactement : le jeu
    /// absorbé en avait absorbé d'autres. « Séparer » la défait.
    MergedForGood {
        source: String,
        target: String,
    },
    RenameRefused(String),
    MergeRefused {
        source: String,
        target: String,
    },
    SplitRefused {
        name: String,
        target: String,
    },
    SessionDeleteRefused,
    DeleteRefused(String),
    DismissRefused(String),
    /// Défaites à la demande, elles sont restées en place.
    NotUndone(Vec<Change>),
}

impl teller::Told for Told {
    /// Rien ne retire un message de la fiche : il dit ce qui vient d'avoir
    /// lieu.
    type Key = ();

    fn still_true(&self, _: &dyn Fn(()) -> Option<bool>) -> Option<Told> {
        Some(self.clone())
    }

    fn failure(&self) -> bool {
        !matches!(self, Told::Done(_) | Told::MergedForGood { .. })
    }

    fn text(&self, i18n: &I18n) -> String {
        let cut = |name: &str| message_cut(name);
        match self {
            Told::Done(change) => change.done_text(i18n),
            Told::MergedForGood { source, target } => i18n.template(Template::GameMergedForGood {
                source: &cut(source),
                target: &cut(target),
            }),
            Told::RenameRefused(name) => {
                i18n.template(Template::GameRenameRefused { name: &cut(name) })
            }
            Told::MergeRefused { source, target } => i18n.template(Template::GameMergeRefused {
                source: &cut(source),
                target: &cut(target),
            }),
            Told::SplitRefused { name, target } => i18n.template(Template::GameSplitRefused {
                name: &cut(name),
                target: &cut(target),
            }),
            Told::SessionDeleteRefused => i18n.text(Text::SessionDeleteRefused),
            Told::DeleteRefused(name) => {
                i18n.template(Template::GameDeleteRefused { name: &cut(name) })
            }
            Told::DismissRefused(name) => {
                i18n.template(Template::GameDismissRefused { name: &cut(name) })
            }
            Told::NotUndone(changes) => match changes.as_slice() {
                [one] => one.not_undone_text(i18n),
                all => {
                    let all: Vec<&Change> = all.iter().collect();
                    let message = counted(&all, Counted::ChangesNotUndone, |change| match change {
                        Change::SessionDeleted { .. } => Counted::SessionsStillDeleted,
                        Change::GameDeleted { .. } => Counted::GamesStillDeleted,
                        Change::NotGame(_) => Counted::GamesStillDismissed,
                        Change::Merged { .. } => Counted::GamesStillMerged,
                        Change::Split { .. } => Counted::GamesStillSplit,
                    });
                    i18n.count(message, all.len() as u64)
                }
            },
        }
    }
}

/// Ce que la base dit d'un jeu, relue.
pub(super) enum Reread {
    Shown(Box<GameDetail>),
    Gone,
    /// Base absente ou illisible : rien à en conclure.
    Unreadable,
}

/// La fiche du jeu `id`, telle que la base la dit.
pub(super) fn read_game(id: GameId, cx: &App) -> Reread {
    match cx.global::<Database>().read(|store| store.game_detail(id)) {
        Some(Some(detail)) => Reread::Shown(Box::new(detail)),
        Some(None) => Reread::Gone,
        None => Reread::Unreadable,
    }
}

/// Ce qu'une demande a fait. La base le dit quand elle est lisible, quoi
/// qu'ait répondu l'agent ; sinon, c'est sa réponse qui décide : une
/// lecture manquée n'efface pas un succès.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Écrite, avec le jeton qui la défait s'il est arrivé.
    Done(Option<Undo>),
    Refused,
    /// Ni réponse ni base lisible : rien à dire.
    Unknown,
}

/// `written` : ce que dit la base relue, `None` si elle est illisible.
fn verdict(written: Option<bool>, outcome: Result<Outcome, String>) -> Verdict {
    match (written, outcome) {
        (Some(false), _) => Verdict::Refused,
        (Some(true), Ok(Outcome::Done { undo })) => Verdict::Done(undo),
        // Refusée ou sans réponse, et pourtant écrite.
        (Some(true), _) => Verdict::Done(None),
        (None, Ok(Outcome::Done { undo })) => Verdict::Done(undo),
        (None, Ok(Outcome::Failed(_))) => Verdict::Refused,
        (None, Err(_)) => Verdict::Unknown,
    }
}

/// Ce que retire « Supprimer le jeu » ou « Ce n'est pas un jeu ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GameErasure {
    Delete,
    NotGame,
}

fn log(what: &str, outcome: &Result<Outcome, String>) {
    match outcome {
        Ok(Outcome::Done { .. }) => {}
        Ok(Outcome::Failed(code)) => {
            eprintln!("temps-de-jeu : {what} refusé par l'agent : {code:?}");
        }
        Err(e) => eprintln!("temps-de-jeu : {what} : {e}"),
    }
}

impl GameSheet {
    pub(super) fn detail(&self) -> Option<&GameDetail> {
        self.loaded.as_ref().map(|loaded| &loaded.detail)
    }

    /// Envoie `message` ; `then` reçoit la réponse, l'écran toujours là.
    fn ask(
        &self,
        message: UiMessage,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
        then: impl FnOnce(&mut GameSheet, Result<Outcome, String>, &mut Window, &mut Context<GameSheet>)
        + 'static,
    ) {
        let sent = cx.global::<Commands>().send(message, cx);
        cx.spawn_in(window, async move |sheet, cx| {
            let outcome = sent.await;
            let _ = sheet.update_in(cx, |sheet, window, cx| then(sheet, outcome, window, cx));
        })
        .detach();
    }

    /// La fiche montre `id` : c'est d'elle que parlent ses boutons.
    fn showing(&self, id: GameId) -> bool {
        self.game == Some(id)
    }

    /// Relit le jeu `id`, même sans `data_changed` : l'agent a pu écrire
    /// avant de le publier. La fiche prend la lecture si elle le montre.
    fn reread(&mut self, id: GameId, cx: &mut Context<GameSheet>) -> Reread {
        let read = read_game(id, cx);
        if let Reread::Shown(detail) = &read
            && self.showing(id)
        {
            let version = self.feed.read(cx).data_version();
            self.loaded = Some(super::Loaded {
                version,
                detail: (**detail).clone(),
            });
            cx.notify();
        }
        read
    }

    /// Le focus revient au « … » de l'en-tête s'il n'est plus nulle part :
    /// sur une entrée d'un menu fermé, ou sur un bouton parti.
    pub(super) fn refocus_if_lost(&self, window: &mut Window, cx: &mut App) {
        let lost = match window.focused(cx) {
            None => true,
            Some(focus) => self.item_focus.contains(&focus) || focus == self.message_button,
        };
        if lost && self.game.is_some() {
            window.focus(&self.more_focus, cx);
        }
    }

    // ------------------------------------------------------------ menus

    /// Le « … » de l'en-tête : ouvre le menu Corriger, ou le ferme.
    pub(super) fn toggle_game_menu(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        if self.popup.is_some() {
            self.close_popup(window, cx);
            return;
        }
        if self.leaving || self.detail().is_none() {
            return;
        }
        let Some(game) = self.game else {
            return;
        };
        // Fusionner avec soi-même serait refusé : l'entrée attend un autre
        // jeu.
        let others = cx
            .global::<Database>()
            .read(|store| store.library())
            .is_some_and(|games| games.iter().any(|g| g.id != game));
        self.renaming = None;
        self.popup = Some(Popup::Game { others });
        self.focus_first_item(window, cx);
        cx.notify();
    }

    /// Le « … » d'une session : ouvre son menu, ou le ferme.
    pub(super) fn toggle_session_menu(
        &mut self,
        session: SessionId,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        if self.popup.is_some() {
            self.close_popup(window, cx);
            return;
        }
        self.popup = Some(Popup::Session(session));
        self.focus_first_item(window, cx);
        cx.notify();
    }

    /// « Séparer… » : la liste des jeux absorbés, dans le même menu.
    pub(super) fn open_split_list(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        self.popup = Some(Popup::Split);
        self.focus_first_item(window, cx);
        cx.notify();
    }

    fn focus_first_item(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        self.ensure_items(cx);
        window.focus(&self.item_focus[0], cx);
    }

    /// Assez d'entrées pour le plus long des menus : les jeux absorbés, plus
    /// les entrées fixes.
    pub(super) fn ensure_items(&mut self, cx: &mut Context<GameSheet>) {
        let absorbed = self.detail().map_or(0, |d| d.absorbed.len());
        while self.item_focus.len() < absorbed.max(super::MENU_SPLIT_INLINE) + 6 {
            self.item_focus.push(cx.focus_handle().tab_stop(true));
        }
    }

    /// Ferme ce qui flotte ; le focus revient au bouton qui l'avait ouvert.
    pub(super) fn close_popup(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        let Some(popup) = self.popup.take() else {
            return;
        };
        let trigger = match popup {
            Popup::Session(session) => self.session_focus.get(&session).cloned(),
            Popup::Game { .. } | Popup::Split | Popup::Merge(_) => None,
        };
        window.focus(trigger.as_ref().unwrap_or(&self.more_focus), cx);
        cx.notify();
    }

    // ------------------------------------------------------------ renommer

    /// Le nom devient un champ, le nom entier sélectionné : celui qu'on voit,
    /// même s'il attend encore la réponse de l'agent.
    pub(super) fn start_rename(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        if self.leaving {
            return;
        }
        let Some(name) = self.shown_name() else {
            return;
        };
        self.popup = None;
        self.renaming = Some(super::rename::Rename::new(&name, window, cx));
        cx.notify();
    }

    /// Le nom affiché : celui envoyé à l'agent tant qu'il n'a pas répondu.
    pub(super) fn shown_name(&self) -> Option<String> {
        self.pending_name
            .clone()
            .or_else(|| self.detail().map(|d| d.name.clone()))
    }

    /// Entrée, ou le focus parti ailleurs. Un nom vide ou inchangé garde
    /// l'ancien, sans message ; `refocus` rend le focus au crayon.
    pub(super) fn commit_rename(
        &mut self,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        let Some(rename) = self.renaming.take() else {
            return;
        };
        if refocus {
            window.focus(&self.rename_focus, cx);
        }
        cx.notify();
        let typed = rename.typed(cx);
        let (Some(game), Some(old)) = (self.game, self.shown_name()) else {
            return;
        };
        if typed.is_empty() || typed == old {
            return;
        }
        self.pending_name = Some(typed.clone());
        let message = UiMessage::RenameGame {
            request_id: 1,
            game_id: game,
            name: typed.clone(),
        };
        self.ask(message, window, cx, move |sheet, outcome, _, cx| {
            log("renommage", &outcome);
            if sheet.showing(game) {
                sheet.pending_name = None;
                cx.notify();
            }
            let written = match sheet.reread(game, cx) {
                Reread::Shown(detail) => Some(detail.name == typed),
                // Parti entre-temps : son nom ne se lit plus nulle part.
                Reread::Gone => return,
                Reread::Unreadable => None,
            };
            if verdict(written, outcome) == Verdict::Refused {
                sheet.teller.tell(Told::RenameRefused(old), cx);
            }
        });
    }

    /// Échap : le nom reste ce qu'il était.
    pub(super) fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        if self.renaming.take().is_some() {
            window.focus(&self.rename_focus, cx);
            cx.notify();
        }
    }

    // ------------------------------------------------------------ fusionner

    pub(super) fn open_merge(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        let Some(game) = self.game else {
            return;
        };
        let Some(mut games) = cx.global::<Database>().read(|store| store.library()) else {
            return;
        };
        // Dans l'ordre de l'écran Jeux, par défaut : du plus joué au moins
        // joué.
        LibraryOrder::Time.sort(&mut games);
        games.retain(|g| g.id != game);
        let merge = Merge::new(games, window, cx);
        merge.focus(window, cx);
        self.popup = Some(Popup::Merge(merge));
        cx.notify();
    }

    /// Le jeu de la fiche rejoint `target`, qui garde son nom et sa
    /// jaquette ; la fiche devient celle de `target`. « Annuler » le sépare
    /// de nouveau, si rien d'autre ne l'avait rejoint avant : la séparation
    /// rend alors exactement l'état d'avant.
    pub(super) fn merge_into(
        &mut self,
        target: LibraryGame,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        let Some(detail) = self.detail() else {
            return;
        };
        let source = Named {
            id: detail.id,
            name: detail.name.clone(),
        };
        let exact = detail.absorbed.is_empty();
        let target = Named {
            id: target.id,
            name: target.name,
        };
        self.popup = None;
        window.focus(&self.more_focus, cx);
        self.leaving = true;
        cx.notify();
        let message = UiMessage::MergeGames {
            request_id: 1,
            source_id: source.id,
            target_id: target.id,
        };
        self.ask(message, window, cx, move |sheet, outcome, window, cx| {
            log("fusion", &outcome);
            let here = sheet.showing(source.id);
            if here {
                sheet.leaving = false;
            }
            let written = match sheet.reread(source.id, cx) {
                Reread::Shown(_) => Some(false),
                Reread::Gone => Some(true),
                Reread::Unreadable => None,
            };
            match verdict(written, outcome) {
                Verdict::Done(_) => {
                    if exact {
                        let reverse = Reverse::Split(source.id);
                        let change = Change::Merged {
                            source,
                            target: target.clone(),
                        };
                        sheet.offer_for(change, reverse, cx);
                    } else {
                        sheet.teller.tell(
                            Told::MergedForGood {
                                source: source.name,
                                target: target.name.clone(),
                            },
                            cx,
                        );
                    }
                    if here {
                        cx.emit(Screen::Game(target.id, sheet.back));
                    }
                }
                Verdict::Refused => {
                    sheet.teller.tell(
                        Told::MergeRefused {
                            source: source.name,
                            target: target.name,
                        },
                        cx,
                    );
                    if here {
                        sheet.refocus_if_lost(window, cx);
                    }
                }
                Verdict::Unknown => {}
            }
        });
    }

    // ------------------------------------------------------------ séparer

    /// « Séparer <jeu> » : il retrouve son nom, sa jaquette et ses sessions.
    /// « Annuler » le fusionne de nouveau : un jeu absorbé n'en a jamais
    /// absorbé d'autres (contracts/ipc.md, `merge_games`).
    pub(super) fn split(
        &mut self,
        absorbed: AbsorbedGame,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        let Some(detail) = self.detail() else {
            return;
        };
        let target = Named {
            id: detail.id,
            name: detail.name.clone(),
        };
        let game = Named::from(absorbed);
        self.popup = None;
        window.focus(&self.more_focus, cx);
        cx.notify();
        let message = UiMessage::SplitGame {
            request_id: 1,
            game_id: game.id,
        };
        self.ask(message, window, cx, move |sheet, outcome, _, cx| {
            log("séparation", &outcome);
            let written = match sheet.reread(target.id, cx) {
                Reread::Shown(detail) => Some(!detail.absorbed.iter().any(|a| a.id == game.id)),
                Reread::Gone | Reread::Unreadable => None,
            };
            match verdict(written, outcome) {
                Verdict::Done(_) => {
                    let reverse = Reverse::Merge {
                        source: game.id,
                        target: target.id,
                    };
                    sheet.offer_for(Change::Split { game, target }, reverse, cx);
                }
                Verdict::Refused => sheet.teller.tell(
                    Told::SplitRefused {
                        name: game.name,
                        target: target.name,
                    },
                    cx,
                ),
                Verdict::Unknown => {}
            }
        });
    }

    // ------------------------------------------------------------ supprimer

    /// « Supprimer le jeu » ou « Ce n'est pas un jeu » : le jeu part, et
    /// l'écran revient à la liste d'où la fiche a été ouverte.
    pub(super) fn erase_game(
        &mut self,
        erasure: GameErasure,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        let Some(detail) = self.detail() else {
            return;
        };
        let game = Named {
            id: detail.id,
            name: detail.name.clone(),
        };
        let id = game.id;
        let (message, change) = match erasure {
            GameErasure::NotGame => (
                UiMessage::MarkNotGame {
                    request_id: 1,
                    target: NotGameTarget::Game { game_id: id },
                },
                Change::NotGame(game.clone()),
            ),
            GameErasure::Delete => (
                UiMessage::DeleteGame {
                    request_id: 1,
                    game_id: id,
                },
                Change::GameDeleted {
                    game: game.clone(),
                    playing: self.playing(cx),
                },
            ),
        };
        self.popup = None;
        window.focus(&self.more_focus, cx);
        self.leaving = true;
        cx.notify();
        self.ask(message, window, cx, move |sheet, outcome, window, cx| {
            log("suppression du jeu", &outcome);
            let here = sheet.showing(id);
            if here {
                sheet.leaving = false;
            }
            let written = match sheet.reread(id, cx) {
                Reread::Shown(_) => Some(false),
                Reread::Gone => Some(true),
                Reread::Unreadable => None,
            };
            match verdict(written, outcome) {
                Verdict::Done(undo) => {
                    sheet.done(change, undo, cx);
                    if here {
                        cx.emit(Screen::Tab(sheet.back));
                    }
                }
                Verdict::Refused => {
                    let told = match erasure {
                        GameErasure::NotGame => Told::DismissRefused(game.name),
                        GameErasure::Delete => Told::DeleteRefused(game.name),
                    };
                    sheet.teller.tell(told, cx);
                    if here {
                        sheet.refocus_if_lost(window, cx);
                    }
                }
                Verdict::Unknown => {}
            }
        });
    }

    /// Le jeu de la fiche est celui que l'agent mesure en ce moment.
    fn playing(&self, cx: &App) -> bool {
        let now = self
            .feed
            .read(cx)
            .now(std::time::Instant::now(), cx.global::<Clock>());
        now.live()
            .and_then(|live| live.current.as_ref())
            .is_some_and(|current| Some(current.game_id) == self.game)
    }

    /// « Supprimer la session » : la ligne part tout de suite, le focus
    /// passe au « … » de la suivante, ou de la précédente si c'était la
    /// dernière, ou à celui de l'en-tête.
    pub(super) fn delete_session(
        &mut self,
        session: SessionId,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        let (Some(game), Some(detail)) = (self.game, self.detail()) else {
            return;
        };
        let shown: Vec<SessionId> = self
            .visible_sessions(detail)
            .filter(|s| !s.is_open)
            .map(|s| s.id)
            .collect();
        let Some(index) = shown.iter().position(|id| *id == session) else {
            return;
        };
        let next = shown
            .get(index + 1)
            .or_else(|| index.checked_sub(1).and_then(|before| shown.get(before)))
            .and_then(|next| self.session_focus.get(next))
            .unwrap_or(&self.more_focus)
            .clone();
        self.popup = None;
        self.asked_sessions.push(session);
        window.focus(&next, cx);
        cx.notify();
        let message = UiMessage::DeleteSession {
            request_id: 1,
            session_id: session,
        };
        self.ask(message, window, cx, move |sheet, outcome, window, cx| {
            log("suppression de la session", &outcome);
            sheet.asked_sessions.retain(|id| *id != session);
            cx.notify();
            let written = match sheet.reread(game, cx) {
                Reread::Shown(detail) => Some(!detail.sessions.iter().any(|s| s.id == session)),
                Reread::Gone => Some(true),
                Reread::Unreadable => None,
            };
            let unread = written.is_none();
            match verdict(written, outcome) {
                Verdict::Done(undo) => {
                    // La base illisible garde l'ancienne lecture : la ligne
                    // n'y revient pas pour autant.
                    if unread && sheet.showing(game) {
                        sheet.forget_session(session);
                    }
                    sheet.done(Change::SessionDeleted { id: session, game }, undo, cx);
                }
                Verdict::Refused => {
                    sheet.teller.tell(Told::SessionDeleteRefused, cx);
                    if sheet.showing(game) {
                        sheet.refocus_if_lost(window, cx);
                    }
                }
                Verdict::Unknown => {}
            }
        });
    }

    /// Retire `session` de la fiche lue : l'agent l'a supprimée.
    fn forget_session(&mut self, session: SessionId) {
        if let Some(loaded) = &mut self.loaded {
            loaded.detail.sessions.retain(|s| s.id != session);
        }
    }

    // ------------------------------------------------------------ annuler

    /// Une action écrite : le message propose de la défaire avec son jeton,
    /// ou dit seulement qu'elle a eu lieu si le jeton s'est perdu.
    fn done(&mut self, change: Change, undo: Option<Undo>, cx: &mut Context<GameSheet>) {
        match undo {
            Some(undo) => self.offer(
                Undoable {
                    change,
                    reverse: Reverse::Token(undo.token),
                    until: undo.until,
                },
                cx,
            ),
            None => self.teller.tell(Told::Done(change), cx),
        }
    }

    /// Une action que défait la commande `reverse`, dans le même délai que
    /// celles qui ont un jeton.
    fn offer_for(&mut self, change: Change, reverse: Reverse, cx: &mut Context<GameSheet>) {
        let now = cx.global::<Clock>().timestamp().as_millisecond();
        let until = now + UNDO_DELAY.as_millis() as i64;
        self.offer(
            Undoable {
                change,
                reverse,
                until,
            },
            cx,
        );
    }

    fn offer(&mut self, undo: Undoable, cx: &mut Context<GameSheet>) {
        let mut undoable = self.offer.take().map_or_else(Vec::new, |o| o.undoable);
        undoable.push(undo);
        self.propose(undoable, cx);
    }

    /// Propose de défaire les actions dont le jeton vaut encore, et se
    /// refait quand le premier échoit. Plus aucune : le message s'en va, et
    /// ce qui l'attendait se dit.
    fn propose(&mut self, mut undoable: Vec<Undoable>, cx: &mut Context<GameSheet>) {
        let now = cx.global::<Clock>().timestamp().as_millisecond();
        undoable.retain(|undo| now < undo.until);
        let Some(first) = undoable.iter().map(|undo| undo.until).min() else {
            cx.emit(Notice::Withdraw(Subject::Game));
            self.offer = None;
            self.teller.ended(&|_| Some(true), cx);
            return;
        };
        let changes: Vec<&Change> = undoable.iter().map(|undo| &undo.change).collect();
        let text = offer_text(&changes, cx.global::<I18n>());
        let scope = if undoable.len() == 1 {
            UndoScope::One
        } else {
            UndoScope::All
        };
        self.teller.hold();
        cx.emit(Notice::with_undo(Subject::Game, text, scope));
        let left = Duration::from_millis((first - now).unsigned_abs());
        let expiry = cx.spawn(async move |sheet, cx| {
            cx.background_executor().timer(left).await;
            let _ = sheet.update(cx, |sheet, cx| {
                if let Some(offer) = sheet.offer.take() {
                    sheet.propose(offer.undoable, cx);
                }
            });
        });
        self.offer = Some(Offer {
            undoable,
            _expiry: expiry,
        });
    }

    /// Le message de la fiche est parti, défait ou de lui-même.
    pub fn message_event(
        &mut self,
        event: MessageEvent,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        if let MessageEvent::Undo(_) = event {
            self.undo_all(window, cx);
        }
        self.offer = None;
        self.teller.ended(&|_| Some(true), cx);
    }

    /// Défait les actions du message ; un jeton échu ne part pas, l'agent
    /// le refuserait. La base dit ensuite ce qui est revenu.
    fn undo_all(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        let Some(Offer { undoable, .. }) = self.offer.take() else {
            return;
        };
        let now = cx.global::<Clock>().timestamp().as_millisecond();
        let commands = cx.global::<Commands>();
        let sent: Vec<_> = undoable
            .iter()
            .filter(|undo| now < undo.until)
            .map(|undo| commands.send(undo.reverse.message(), cx))
            .collect();
        let changes: Vec<Change> = undoable.into_iter().map(|undo| undo.change).collect();
        // Jusqu'à la réponse, le focus resté sur « Annuler » attend : il ira à
        // ce qui revient.
        self.undoing = true;
        cx.spawn_in(window, async move |sheet, cx| {
            for answer in sent {
                log("annulation", &answer.await);
            }
            let _ = sheet.update_in(cx, |sheet, window, cx| sheet.undone(changes, window, cx));
        })
        .detach();
    }

    fn undone(&mut self, changes: Vec<Change>, window: &mut Window, cx: &mut Context<GameSheet>) {
        self.undoing = false;
        let mut back = Vec::new();
        let mut still = Vec::new();
        for change in changes {
            match change.is_back(cx) {
                Some(true) => back.push(change),
                Some(false) => still.push(change),
                None => {}
            }
        }
        if !still.is_empty() {
            self.teller.tell(Told::NotUndone(still), cx);
        }
        let Some(game) = self.game else {
            return;
        };
        if let Reread::Gone = self.reread(game, cx) {
            // Une séparation défaite a pu fusionner de nouveau le jeu montré.
            cx.emit(Screen::Tab(self.back));
            return;
        }
        // Le bouton du message est parti avec lui : le focus va à la
        // première session rendue, sinon au « … » de l'en-tête.
        let lost = window
            .focused(cx)
            .is_none_or(|focus| focus == self.message_button);
        if lost {
            let session = back.iter().find_map(|change| match change {
                Change::SessionDeleted { id, .. } => self.session_focus.get(id),
                _ => None,
            });
            window.focus(session.unwrap_or(&self.more_focus), cx);
        }
    }
}

#[cfg(test)]
mod verdict_tests {
    use tdj_core::protocol::ErrorCode;

    use super::*;

    fn done(token: Option<&str>) -> Result<Outcome, String> {
        Ok(Outcome::Done {
            undo: token.map(|token| Undo {
                token: token.into(),
                until: 9,
            }),
        })
    }

    /// La base lisible décide ; illisible, la réponse de l'agent : un
    /// succès n'est pas perdu parce que la relecture a échoué.
    #[test]
    fn the_base_decides_and_the_answer_when_it_cannot_be_read() {
        let refused = || Ok(Outcome::Failed(ErrorCode::Internal));
        let lost = || Err("perdue".to_owned());
        assert_eq!(verdict(Some(false), done(Some("u"))), Verdict::Refused);
        assert!(matches!(
            verdict(Some(true), done(Some("u"))),
            Verdict::Done(Some(_))
        ));
        assert_eq!(verdict(Some(true), lost()), Verdict::Done(None));
        assert_eq!(verdict(Some(true), refused()), Verdict::Done(None));
        assert!(matches!(
            verdict(None, done(Some("u"))),
            Verdict::Done(Some(_))
        ));
        assert_eq!(verdict(None, refused()), Verdict::Refused);
        assert_eq!(verdict(None, lost()), Verdict::Unknown);
    }
}
