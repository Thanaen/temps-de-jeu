//! Le menu Corriger de la fiche (T067, FR-022, FR-023, FR-025, FR-026 ;
//! design-system.md, « Corriger en un geste », « Défaire une fusion ») :
//! ce qui est ouvert, les commandes envoyées à l'agent et ce que la fiche
//! en dit.
//!
//! Chaque correction passe par l'agent ([`Commands`]) et la fiche relit la
//! base à sa réponse : c'est la base qui dit ce qui a eu lieu. Une demande
//! refusée ou sans réponse le dit dans un message, jamais en silence
//! ([`Teller`]). Seules les suppressions et « Ce n'est pas un jeu » se
//! défont (contracts/ipc.md) : leur message propose « Annuler », ou « Tout
//! annuler » quand plusieurs sont dans le délai, et ce que la fiche a
//! d'autre à dire attend qu'il s'en aille.

use std::time::Duration;

use gpui::{App, Context, Window};
use tdj_core::model::{GameId, SessionId};
use tdj_core::protocol::{NotGameTarget, Outcome, UiMessage};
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

/// Ce qu'une suppression ou un écart a retiré, que l'agent sait rendre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Erased {
    Session {
        id: SessionId,
        /// Le jeu de la fiche d'où elle a été supprimée.
        game: GameId,
    },
    Game {
        id: GameId,
        name: String,
        /// Il tournait : sa session en cours repart de zéro.
        playing: bool,
    },
    /// « Ce n'est pas un jeu ».
    NotGame { id: GameId, name: String },
}

impl Erased {
    /// La base le montre de nouveau : l'annulation a abouti.
    fn is_back(&self, cx: &App) -> Option<bool> {
        let database = cx.global::<Database>();
        match self {
            Erased::Session { id, game } => database
                .read(|store| store.game_detail(*game))
                .map(|detail| detail.is_some_and(|d| d.sessions.iter().any(|s| s.id == *id))),
            Erased::Game { id, .. } => database
                .read(|store| store.game_detail(*id))
                .map(|detail| detail.is_some()),
            // Le jeu reste, avec son temps d'avant le suivi : ce sont ses
            // programmes qui reviennent.
            Erased::NotGame { id, .. } => database
                .read(|store| store.game_detail(*id))
                .map(|detail| detail.is_some_and(|d| d.has_programs)),
        }
    }

    /// Ce que dit le message d'une seule action, avec ou sans bouton.
    fn done_text(&self, i18n: &I18n) -> String {
        match self {
            Erased::Session { .. } => i18n.text(Text::SessionDeleted),
            Erased::Game {
                name,
                playing: false,
                ..
            } => i18n.template(Template::GameDeleted {
                name: &message_cut(name),
            }),
            Erased::Game {
                name,
                playing: true,
                ..
            } => i18n.template(Template::GameDeletedPlaying {
                name: &message_cut(name),
            }),
            Erased::NotGame { name, .. } => i18n.template(Template::GameDismissed {
                name: &message_cut(name),
            }),
        }
    }

    fn kind(&self) -> u8 {
        match self {
            Erased::Session { .. } => 0,
            Erased::Game { .. } => 1,
            Erased::NotGame { .. } => 2,
        }
    }
}

/// Ce que dit le message de plusieurs actions du délai : un compte de leur
/// sorte, ou « 3 modifications effectuées. » pour un mélange.
fn offer_text(erased: &[&Erased], i18n: &I18n) -> String {
    match erased {
        [one] => one.done_text(i18n),
        [first, rest @ ..] => {
            let count = erased.len() as u64;
            match first {
                _ if rest.iter().any(|e| e.kind() != first.kind()) => {
                    i18n.count(Counted::ChangesDone, count)
                }
                Erased::Session { .. } => i18n.count(Counted::SessionsDeleted, count),
                Erased::Game { .. } => i18n.count(Counted::GamesDeleted, count),
                Erased::NotGame { .. } => i18n.count(Counted::GamesDismissed, count),
            }
        }
        [] => String::new(),
    }
}

/// Une action que l'agent peut défaire jusqu'à `until`, en millisecondes
/// UTC.
struct Undoable {
    erased: Erased,
    token: String,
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
    Merged {
        source: String,
        target: String,
    },
    Split {
        name: String,
        target: String,
    },
    /// Supprimé ou écarté, sans jeton pour le défaire : la réponse s'est
    /// perdue en route.
    Erased(Erased),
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
    /// Défaits à la demande, ils sont restés supprimés ou écartés.
    NotUndone(Vec<Erased>),
}

impl teller::Told for Told {
    /// Rien ne retire un message de la fiche : il dit ce qui vient d'avoir
    /// lieu.
    type Key = ();

    fn still_true(&self, _: &dyn Fn(()) -> Option<bool>) -> Option<Told> {
        Some(self.clone())
    }

    fn failure(&self) -> bool {
        !matches!(
            self,
            Told::Merged { .. } | Told::Split { .. } | Told::Erased(_)
        )
    }

    fn text(&self, i18n: &I18n) -> String {
        let cut = |name: &str| message_cut(name);
        match self {
            Told::Merged { source, target } => i18n.template(Template::GameMerged {
                source: &cut(source),
                target: &cut(target),
            }),
            Told::Split { name, target } => i18n.template(Template::GameSplitDone {
                name: &cut(name),
                target: &cut(target),
            }),
            Told::Erased(erased) => erased.done_text(i18n),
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
            Told::NotUndone(erased) => match erased.as_slice() {
                [Erased::Session { .. }] => i18n.text(Text::SessionStillDeleted),
                [Erased::Game { name, .. }] => {
                    i18n.template(Template::GameStillDeleted { name: &cut(name) })
                }
                [Erased::NotGame { name, .. }] => {
                    i18n.template(Template::GameStillDismissed { name: &cut(name) })
                }
                all => i18n.count(Counted::ChangesNotUndone, all.len() as u64),
            },
        }
    }
}

/// Ce que la base dit du jeu de la fiche, relue.
enum Reread {
    Shown,
    Gone,
    /// Base absente ou illisible : rien à en conclure.
    Unreadable,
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

    /// Relit la fiche, même sans `data_changed` : l'agent a pu écrire avant
    /// de le publier.
    fn reread(&mut self, cx: &mut Context<GameSheet>) -> Reread {
        let Some(game) = self.game else {
            return Reread::Unreadable;
        };
        let version = self.feed.read(cx).data_version();
        match cx
            .global::<Database>()
            .read(|store| store.game_detail(game))
        {
            Some(Some(detail)) => {
                self.loaded = Some(super::Loaded { version, detail });
                cx.notify();
                Reread::Shown
            }
            Some(None) => Reread::Gone,
            None => Reread::Unreadable,
        }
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

    /// Le nom devient un champ, le nom entier sélectionné.
    pub(super) fn start_rename(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        if self.leaving {
            return;
        }
        let Some(name) = self.detail().map(|d| d.name.clone()) else {
            return;
        };
        self.popup = None;
        self.renaming = Some(super::rename::Rename::new(&name, window, cx));
        cx.notify();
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
        let (Some(game), Some(old)) = (self.game, self.detail().map(|d| d.name.clone())) else {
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
            sheet.pending_name = None;
            cx.notify();
            if let Reread::Shown = sheet.reread(cx)
                && sheet.detail().is_some_and(|d| d.name != typed)
            {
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
    /// jaquette ; la fiche devient celle de `target`.
    pub(super) fn merge_into(
        &mut self,
        target: LibraryGame,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        let (Some(source), Some(name)) = (self.game, self.detail().map(|d| d.name.clone())) else {
            return;
        };
        self.popup = None;
        window.focus(&self.more_focus, cx);
        self.leaving = true;
        cx.notify();
        let message = UiMessage::MergeGames {
            request_id: 1,
            source_id: source,
            target_id: target.id,
        };
        self.ask(message, window, cx, move |sheet, outcome, window, cx| {
            log("fusion", &outcome);
            sheet.leaving = false;
            match sheet.reread(cx) {
                Reread::Gone => {
                    sheet.teller.tell(
                        Told::Merged {
                            source: name,
                            target: target.name,
                        },
                        cx,
                    );
                    cx.emit(Screen::Game(target.id, sheet.back));
                }
                Reread::Shown => {
                    sheet.teller.tell(
                        Told::MergeRefused {
                            source: name,
                            target: target.name,
                        },
                        cx,
                    );
                    sheet.refocus_if_lost(window, cx);
                }
                Reread::Unreadable => {}
            }
        });
    }

    // ------------------------------------------------------------ séparer

    /// « Séparer <jeu> » : il retrouve son nom, sa jaquette et ses sessions.
    pub(super) fn split(
        &mut self,
        absorbed: AbsorbedGame,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        let Some(target) = self.detail().map(|d| d.name.clone()) else {
            return;
        };
        self.popup = None;
        window.focus(&self.more_focus, cx);
        cx.notify();
        let message = UiMessage::SplitGame {
            request_id: 1,
            game_id: absorbed.id,
        };
        self.ask(message, window, cx, move |sheet, outcome, _, cx| {
            log("séparation", &outcome);
            if let Reread::Shown = sheet.reread(cx) {
                let still = sheet
                    .detail()
                    .is_some_and(|d| d.absorbed.iter().any(|a| a.id == absorbed.id));
                let told = if still {
                    Told::SplitRefused {
                        name: absorbed.name,
                        target,
                    }
                } else {
                    Told::Split {
                        name: absorbed.name,
                        target,
                    }
                };
                sheet.teller.tell(told, cx);
            }
        });
    }

    // ------------------------------------------------------------ supprimer

    /// « Supprimer le jeu » ou « Ce n'est pas un jeu » : le jeu part, et
    /// l'écran revient à la liste d'où la fiche a été ouverte.
    pub(super) fn erase_game(
        &mut self,
        not_game: bool,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) {
        let (Some(id), Some(name)) = (self.game, self.detail().map(|d| d.name.clone())) else {
            return;
        };
        let playing = self.playing(cx);
        let (message, erased) = if not_game {
            (
                UiMessage::MarkNotGame {
                    request_id: 1,
                    target: NotGameTarget::Game { game_id: id },
                },
                Erased::NotGame {
                    id,
                    name: name.clone(),
                },
            )
        } else {
            (
                UiMessage::DeleteGame {
                    request_id: 1,
                    game_id: id,
                },
                Erased::Game {
                    id,
                    name: name.clone(),
                    playing,
                },
            )
        };
        self.popup = None;
        window.focus(&self.more_focus, cx);
        self.leaving = true;
        cx.notify();
        self.ask(message, window, cx, move |sheet, outcome, window, cx| {
            log("suppression du jeu", &outcome);
            sheet.leaving = false;
            // « Ce n'est pas un jeu » laisse le jeu, sans programme ni
            // session (contracts/ipc.md) : c'est ce qui dit l'écart.
            let gone = match sheet.reread(cx) {
                Reread::Gone => true,
                Reread::Shown => not_game && sheet.detail().is_some_and(|d| !d.has_programs),
                Reread::Unreadable => return,
            };
            match outcome {
                Ok(Outcome::Done { undo: Some(undo) }) if gone => {
                    sheet.offer(
                        Undoable {
                            erased,
                            token: undo.token,
                            until: undo.until,
                        },
                        cx,
                    );
                }
                _ if gone => sheet.teller.tell(Told::Erased(erased), cx),
                _ => {
                    let told = if not_game {
                        Told::DismissRefused(name)
                    } else {
                        Told::DeleteRefused(name)
                    };
                    sheet.teller.tell(told, cx);
                    sheet.refocus_if_lost(window, cx);
                    return;
                }
            }
            cx.emit(Screen::Tab(sheet.back));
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
            if !matches!(sheet.reread(cx), Reread::Shown) {
                return;
            }
            let still = sheet
                .detail()
                .is_some_and(|d| d.sessions.iter().any(|s| s.id == session));
            let erased = Erased::Session { id: session, game };
            match outcome {
                _ if still => {
                    sheet.teller.tell(Told::SessionDeleteRefused, cx);
                    sheet.refocus_if_lost(window, cx);
                }
                Ok(Outcome::Done { undo: Some(undo) }) => sheet.offer(
                    Undoable {
                        erased,
                        token: undo.token,
                        until: undo.until,
                    },
                    cx,
                ),
                _ => sheet.teller.tell(Told::Erased(erased), cx),
            }
        });
    }

    // ------------------------------------------------------------ annuler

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
        let erased: Vec<&Erased> = undoable.iter().map(|undo| &undo.erased).collect();
        let text = offer_text(&erased, cx.global::<I18n>());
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
            .map(|undo| {
                commands.send(
                    UiMessage::Undo {
                        request_id: 1,
                        undo_token: undo.token.clone(),
                    },
                    cx,
                )
            })
            .collect();
        let erased: Vec<Erased> = undoable.into_iter().map(|undo| undo.erased).collect();
        cx.spawn_in(window, async move |sheet, cx| {
            for answer in sent {
                log("annulation", &answer.await);
            }
            let _ = sheet.update_in(cx, |sheet, window, cx| sheet.undone(erased, window, cx));
        })
        .detach();
    }

    fn undone(&mut self, erased: Vec<Erased>, window: &mut Window, cx: &mut Context<GameSheet>) {
        let mut back = Vec::new();
        let mut still = Vec::new();
        for erased in erased {
            match erased.is_back(cx) {
                Some(true) => back.push(erased),
                Some(false) => still.push(erased),
                None => {}
            }
        }
        if !still.is_empty() {
            self.teller.tell(Told::NotUndone(still), cx);
        }
        if self.game.is_none() {
            return;
        }
        let _ = self.reread(cx);
        // Le bouton du message est parti avec lui : le focus va à la
        // première session rendue, sinon au « … » de l'en-tête.
        let lost = window
            .focused(cx)
            .is_none_or(|focus| focus == self.message_button);
        if lost {
            let session = back.iter().find_map(|erased| match erased {
                Erased::Session { id, .. } => self.session_focus.get(id),
                Erased::Game { .. } | Erased::NotGame { .. } => None,
            });
            window.focus(session.unwrap_or(&self.more_focus), cx);
        }
    }
}
