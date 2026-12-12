//! Le message qui flotte en bas à gauche du contenu (design-system.md,
//! « Message » ; maquettes, `toast`) : 480 px au plus, 8 secondes à
//! l'écran (`motion::UNDO_DELAY`). Deux lignes au plus est une règle de rédaction : un texte plus
//! long passe à la ligne plutôt que d'être coupé. Le délai s'arrête tant que le
//! pointeur est dessus ou que la fenêtre est inactive. Un nouveau message
//! remplace le précédent et repart pour 8 secondes.
//!
//! Pour l'instant sans bouton : « Annuler » viendra avec les actions qui
//! s'annulent (T064).

use std::time::{Duration, Instant};

use gpui::{
    BoxShadow, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window, div, point, px,
    relative,
};

use crate::appearance::Appearance;
use crate::env::Env;
use crate::theme::{motion, radius, size, space, type_size};

const MAX_WIDTH: f32 = 480.;
const MIN_HEIGHT: f32 = 50.;
/// La montée de l'entrée, que le mouvement réduit retire.
const RISE: f32 = 8.;

/// Ce dont parle un message : un écran retire le sien sans connaître son
/// texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    InternetAccess,
}

/// Ce qu'un écran demande à la coquille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Show(Subject, SharedString),
    /// Retire le message de ce sujet s'il est affiché : ce qu'il disait
    /// n'est plus vrai.
    Withdraw(Subject),
}

pub struct MessageArea {
    shown: Option<Shown>,
    hovered: bool,
    window_active: bool,
}

struct Shown {
    subject: Subject,
    text: SharedString,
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
        MessageArea {
            shown: None,
            hovered: false,
            window_active: window.is_window_active(),
        }
    }

    pub fn notice(&mut self, notice: &Notice, cx: &mut Context<Self>) {
        match notice {
            Notice::Show(subject, text) => {
                self.shown = Some(Shown {
                    subject: *subject,
                    text: text.clone(),
                    appeared: Instant::now(),
                    phase: Phase::Paused {
                        left: motion::UNDO_DELAY,
                    },
                });
                self.pause_or_resume(cx);
                cx.notify();
            }
            Notice::Withdraw(subject) => {
                if self.shown.as_ref().is_some_and(|s| s.subject == *subject) {
                    self.leave(cx);
                }
            }
        }
    }

    /// Le texte affiché, sauf pendant la sortie.
    #[cfg(test)]
    pub fn text(&self) -> Option<&SharedString> {
        self.shown
            .as_ref()
            .filter(|shown| !matches!(shown.phase, Phase::Leaving { .. }))
            .map(|shown| &shown.text)
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.hovered = hovered;
        self.pause_or_resume(cx);
    }

    fn pause_or_resume(&mut self, cx: &mut Context<Self>) {
        let paused = self.hovered || !self.window_active;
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
                    let _ = area.update(cx, |area, cx| area.leave(cx));
                }),
            },
            phase => phase,
        };
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        if matches!(shown.phase, Phase::Leaving { .. }) {
            return;
        }
        shown.phase = Phase::Leaving {
            since: Instant::now(),
            _timer: cx.spawn(async move |area, cx| {
                cx.background_executor().timer(motion::FAST).await;
                let _ = area.update(cx, |area, cx| {
                    area.shown = None;
                    // L'élément disparu, GPUI ne dira jamais que le pointeur
                    // en est sorti : le message suivant doit partir en
                    // comptant.
                    area.hovered = false;
                    cx.notify();
                });
            }),
        };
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
                            .max_w(px(MAX_WIDTH))
                            .min_h(px(MIN_HEIGHT))
                            .px(space::S4)
                            .py(space::S2)
                            .flex()
                            .items_center()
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
                                    .text_size(type_size::SMALL)
                                    .line_height(relative(1.4))
                                    .text_color(colors.text_primary)
                                    .child(text),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests;
