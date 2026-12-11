//! Bascule (design-system.md, section 4) : une piste de 40 × 24 dans une
//! cible de 44 × 32, sans l'accent, réservé au présent. Activée, piste et
//! contour `text_primary`, pastille `bg_app` ; désactivée, piste `bg_raised`,
//! contour `border_strong`, pastille `text_secondary`. La pastille glisse en
//! 120 ms, d'un coup en mouvement réduit. L'anneau de focus entoure la piste.

use std::rc::Rc;

use gpui::{
    Animation, AnimationExt as _, App, ClickEvent, Div, FocusHandle, InteractiveElement as _,
    IntoElement as _, ParentElement as _, Pixels, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, px,
};

use crate::focus::focus_ring;
use crate::theme::{Colors, motion, radius};

const KNOB: Pixels = px(16.);
const KNOB_INSET: f32 = 3.;
const KNOB_TRAVEL: f32 = 16.;

pub struct Toggle<'a> {
    pub id: &'static str,
    /// Le nom du réglage, lu avec l'état de la bascule.
    pub label: String,
    /// La description du réglage, lue comme celle de la bascule.
    pub description: String,
    pub on: bool,
    /// Nombre de bascules depuis l'ouverture de l'écran : la pastille ne
    /// glisse qu'après un changement, pas à l'affichage.
    pub flips: usize,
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
            on,
            flips,
            focus,
        } = self;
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
            .top(px(KNOB_INSET - 1.))
            .size(KNOB)
            .rounded_full()
            .bg(knob);
        // La piste a un contour de 1 px : la pastille se place depuis son
        // intérieur.
        let at = |t: f32| px(KNOB_INSET - 1. + KNOB_TRAVEL * t);
        let knob = if flips == 0 || reduce_motion {
            knob.left(at(if on { 1. } else { 0. })).into_any_element()
        } else {
            knob.with_animation(
                (id, flips),
                Animation::new(motion::FAST).with_easing(motion::ease_out_soft),
                move |knob, t| knob.left(at(if on { t } else { 1. - t })),
            )
            .into_any_element()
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
