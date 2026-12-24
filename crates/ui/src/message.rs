//! Le message qui flotte en bas à gauche du contenu (design-system.md,
//! « Message » ; maquettes, `toast`) : 480 px au plus, 8 secondes à
//! l'écran (`motion::UNDO_DELAY`). Deux lignes au plus est une règle de rédaction : un texte plus
//! long passe à la ligne plutôt que d'être coupé. Le délai s'arrête tant que le
//! pointeur ou le focus est dessus, ou que la fenêtre est inactive. Un
//! nouveau message remplace le précédent et repart pour 8 secondes.
//!
//! Un message qui défait porte un bouton (« Annuler », « Tout annuler ») :
//! son clic, ou Ctrl+Z tant qu'il est affiché, revient à l'écran qui l'a
//! demandé ([`MessageEvent::Undo`]). L'écran apprend aussi quand son message
//! s'en va de lui-même ([`MessageEvent::Ended`]) : ce qu'il proposait ne
//! l'est plus.
//! Seul un message de son sujet remplace un message qui défait : celui d'un
//! autre sujet attend qu'il s'en aille, pour que rien ne fasse perdre une
//! annulation encore possible. Les messages qui attendent passent chacun à
//! leur tour, dans l'ordre d'arrivée ; un message qui défait n'attend pas.

use std::time::{Duration, Instant};

use gpui::{
    BoxShadow, Context, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window, div, point, px, relative,
};

use crate::appearance::Appearance;
use crate::button::secondary_button;
use crate::env::Env;
use crate::i18n::{I18n, Text};
use crate::theme::{motion, radius, size, space, type_size};

const MIN_HEIGHT: f32 = 50.;
/// La montée de l'entrée, que le mouvement réduit retire.
const RISE: f32 = 8.;

/// Ce dont parle un message : un écran retire le sien sans connaître son
/// texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    InternetAccess,
    /// Ce qui vient d'être décidé des programmes non reconnus, et qui se
    /// défait peut-être.
    Programs,
    /// Un programme écarté proposé de nouveau, ou resté écarté.
    Dismissed,
    /// Ce qui vient d'être corrigé d'un jeu ou de ses sessions, et qui se
    /// défait peut-être (menu Corriger de la fiche).
    Game,
    /// Le résultat d'un export de l'historique.
    Export,
    /// Le résultat de « Tout effacer ».
    Wipe,
    /// Une mise à jour qui n'a pas pu s'installer.
    Update,
}

/// Ce que défait le bouton d'un message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoScope {
    /// Une action : « Annuler ».
    One,
    /// Plusieurs actions dans le délai : « Tout annuler ».
    All,
}

impl UndoScope {
    pub fn label(self, i18n: &I18n) -> String {
        i18n.text(match self {
            UndoScope::One => Text::MessageUndo,
            UndoScope::All => Text::MessageUndoAll,
        })
    }
}

/// Ce qu'un écran demande à la coquille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// Montre `text`. Avec `undo`, le bouton qui défait ce qu'il dit. Un
    /// message du même sujet se met à jour sans rejouer son entrée ; le
    /// délai, lui, repart.
    Show {
        subject: Subject,
        text: SharedString,
        undo: Option<UndoScope>,
    },
    /// Retire le message de ce sujet, affiché ou en attente : ce qu'il
    /// disait n'est plus vrai.
    Withdraw(Subject),
    /// Montre `text`, sans bouton, à la place de tout message affiché ou en
    /// attente : après « Tout effacer », ce qu'ils disaient ou défaisaient
    /// n'existe plus.
    Supersede {
        subject: Subject,
        text: SharedString,
    },
}

impl Notice {
    /// Un message sans bouton.
    pub fn show(subject: Subject, text: impl Into<SharedString>) -> Notice {
        Notice::Show {
            subject,
            text: text.into(),
            undo: None,
        }
    }

    /// Un message qui défait ce qu'il dit.
    pub fn with_undo(subject: Subject, text: impl Into<SharedString>, undo: UndoScope) -> Notice {
        Notice::Show {
            subject,
            text: text.into(),
            undo: Some(undo),
        }
    }
}

/// Ce que la zone dit à la coquille, qui le passe à l'écran du sujet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageEvent {
    /// Le bouton du message, ou Ctrl+Z pendant qu'il est affiché.
    Undo(Subject),
    /// Le message de ce sujet s'en va de lui-même : délai écoulé, ou
    /// remplacé par celui d'un autre sujet. Retiré ou défait, l'écran le
    /// sait déjà, et il a pu montrer un nouveau message depuis.
    Ended(Subject),
    /// Le message de ce sujet, affiché ou en attente, a été remplacé par
    /// celui de « Tout effacer » : ce qu'il disait ou défaisait n'existe
    /// plus, et rien de ce que l'écran gardait à dire ne vaut encore.
    Superseded(Subject),
}

impl MessageEvent {
    pub fn subject(self) -> Subject {
        match self {
            MessageEvent::Undo(subject)
            | MessageEvent::Ended(subject)
            | MessageEvent::Superseded(subject) => subject,
        }
    }
}

pub struct MessageArea {
    shown: Option<Shown>,
    /// Les messages qui attendent leur tour, dans l'ordre d'arrivée, un par
    /// sujet : arrivés pendant un message qui défait d'un autre sujet, ou
    /// derrière d'autres qui attendaient déjà.
    waiting: Vec<Waiting>,
    hovered: bool,
    /// Le focus est sur le bouton du message.
    focused: bool,
    window_active: bool,
    button_focus: FocusHandle,
    _focus: [Subscription; 2],
}

struct Waiting {
    subject: Subject,
    text: SharedString,
    undo: Option<UndoScope>,
}

struct Shown {
    subject: Subject,
    text: SharedString,
    undo: Option<UndoScope>,
    /// Début de l'entrée, à l'horloge réelle : le fondu.
    appeared: Instant,
    phase: Phase,
}

/// Les délais se comptent à l'horloge de l'exécuteur, simulée dans les
/// tests ; remplacer une tâche l'annule.
enum Phase {
    Paused {
        left: Duration,
    },
    Running {
        left: Duration,
        since: Instant,
        _timer: Task<()>,
    },
    /// La sortie, depuis `since` à l'horloge réelle.
    Leaving {
        since: Instant,
        _timer: Task<()>,
    },
}

impl MessageArea {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> MessageArea {
        cx.observe_window_activation(window, |area, window, cx| {
            area.window_active = window.is_window_active();
            area.pause_or_resume(cx);
        })
        .detach();
        let button_focus = cx.focus_handle().tab_stop(true);
        let focus = [
            cx.on_focus(&button_focus, window, |area, _, cx| {
                area.set_focused(true, cx);
            }),
            cx.on_blur(&button_focus, window, |area, _, cx| {
                area.set_focused(false, cx);
            }),
        ];
        MessageArea {
            shown: None,
            waiting: Vec::new(),
            hovered: false,
            focused: false,
            window_active: window.is_window_active(),
            button_focus,
            _focus: focus,
        }
    }

    pub fn notice(&mut self, notice: &Notice, cx: &mut Context<Self>) {
        match notice {
            Notice::Show {
                subject,
                text,
                undo,
            } => {
                let next = Waiting {
                    subject: *subject,
                    text: text.clone(),
                    undo: *undo,
                };
                // Le message affiché de ce sujet se met à jour ; sinon, un
                // message sans bouton attend son tour.
                let holds = undo.is_none()
                    && match self.visible() {
                        Some(shown) if shown.subject == *subject => false,
                        Some(shown) => shown.undo.is_some() || !self.waiting.is_empty(),
                        None => !self.waiting.is_empty(),
                    };
                if !holds {
                    self.show(next, cx);
                } else if let Some(same) = self.waiting.iter_mut().find(|w| w.subject == *subject) {
                    *same = next;
                } else {
                    self.waiting.push(next);
                }
            }
            Notice::Withdraw(subject) => {
                self.waiting.retain(|w| w.subject != *subject);
                if self.visible().is_some_and(|s| s.subject == *subject) {
                    self.leave(false, cx);
                }
            }
            Notice::Supersede { subject, text } => {
                let shown = self.visible().map(|shown| shown.subject);
                let waiting = self.waiting.drain(..).map(|waiting| waiting.subject);
                let gone: Vec<Subject> = shown
                    .into_iter()
                    .chain(waiting)
                    .filter(|gone| gone != subject)
                    .collect();
                // Remplacé ici, pas par `show`, qui le dirait terminé.
                self.shown = None;
                for gone in gone {
                    cx.emit(MessageEvent::Superseded(gone));
                }
                self.show(
                    Waiting {
                        subject: *subject,
                        text: text.clone(),
                        undo: None,
                    },
                    cx,
                );
            }
        }
    }

    fn show(&mut self, next: Waiting, cx: &mut Context<Self>) {
        // Plus ancien, celui de ce sujet qui attendait ne dit plus vrai.
        self.waiting.retain(|w| w.subject != next.subject);
        let showing = self.visible().map(|shown| (shown.subject, shown.appeared));
        if let Some((old, _)) = showing
            && old != next.subject
        {
            cx.emit(MessageEvent::Ended(old));
        }
        let appeared = match showing {
            Some((old, appeared)) if old == next.subject => appeared,
            _ => Instant::now(),
        };
        self.shown = Some(Shown {
            subject: next.subject,
            text: next.text,
            undo: next.undo,
            appeared,
            phase: Phase::Paused {
                left: motion::UNDO_DELAY,
            },
        });
        self.pause_or_resume(cx);
        cx.notify();
    }

    /// Défait ce que dit le message affiché, s'il a un bouton : l'écran du
    /// sujet le fait, le message s'en va.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let Some(subject) = self
            .visible()
            .filter(|shown| shown.undo.is_some())
            .map(|shown| shown.subject)
        else {
            return;
        };
        cx.emit(MessageEvent::Undo(subject));
        self.leave(false, cx);
    }

    /// Le message affiché, sauf pendant sa sortie.
    fn visible(&self) -> Option<&Shown> {
        self.shown
            .as_ref()
            .filter(|shown| !matches!(shown.phase, Phase::Leaving { .. }))
    }

    /// Le texte affiché, sauf pendant la sortie.
    #[cfg(test)]
    pub fn text(&self) -> Option<&SharedString> {
        self.visible().map(|shown| &shown.text)
    }

    /// Le bouton du message affiché.
    #[cfg(test)]
    pub fn undo_scope(&self) -> Option<UndoScope> {
        self.visible().and_then(|shown| shown.undo)
    }

    /// Le message affiché a un bouton : le focus peut y rester.
    pub fn shows_button(&self) -> bool {
        self.visible().is_some_and(|shown| shown.undo.is_some())
    }

    /// Le bouton du message : un écran sait ainsi si le focus y est resté.
    pub fn button_focus(&self) -> &FocusHandle {
        &self.button_focus
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.hovered = hovered;
        self.pause_or_resume(cx);
    }

    fn set_focused(&mut self, focused: bool, cx: &mut Context<Self>) {
        self.focused = focused;
        self.pause_or_resume(cx);
    }

    fn pause_or_resume(&mut self, cx: &mut Context<Self>) {
        let paused = self.hovered || self.focused || !self.window_active;
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        let now = cx.background_executor().now();
        shown.phase = match std::mem::replace(
            &mut shown.phase,
            Phase::Paused {
                left: Duration::ZERO,
            },
        ) {
            Phase::Running { left, since, .. } if paused => Phase::Paused {
                left: left.saturating_sub(now.duration_since(since)),
            },
            Phase::Paused { left } if !paused => Phase::Running {
                left,
                since: now,
                _timer: cx.spawn(async move |area, cx| {
                    cx.background_executor().timer(left).await;
                    let _ = area.update(cx, |area, cx| area.leave(true, cx));
                }),
            },
            phase => phase,
        };
    }

    /// Le message s'en va. `ended` : il le fait de lui-même, et l'écran du
    /// sujet l'apprend ; un retrait ou une annulation viennent de lui.
    fn leave(&mut self, ended: bool, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        if matches!(shown.phase, Phase::Leaving { .. }) {
            return;
        }
        let subject = shown.subject;
        shown.phase = Phase::Leaving {
            since: Instant::now(),
            _timer: cx.spawn(async move |area, cx| {
                cx.background_executor().timer(motion::FAST).await;
                let _ = area.update(cx, |area, cx| {
                    area.shown = None;
                    // L'élément disparu, GPUI ne dira jamais que le pointeur
                    // ou le focus en est sorti : le message suivant doit
                    // partir en comptant.
                    area.hovered = false;
                    area.focused = false;
                    if !area.waiting.is_empty() {
                        let next = area.waiting.remove(0);
                        area.show(next, cx);
                    }
                    cx.notify();
                });
            }),
        };
        if ended {
            cx.emit(MessageEvent::Ended(subject));
        }
        cx.notify();
    }
}

impl Render for MessageArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(shown) = &self.shown else {
            return div();
        };
        let colors = Appearance::colors(cx);
        let reduce_motion = cx.global::<Env>().reduce_motion;
        // Calculés ici plutôt que confiés à `with_animation`, que GPUI saute
        // en mouvement réduit : le fondu, lui, reste.
        let progress = |since: Instant, length: Duration| {
            (since.elapsed().as_secs_f32() / length.as_secs_f32()).min(1.)
        };
        let (opacity, lowered, moving) = match shown.phase {
            Phase::Leaving { since, .. } => {
                let t = progress(since, motion::FAST);
                (1. - t, 0., t < 1.)
            }
            Phase::Paused { .. } | Phase::Running { .. } => {
                let t = progress(shown.appeared, motion::BASE);
                let rise = if reduce_motion { 0. } else { RISE };
                (
                    motion::ease_out(t),
                    rise * (1. - motion::ease_out(t)),
                    t < 1.,
                )
            }
        };
        if moving {
            window.request_animation_frame();
        }
        let text = shown.text.clone();
        let button = shown.undo.map(|scope| {
            secondary_button(
                "message-undo",
                scope.label(cx.global::<I18n>()),
                &self.button_focus,
                colors.bg_raised,
            )
            .on_click(cx.listener(|area, _: &gpui::ClickEvent, _, cx| {
                area.undo(cx);
            }))
            .element(&colors)
        });
        let with_button = button.is_some();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(space::S6 - px(lowered))
            .child(
                div()
                    .w_full()
                    .max_w(size::CONTENT_MAX_WIDTH)
                    .mx_auto()
                    .px(size::PAGE_MARGIN)
                    .flex()
                    .child(
                        div()
                            .id("message")
                            .role(Role::Status)
                            .aria_label(text.clone())
                            .occlude()
                            .on_hover(cx.listener(|area, hovered: &bool, _, cx| {
                                area.set_hovered(*hovered, cx);
                            }))
                            .max_w(size::TOAST_MAX_WIDTH)
                            .min_h(px(MIN_HEIGHT))
                            .pl(space::S4)
                            .pr(if with_button { space::S2 } else { space::S4 })
                            .py(space::S2)
                            .flex()
                            .items_center()
                            .gap(space::S4)
                            .bg(colors.bg_raised)
                            .border_1()
                            .border_color(colors.border_strong)
                            .rounded(radius::MD)
                            .shadow(vec![BoxShadow {
                                color: colors.shadow.into(),
                                offset: point(px(0.), px(8.)),
                                blur_radius: px(24.),
                                spread_radius: px(0.),
                                inset: false,
                            }])
                            .opacity(opacity)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(type_size::SMALL)
                                    .line_height(relative(1.4))
                                    .text_color(colors.text_primary)
                                    .child(text),
                            )
                            .children(button),
                    ),
            )
    }
}

impl EventEmitter<MessageEvent> for MessageArea {}

#[cfg(test)]
mod tests;
