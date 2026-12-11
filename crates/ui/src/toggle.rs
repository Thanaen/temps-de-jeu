//! Bascule (design-system.md, section 4) : une piste de 40 × 24 dans une
//! cible de 44 × 32, sans l'accent, réservé au présent. Activée, piste et
//! contour `text_primary`, pastille `bg_app` ; désactivée, piste `bg_raised`,
//! contour `border_strong`, pastille `text_secondary`. La pastille glisse en
//! 120 ms, d'un coup en mouvement réduit ; reprise en route, elle repart de
//! là où elle est. L'anneau de focus entoure la piste.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    Animation, AnimationExt as _, App, ClickEvent, Div, FocusHandle, InteractiveElement as _,
    IntoElement as _, ParentElement as _, Pixels, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, px,
};

use crate::focus::focus_ring;
use crate::theme::{Colors, motion, radius};

const KNOB: Pixels = px(16.);
/// Depuis l'intérieur du contour, comme dans la maquette.
const KNOB_INSET: f32 = 3.;
const KNOB_TRAVEL: f32 = 16.;

/// L'état d'une bascule, et de quoi faire glisser sa pastille.
#[derive(Debug, Clone, Copy)]
pub struct ToggleState {
    on: bool,
    /// Changements depuis [`ToggleState::reset`] : la pastille ne glisse
    /// qu'après un changement, pas à l'affichage.
    flips: usize,
    /// Le dernier changement : quand, et d'où partait la pastille (0 à
    /// gauche, 1 à droite).
    moved: Option<(Instant, f32)>,
}

impl ToggleState {
    pub fn new(on: bool) -> ToggleState {
        ToggleState {
            on,
            flips: 0,
            moved: None,
        }
    }

    #[cfg(test)]
    pub fn on(&self) -> bool {
        self.on
    }

    /// Rend `false` si la bascule était déjà dans cet état.
    pub fn set(&mut self, on: bool) -> bool {
        if on == self.on {
            return false;
        }
        let now = Instant::now();
        let from = self.position(now);
        self.on = on;
        self.flips += 1;
        self.moved = Some((now, from));
        true
    }

    /// À l'ouverture d'un écran : l'état, sans glissement.
    pub fn reset(&mut self, on: bool) {
        *self = ToggleState::new(on);
    }

    fn target(&self) -> f32 {
        if self.on { 1. } else { 0. }
    }

    /// Où est la pastille à `now`, à la même courbe que l'animation.
    fn position(&self, now: Instant) -> f32 {
        let Some((at, from)) = self.moved else {
            return self.target();
        };
        let t = (now.duration_since(at).as_secs_f32() / motion::FAST.as_secs_f32()).min(1.);
        from + (self.target() - from) * motion::ease_out_soft(t)
    }
}

pub struct Toggle<'a> {
    pub id: &'static str,
    /// Le nom du réglage, lu avec l'état de la bascule.
    pub label: String,
    /// La description du réglage, lue comme celle de la bascule.
    pub description: String,
    pub state: ToggleState,
    pub focus: &'a FocusHandle,
}

impl Toggle<'_> {
    /// `on_toggle` reçoit l'état demandé.
    pub fn render(
        self,
        colors: &Colors,
        reduce_motion: bool,
        on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let Toggle {
            id,
            label,
            description,
            state,
            focus,
        } = self;
        let on = state.on;
        let ring = focus_ring(colors, colors.bg_app);
        let (track, border, knob) = if on {
            (colors.text_primary, colors.text_primary, colors.bg_app)
        } else {
            (
                colors.bg_raised,
                colors.border_strong,
                colors.text_secondary,
            )
        };
        let knob = div()
            .absolute()
            .top(px(KNOB_INSET))
            .size(KNOB)
            .rounded_full()
            .bg(knob);
        let at = |position: f32| px(KNOB_INSET + KNOB_TRAVEL * position);
        let knob = match state.moved {
            Some((_, from)) if !reduce_motion => {
                let to = state.target();
                knob.with_animation(
                    (id, state.flips),
                    Animation::new(motion::FAST).with_easing(motion::ease_out_soft),
                    move |knob, t| knob.left(at(from + (to - from) * t)),
                )
                .into_any_element()
            }
            _ => knob.left(at(state.target())).into_any_element(),
        };
        let on_toggle = Rc::new(on_toggle);
        let pointer = Rc::clone(&on_toggle);
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(44.))
            .h(px(32.))
            .debug_selector(move || id.to_owned())
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, window, cx| pointer(!on, window, cx))
            .child(
                div()
                    .id((id, 1_usize))
                    .track_focus(focus)
                    .debug_selector(move || format!("{id}-track"))
                    .role(Role::Switch)
                    .aria_label(SharedString::from(label))
                    .aria_description(SharedString::from(description))
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .relative()
                    .w(px(40.))
                    .h(px(24.))
                    .rounded(radius::FULL)
                    .border_1()
                    .border_color(border)
                    .bg(track)
                    .focus_visible(move |style| style.shadow(ring))
                    // Au clavier, Entrée et Espace arrivent ici ; à la
                    // souris, la cible entière répond, une seule fois.
                    .on_click(move |_: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        on_toggle(!on, window, cx);
                    })
                    .child(knob),
            )
    }
}
