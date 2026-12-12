//! Le message qui flotte en bas à gauche du contenu (design-system.md,
//! « Message » ; maquettes, `toast`) : 480 px au plus, 8 secondes à
//! l'écran. Deux lignes au plus est une règle de rédaction : un texte plus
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

/// Le temps d'affichage, délai arrêté non compté.
pub const SHOWN_FOR: Duration = Duration::from_secs(8);
const MAX_WIDTH: f32 = 480.;
const MIN_HEIGHT: f32 = 50.;
/// La montée de l'entrée, que le mouvement réduit retire.
const RISE: f32 = 8.;

/// Ce qu'un écran demande à la coquille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Show(SharedString),
    /// Retire ce message s'il est encore affiché : ce qu'il disait n'est
    /// plus vrai.
    Withdraw(SharedString),
}

pub struct MessageArea {
    shown: Option<Shown>,
    hovered: bool,
    window_active: bool,
}

struct Shown {
    text: SharedString,
    /// Ce qui reste du délai.
    left: Duration,
    /// Depuis quand le délai court, à l'horloge de l'exécuteur (simulée
    /// dans les tests) ; `None` s'il est arrêté.
    running_since: Option<Instant>,
    /// Le délai en cours ou la sortie : le remplacer l'annule.
    timer: Option<Task<()>>,
    /// Début de l'entrée et de la sortie, à l'horloge réelle : le fondu.
    appeared: Instant,
    leaving: Option<Instant>,
}

impl MessageArea {
    pub fn new(window_active: bool) -> MessageArea {
        MessageArea {
            shown: None,
            hovered: false,
            window_active,
        }
    }

    pub fn notice(&mut self, notice: &Notice, cx: &mut Context<Self>) {
        match notice {
            Notice::Show(text) => self.show(text.clone(), cx),
            Notice::Withdraw(text) => {
                if self.text() == Some(text) {
                    self.shown = None;
                    cx.notify();
                }
            }
        }
    }

    fn show(&mut self, text: SharedString, cx: &mut Context<Self>) {
        self.shown = Some(Shown {
            text,
            left: SHOWN_FOR,
            running_since: None,
            timer: None,
            appeared: Instant::now(),
            leaving: None,
        });
        self.resume(cx);
        cx.notify();
    }

    pub fn text(&self) -> Option<&SharedString> {
        self.shown
            .as_ref()
            .filter(|shown| shown.leaving.is_none())
            .map(|shown| &shown.text)
    }

    pub fn set_window_active(&mut self, active: bool, cx: &mut Context<Self>) {
        self.window_active = active;
        self.pause_or_resume(cx);
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.hovered = hovered;
        self.pause_or_resume(cx);
    }

    fn pause_or_resume(&mut self, cx: &mut Context<Self>) {
        if self.hovered || !self.window_active {
            let now = cx.background_executor().now();
            if let Some(shown) = self.shown.as_mut().filter(|s| s.leaving.is_none())
                && let Some(since) = shown.running_since.take()
            {
                shown.left = shown.left.saturating_sub(now.duration_since(since));
                shown.timer = None;
            }
        } else {
            self.resume(cx);
        }
    }

    fn resume(&mut self, cx: &mut Context<Self>) {
        if self.hovered || !self.window_active {
            return;
        }
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        if shown.leaving.is_some() || shown.running_since.is_some() {
            return;
        }
        shown.running_since = Some(cx.background_executor().now());
        let left = shown.left;
        shown.timer = Some(cx.spawn(async move |area, cx| {
            cx.background_executor().timer(left).await;
            let _ = area.update(cx, |area, cx| area.leave(cx));
        }));
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        shown.leaving = Some(Instant::now());
        shown.running_since = None;
        shown.timer = Some(cx.spawn(async move |area, cx| {
            cx.background_executor().timer(motion::FAST).await;
            let _ = area.update(cx, |area, cx| {
                area.shown = None;
                cx.notify();
            });
        }));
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
        let (opacity, lowered, moving) = match shown.leaving {
            Some(since) => {
                let t = progress(since, motion::FAST);
                (1. - t, 0., t < 1.)
            }
            None => {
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
