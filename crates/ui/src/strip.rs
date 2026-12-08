//! Bandeau « En cours » (design-system.md, section 4 et planche « Bandeau »).
//!
//! Toujours présent, de 60 px : quand rien ne tourne, il confirme que le suivi
//! fonctionne, et rien ne bouge quand un jeu démarre. Pendant un jeu, il ne
//! montre que le jeu. Le temps de la session avance à la seconde à partir de
//! l'état en direct de l'agent, sans requête en base.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, Div, ElementId, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, div, px, relative,
};
use tdj_core::protocol::CurrentSession;

use crate::clock::clock_time;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::i18n::{I18n, Template, Text};
use crate::monogram::monogram;
use crate::name::{NameStyle, name_label};
use crate::theme::{Colors, motion, size, space, type_size};

/// Ce que le bandeau montre.
pub enum StripState<'a> {
    /// Pas encore de nouvelle de l'agent.
    Waiting,
    /// L'agent ne répond plus : plus personne ne mesure.
    Lost,
    Idle,
    Playing(&'a CurrentSession),
}

/// Le point « En cours » : trois battements d'opacité sur 6 s, puis fixe. Il
/// repart avec chaque session ; en mouvement réduit, il reste fixe.
fn live_dot(session_start: i64, colors: &Colors, reduce_motion: bool) -> impl IntoElement {
    let dot = div()
        .flex_none()
        .size(px(8.))
        .rounded_full()
        .bg(colors.accent);
    let id: ElementId = ("live-dot", session_start.unsigned_abs() as usize).into();
    if reduce_motion {
        return dot.into_any_element();
    }
    dot.with_animation(id, Animation::new(motion::PULSE_TOTAL), |dot, t| {
        dot.opacity(motion::pulse_opacity(t))
    })
    .into_any_element()
}

fn idle_dot(colors: &Colors) -> Div {
    div()
        .flex_none()
        .size(px(8.))
        .rounded_full()
        .bg(colors.data_bar)
}

fn small(text: impl Into<SharedString>, weight: FontWeight, color: gpui::Rgba) -> Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .font_weight(weight)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .text_color(color)
        .child(text.into())
}

/// `signals` : ce qui s'ajoute au repos (voir `banners`).
pub fn live_strip(
    state: StripState<'_>,
    signals: Vec<AnyElement>,
    env: &Env,
    i18n: &I18n,
    colors: &Colors,
) -> Stateful<Div> {
    let row = div()
        .max_w(size::CONTENT_MAX_WIDTH)
        .mx_auto()
        .px(size::PAGE_MARGIN)
        .h(size::LIVE_STRIP_HEIGHT)
        .flex()
        .items_center()
        .gap(space::S3);
    let (row, label) = match state {
        StripState::Waiting => (row, None),
        StripState::Lost => {
            let text = i18n.text(Text::LiveLost);
            let row = row.child(idle_dot(colors)).child(small(
                text.clone(),
                FontWeight::SEMIBOLD,
                colors.text_primary,
            ));
            (row, Some(text))
        }
        StripState::Idle => {
            let row = row
                .child(idle_dot(colors))
                .child(small(
                    i18n.text(Text::LiveIdleTitle),
                    FontWeight::SEMIBOLD,
                    colors.text_primary,
                ))
                .child(small(
                    i18n.text(Text::LiveIdleDetail),
                    FontWeight::NORMAL,
                    colors.text_secondary,
                ))
                .children(signals);
            (row, Some(i18n.text(Text::LiveIdleAria)))
        }
        StripState::Playing(current) => {
            let time = clock_time(current.session_started_at);
            let since = i18n.template(Template::LiveSince, &[("time", &time)]);
            let spoken = i18n.duration_spoken(std::time::Duration::from_millis(
                current.active_ms.max(0) as u64,
            ));
            let label = i18n.template(
                Template::LiveAria,
                &[
                    ("game", &current.name),
                    ("duration", &spoken),
                    ("time", &time),
                ],
            );
            let row = row
                .child(live_dot(
                    current.session_started_at,
                    colors,
                    env.reduce_motion,
                ))
                .child(small(
                    i18n.text(Text::LiveNow),
                    FontWeight::SEMIBOLD,
                    colors.accent_text,
                ))
                .child(monogram(&current.name, 28., colors))
                .child(
                    name_label(
                        "live-game",
                        &current.name,
                        &NameStyle {
                            size: type_size::LEAD,
                            weight: FontWeight::SEMIBOLD,
                            color: colors.text_primary,
                        },
                    )
                    .flex_initial(),
                )
                .child(duration(
                    "live-duration",
                    current.active_ms,
                    &DurationStyle {
                        size: type_size::LEAD,
                        weight: FontWeight::MEDIUM,
                        color: colors.text_primary,
                        unit_color: colors.text_secondary,
                        optical: false,
                    },
                    i18n,
                ))
                .child(small(since, FontWeight::NORMAL, colors.text_secondary));
            (row, Some(label))
        }
    };
    let strip = div()
        .id("live-strip")
        .flex_none()
        .border_b_1()
        .border_color(colors.border_subtle)
        .bg(colors.bg_surface);
    strip
        .when_some(label, |strip, label| {
            strip
                .role(Role::Status)
                .aria_label(SharedString::from(label))
        })
        .child(row)
}
