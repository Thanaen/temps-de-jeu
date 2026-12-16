//! Le message qui propose de défaire ([`UndoOffer`]) : les actions encore
//! dans leur délai, de la plus ancienne à la plus récente, et l'échéance de la
//! première. Chaque action a la sienne, huit secondes après elle ; à
//! l'échéance, le message se refait sans elle, même en pause, et part avec
//! la dernière. Plusieurs actions : « Tout annuler ».
//!
//! L'écran garde ce qu'il a d'autre à dire tant que le message est là
//! ([`UndoScreen::offer_shown`]) et le dit quand il s'en va
//! ([`UndoScreen::offer_ended`]).

use std::time::Duration;

use gpui::{Context, EventEmitter, Task, Window};
use tdj_core::protocol::UiMessage;

use crate::clock::Clock;
use crate::commands::{Commands, log};
use crate::i18n::I18n;
use crate::message::{Notice, Subject, UndoScope};

/// Une action que l'agent sait défaire.
pub(crate) trait Undoable: Sized {
    /// La fin de son délai, en millisecondes UTC.
    fn until(&self) -> i64;

    /// La commande qui la défait.
    fn reverse(&self) -> UiMessage;

    /// Ce que dit le message qui propose de défaire `all`, une action au
    /// moins.
    fn offer_text(all: &[Self], i18n: &I18n) -> String;
}

/// Les actions du message, tant qu'il est affiché.
pub(crate) struct UndoOffer<U> {
    undoable: Vec<U>,
    /// Refait le message sans la première action échue, à son échéance.
    expiry: Option<Task<()>>,
}

impl<U> UndoOffer<U> {
    pub(crate) fn new() -> UndoOffer<U> {
        UndoOffer {
            undoable: Vec::new(),
            expiry: None,
        }
    }

    /// Le message propose de défaire.
    pub(crate) fn is_some(&self) -> bool {
        !self.undoable.is_empty()
    }

    /// Le message est parti : plus rien à défaire.
    pub(crate) fn clear(&mut self) {
        self.undoable.clear();
        self.expiry = None;
    }
}

/// Un écran dont le message propose de défaire.
pub(crate) trait UndoScreen: EventEmitter<Notice> + Sized + 'static {
    type Undoable: Undoable;

    /// Le sujet de ses messages.
    const SUBJECT: Subject;

    /// Ce que l'écran retient d'une action défaite.
    type Settled;

    fn undo_offer(&mut self) -> &mut UndoOffer<Self::Undoable>;

    /// Lit ce qu'est devenue `undo`, une fois défaites elle et les actions
    /// plus récentes.
    fn settle(&mut self, undo: Self::Undoable, cx: &mut Context<Self>) -> Self::Settled;

    /// Le message qui défait s'affiche : ce que l'écran a d'autre à dire
    /// attend.
    fn offer_shown(&mut self);

    /// Le message qui défait s'en est allé de lui-même : ce qui attendait
    /// se dit.
    fn offer_ended(&mut self, cx: &mut Context<Self>);

    /// Ajoute une action au message ; il repart pour son délai.
    fn offer_undo(&mut self, undo: Self::Undoable, cx: &mut Context<Self>) {
        self.undo_offer().undoable.push(undo);
        self.propose_undo(cx);
    }

    /// Propose de défaire les actions dont le délai court encore, et se
    /// refait quand le premier échoit. Plus aucune : le message s'en va.
    fn propose_undo(&mut self, cx: &mut Context<Self>) {
        let now = cx.global::<Clock>().timestamp().as_millisecond();
        let offer = self.undo_offer();
        offer.undoable.retain(|undo| now < undo.until());
        let Some(first) = offer.undoable.iter().map(Undoable::until).min() else {
            offer.clear();
            cx.emit(Notice::Withdraw(Self::SUBJECT));
            self.offer_ended(cx);
            return;
        };
        let text = Self::Undoable::offer_text(&offer.undoable, cx.global::<I18n>());
        let scope = if offer.undoable.len() == 1 {
            UndoScope::One
        } else {
            UndoScope::All
        };
        let left = Duration::from_millis((first - now).unsigned_abs());
        offer.expiry = Some(cx.spawn(async move |screen, cx| {
            cx.background_executor().timer(left).await;
            let _ = screen.update(cx, |screen, cx| {
                if screen.undo_offer().is_some() {
                    screen.propose_undo(cx);
                }
            });
        }));
        self.offer_shown();
        cx.emit(Notice::with_undo(Self::SUBJECT, text, scope));
    }

    /// « Annuler » : défait les actions du message.
    ///
    /// Les jetons (suppressions, écarts) partent au clic, l'un après l'autre
    /// et du plus ancien au plus récent ([`Commands::send`]) : le premier à
    /// échoir part le premier. L'échéance se lit au clic ; un agent lent peut
    /// laisser échoir un jeton récent qui attend son tour. Une fois leurs
    /// réponses là, les actions se reprennent de la plus récente à la plus
    /// ancienne : une fusion ou une séparation, que l'agent défait sans
    /// jeton, part alors, et l'action se règle ([`settle`]) une fois défaite
    /// la plus récente, dans la base telle qu'elle l'avait trouvée (une
    /// session supprimée sur une fiche fusionnée ensuite ne s'y relit
    /// qu'après la séparation). La commande d'une action échue au clic ne
    /// part pas. `then` les reçoit toutes, de la plus ancienne à la plus
    /// récente.
    ///
    /// [`settle`]: UndoScreen::settle
    fn undo_offered(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: fn(&mut Self, Vec<Self::Settled>, &mut Window, &mut Context<Self>),
    ) {
        let offer = self.undo_offer();
        let undoable = std::mem::take(&mut offer.undoable);
        offer.clear();
        if undoable.is_empty() {
            return;
        }
        let now = cx.global::<Clock>().timestamp().as_millisecond();
        let commands = cx.global::<Commands>();
        let tokens: Vec<_> = undoable
            .iter()
            .filter(|undo| now < undo.until() && by_token(*undo))
            .map(|undo| commands.send(undo.reverse(), cx))
            .collect();
        cx.spawn_in(window, async move |screen, cx| {
            for answer in tokens {
                log("annulation", &answer.await);
            }
            let mut settled = Vec::with_capacity(undoable.len());
            for undo in undoable.into_iter().rev() {
                if now < undo.until() && !by_token(&undo) {
                    let reverse = undo.reverse();
                    let Ok(answer) = cx.update(|_, cx| cx.global::<Commands>().send(reverse, cx))
                    else {
                        return;
                    };
                    log("annulation", &answer.await);
                }
                let Ok(one) = screen.update(cx, |screen, cx| screen.settle(undo, cx)) else {
                    return;
                };
                settled.push(one);
            }
            settled.reverse();
            let _ = screen.update_in(cx, |screen, window, cx| then(screen, settled, window, cx));
        })
        .detach();
    }
}

/// L'agent défait `undo` par son jeton, qui a sa propre échéance.
fn by_token(undo: &impl Undoable) -> bool {
    matches!(undo.reverse(), UiMessage::Undo { .. })
}
