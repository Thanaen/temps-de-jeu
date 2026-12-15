//! Le message sans bouton d'un écran ([`Teller`]) : ce qu'il
//! dit, ce qui attend son tour, et ce qui ne se dit plus quand la base a
//! changé.
//!
//! La règle : un échec affiché n'est jamais remplacé ; ce qui suit attend
//! qu'il s'en aille, chaque échec à son tour, et une confirmation après
//! eux. Une confirmation affichée cède la place à ce qui arrive. Quand
//! l'écran montre un message à lui que rien ne remplace (« Annuler »),
//! tout attend.

use gpui::{Context, EventEmitter};

use crate::i18n::I18n;
use crate::message::{Notice, Subject};

/// Ce que dit un message sans bouton, propre à chaque écran.
pub(crate) trait Told: Clone + PartialEq {
    /// Ce qui identifie une ligne de la liste dont parle le message.
    type Key;

    /// Ce qui reste vrai du message quand la liste est celle que dit
    /// `listing` (dans la liste ou non, `None` tant qu'une demande sur la
    /// ligne attend sa réponse) ; `None` s'il ne dit plus rien de vrai. Sans
    /// liste, rien ne le retire : il dit ce qui vient d'avoir lieu.
    fn still_true(&self, _listing: &dyn Fn(Self::Key) -> Option<bool>) -> Option<Self> {
        Some(self.clone())
    }

    /// Ce qui n'a pas été fait comme demandé : rien ne le remplace tant
    /// qu'il est à dire.
    fn failure(&self) -> bool;

    fn text(&self, i18n: &I18n) -> String;
}

/// Le message sans bouton d'un écran, affiché ou en attente.
pub(crate) struct Teller<T> {
    subject: Subject,
    /// Le message affiché, jusqu'à ce qu'il s'en aille.
    said: Option<T>,
    /// L'écran montre un message à lui, que rien ne remplace.
    held: bool,
    /// Ce qui attend, dans l'ordre : chaque échec, puis la confirmation
    /// la plus récente.
    waiting: Vec<T>,
}

impl<T: Told> Teller<T> {
    pub(crate) fn new(subject: Subject) -> Teller<T> {
        Teller {
            subject,
            said: None,
            held: false,
            waiting: Vec::new(),
        }
    }

    /// Montre `told`, ou le fait attendre derrière un échec affiché ou le
    /// message de l'écran. Ce qui est déjà affiché ne se redit pas.
    pub(crate) fn tell<S: EventEmitter<Notice>>(&mut self, told: T, cx: &mut Context<S>) {
        if self.said.as_ref() == Some(&told) {
            return;
        }
        if !self.held && !self.said.as_ref().is_some_and(Told::failure) {
            self.say(told, cx);
        } else if told.failure() {
            if !self.waiting.contains(&told) {
                let after_failures = self
                    .waiting
                    .iter()
                    .position(|waiting| !waiting.failure())
                    .unwrap_or(self.waiting.len());
                self.waiting.insert(after_failures, told);
            }
        } else {
            self.waiting.retain(Told::failure);
            self.waiting.push(told);
        }
    }

    /// L'écran montre un message à lui (« Annuler ») : ce qui était
    /// affiché cède la place, un échec en tête de ce qui attend.
    pub(crate) fn hold(&mut self) {
        self.held = true;
        if let Some(told) = self.said.take()
            && told.failure()
        {
            self.waiting.insert(0, told);
        }
    }

    /// Le message affiché est parti, de lui-même ou défait : ce qui
    /// attendait se dit, s'il est encore vrai ; le reste attend son tour.
    pub(crate) fn ended<S: EventEmitter<Notice>>(
        &mut self,
        listing: &dyn Fn(T::Key) -> Option<bool>,
        cx: &mut Context<S>,
    ) {
        self.held = false;
        self.said = None;
        while !self.waiting.is_empty() {
            let told = self.waiting.remove(0);
            if let Some(told) = told.still_true(listing) {
                self.say(told, cx);
                return;
            }
        }
    }

    /// « Tout effacer » a remplacé le message : rien de ce qui attendait ne
    /// se dit plus.
    pub(crate) fn forget(&mut self) {
        self.held = false;
        self.said = None;
        self.waiting.clear();
    }

    /// La liste a changé : le message affiché dit ce qui reste vrai, ou se
    /// retire.
    pub(crate) fn refresh<S: EventEmitter<Notice>>(
        &mut self,
        listing: &dyn Fn(T::Key) -> Option<bool>,
        cx: &mut Context<S>,
    ) {
        let Some(said) = &self.said else {
            return;
        };
        match said.still_true(listing) {
            Some(now) if now == *said => {}
            Some(now) => self.say(now, cx),
            None => {
                cx.emit(Notice::Withdraw(self.subject));
                self.ended(listing, cx);
            }
        }
    }

    /// [`Teller::ended`], pour un écran sans liste.
    pub(crate) fn ended_unlisted<S: EventEmitter<Notice>>(&mut self, cx: &mut Context<S>)
    where
        T: Told<Key = ()>,
    {
        self.ended(&|()| Some(true), cx);
    }

    fn say<S: EventEmitter<Notice>>(&mut self, told: T, cx: &mut Context<S>) {
        let text = told.text(cx.global::<I18n>());
        cx.emit(Notice::show(self.subject, text));
        self.said = Some(told);
    }
}
