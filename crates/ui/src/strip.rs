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
    Styled as _, div, px,
};
use jiff::civil::DateTime;
use std::time::Duration;
use tdj_core::protocol::CurrentSession;

use crate::clock::Clock;
use crate::cover::Covers;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::feed::{FeedNow, Loss};
use crate::i18n::{I18n, Template, Text};
use crate::name::{NameStyle, name_label};
use crate::text::small;
use crate::theme::{Colors, motion, size, space, type_size};
use crate::tooltip::{BoundsCell, measure};

/// Le point « En cours » : trois battements d'opacité sur 6 s, puis fixe. Il
/// repart avec chaque session ; en mouvement réduit, il reste fixe.
pub(crate) fn live_dot(
    session_start: i64,
    colors: &Colors,
    reduce_motion: bool,
) -> impl IntoElement {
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

/// Le suivi est actif, sans jeu : un point plein.
pub(crate) fn idle_dot(colors: &Colors) -> Div {
    div()
        .flex_none()
        .size(px(8.))
        .rounded_full()
        .bg(colors.data_bar)
}

/// Le suivi est à l'arrêt : un point creux, pour que la forme dise la
/// différence avant la couleur (DESIGN.md, règles 8 et 9).
pub(crate) fn lost_dot(colors: &Colors) -> Div {
    div()
        .flex_none()
        .size(px(8.))
        .rounded_full()
        .border(px(1.5))
        .border_color(colors.data_bar)
}

/// Un texte du bandeau : sur une ligne, jamais coupé.
pub(crate) fn line(text: impl Into<SharedString>, weight: FontWeight, color: gpui::Rgba) -> Div {
    small(text, color)
        .flex_none()
        .whitespace_nowrap()
        .font_weight(weight)
}

/// « depuis 20:12 » pour une session d'aujourd'hui, « depuis le 13 oct.,
/// 10:16 » pour une session commencée un autre jour.
fn since(started: DateTime, today: DateTime, i18n: &I18n) -> String {
    let time = i18n.clock_time(started);
    if started.date() == today.date() {
        i18n.template(Template::LiveSince { time: &time })
    } else {
        let date = i18n.date_short(started.date());
        i18n.template(Template::LiveSinceDate {
            date: &date,
            time: &time,
        })
    }
}

/// Ce qui s'écrit d'une session en cours, dans le bandeau comme dans le
/// popover de la zone de notification.
pub(crate) struct SessionText {
    pub active: Duration,
    /// « depuis 20:12 ».
    pub since: String,
    /// Ce que lit un lecteur d'écran.
    pub aria: String,
}

impl SessionText {
    pub fn of(current: &CurrentSession, clock: &Clock, i18n: &I18n) -> SessionText {
        let active = Duration::from_millis(current.active_ms.max(0).unsigned_abs());
        let since = clock
            .local(current.session_started_at)
            .map(|started| since(started, clock.now(), i18n))
            .unwrap_or_default();
        let spoken = i18n.duration_spoken(active);
        let aria = i18n.template(Template::LiveAria {
            game: &current.name,
            duration: &spoken,
            since: &since,
        });
        SessionText {
            active,
            since,
            aria,
        }
    }
}

/// Le titre et le détail d'un bandeau sans jeu, avec le texte que lit un
/// lecteur d'écran.
struct Resting {
    dot: Div,
    detail: Text,
    aria: Text,
}

/// `signals` : ce qui s'ajoute au repos (voir `banners`).
pub fn live_strip(
    now: &FeedNow,
    signals: Vec<AnyElement>,
    clock: &Clock,
    env: &Env,
    i18n: &I18n,
    colors: &Colors,
    covers: &Covers,
) -> Stateful<Div> {
    let below = BoundsCell::default();
    let row = div()
        .max_w(size::CONTENT_MAX_WIDTH)
        .mx_auto()
        .px(size::PAGE_MARGIN)
        .h(size::LIVE_STRIP_HEIGHT)
        .flex()
        .items_center()
        .gap(space::S3);
    let (row, label) = match now {
        FeedNow::Waiting => (row, None),
        FeedNow::Lost {
            loss: Loss::AgentGone,
            ..
        } => resting(
            row,
            Text::LiveLostTitle,
            Resting {
                dot: lost_dot(colors),
                detail: Text::LiveLostDetail,
                aria: Text::LiveLostAria,
            },
            Vec::new(),
            (i18n, colors),
        ),
        FeedNow::Lost {
            loss: Loss::ProtocolMismatch,
            ..
        } => resting(
            row,
            Text::LiveIdleTitle,
            Resting {
                dot: idle_dot(colors),
                detail: Text::LiveMismatchDetail,
                aria: Text::LiveMismatchAria,
            },
            Vec::new(),
            (i18n, colors),
        ),
        FeedNow::Live(live) => match &live.current {
            None => resting(
                row,
                Text::LiveIdleTitle,
                Resting {
                    dot: idle_dot(colors),
                    detail: Text::LiveIdleDetail,
                    aria: Text::LiveIdleAria,
                },
                signals,
                (i18n, colors),
            ),
            Some(current) => playing(row, current, clock, env, (i18n, colors, covers), &below),
        },
    };
    let strip = div()
        .id("live-strip")
        .relative()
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
        .child(measure(&below))
}

fn resting(
    row: Div,
    title: Text,
    state: Resting,
    signals: Vec<AnyElement>,
    (i18n, colors): (&I18n, &Colors),
) -> (Div, Option<String>) {
    let row = row
        .child(state.dot)
        .child(line(
            i18n.text(title),
            FontWeight::SEMIBOLD,
            colors.text_primary,
        ))
        .child(line(
            i18n.text(state.detail),
            FontWeight::NORMAL,
            colors.text_secondary,
        ))
        .children(signals);
    (row, Some(i18n.text(state.aria)))
}

fn playing(
    row: Div,
    current: &CurrentSession,
    clock: &Clock,
    env: &Env,
    (i18n, colors, covers): (&I18n, &Colors, &Covers),
    below: &BoundsCell,
) -> (Div, Option<String>) {
    let SessionText {
        active,
        since,
        aria: label,
    } = SessionText::of(current, clock, i18n);
    let name = NameStyle {
        size: type_size::LEAD,
        weight: FontWeight::SEMIBOLD,
        color: colors.text_primary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    };
    let row = row
        .child(live_dot(
            current.session_started_at,
            colors,
            env.reduce_motion,
        ))
        .child(line(
            i18n.text(Text::LiveNow),
            FontWeight::SEMIBOLD,
            colors.accent_text,
        ))
        .child(covers.visual(current.game_id, &current.name, 28., colors))
        .child(name_label("live-game", &current.name, name, Some(below.clone())).flex_initial())
        .child(duration(
            "live-duration",
            active,
            &DurationStyle::lead(colors, FontWeight::MEDIUM),
            i18n,
        ))
        .child(line(since, FontWeight::NORMAL, colors.text_secondary));
    (row, Some(label))
}
