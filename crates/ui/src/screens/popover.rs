//! Popover de la zone de notification (T049, FR-014, planche « Zone de
//! notification ») : `temps-de-jeu --popover`, lancé par l'agent au clic sur
//! l'icône sous Windows et macOS. Le jeu en cours et sa durée, le temps du
//! jour, « Ouvrir Temps de Jeu » et « Quitter et arrêter le suivi ».
//!
//! Il se ferme quand il perd le focus, à Échap, et quand l'agent qui l'a
//! lancé ferme son entrée standard (second clic sur l'icône, agent arrêté).

use std::time::{Duration, Instant};

use gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, actions, div, px, relative,
};
use tdj_core::protocol::CurrentSession;

use crate::appearance::Appearance;
use crate::clock::Clock;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::feed::{Feed, FeedHandle, FeedNow, Loss};
use crate::focus::focus_ring;
use crate::i18n::{I18n, Text};
use crate::monogram::monogram;
use crate::name::{NameStyle, name_label};
use crate::strip::{idle_dot, live_dot, lost_dot, since};
use crate::text::small;
use crate::theme::{Colors, font, radius, size, space, type_size};

actions!(popover, [Dismiss]);

/// Largeur du popover, bord compris (planche : 312 px).
pub const WIDTH: Pixels = px(312.);

/// Ce que montre le bloc du haut, qui fixe la hauteur du popover : la fenêtre
/// ne se mesure pas sur son contenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// L'état du suivi, sur une ligne.
    Resting,
    /// Une session : « En cours », puis le jeu avec son monogramme.
    Playing,
}

impl Shape {
    pub fn of(now: &FeedNow) -> Shape {
        match now.live() {
            Some(live) if live.current.is_some() => Shape::Playing,
            _ => Shape::Resting,
        }
    }

    pub fn height(self) -> Pixels {
        match self {
            Shape::Resting => px(162.),
            Shape::Playing => px(222.),
        }
    }
}

/// Ce que font les deux lignes du bas. Sortis de l'écran : l'ouverture lance
/// un processus, l'arrêt parle à l'agent.
pub struct Actions {
    pub open_app: Box<dyn Fn()>,
    pub stop_tracking: Box<dyn Fn()>,
}

pub struct Popover {
    feed: Entity<Feed>,
    focus: FocusHandle,
    open_focus: FocusHandle,
    quit_focus: FocusHandle,
    actions: Actions,
    /// La fenêtre a eu le focus une fois : avant, perdre le focus ne veut
    /// rien dire (elle s'ouvre).
    was_active: bool,
    /// Ce que la fenêtre a la hauteur de montrer.
    shape: Shape,
}

impl Popover {
    /// `shape` : ce que la fenêtre, déjà ouverte, a la hauteur de montrer.
    pub fn new(
        actions: Actions,
        shape: Shape,
        window: &mut Window,
        cx: &mut Context<Popover>,
    ) -> Popover {
        let feed = cx.global::<FeedHandle>().0.clone();
        cx.observe(&feed, |_: &mut Popover, _, cx| cx.notify())
            .detach();
        cx.observe_window_activation(window, |popover, window, cx| {
            if window.is_window_active() {
                popover.was_active = true;
            } else if popover.was_active {
                cx.quit();
            }
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Popover {
            feed,
            focus,
            open_focus: cx.focus_handle().tab_stop(true),
            quit_focus: cx.focus_handle().tab_stop(true),
            actions,
            was_active: false,
            shape,
        }
    }

    pub fn bind_keys(cx: &mut App) {
        cx.bind_keys([gpui::KeyBinding::new("escape", Dismiss, None)]);
    }

    fn open(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Popover>) {
        (self.actions.open_app)();
        cx.quit();
    }

    fn stop(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Popover>) {
        (self.actions.stop_tracking)();
        cx.quit();
    }
}

impl Render for Popover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Popover>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let env = *cx.global::<Env>();
        let clock = cx.global::<Clock>();
        let i18n = cx.global::<I18n>();
        let now = self.feed.read(cx).now(Instant::now(), clock);
        // Une session commence ou finit popover ouvert, ou l'agent s'arrête :
        // la fenêtre suit, depuis son coin haut gauche.
        let shape = Shape::of(&now);
        if shape != self.shape {
            self.shape = shape;
            window.resize(gpui::size(WIDTH, shape.height()));
        }
        let today = today(&now, clock);
        div()
            .id("popover")
            .track_focus(&self.focus)
            .key_context("Popover")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.quit()))
            .on_action(cx.listener(|_, _: &crate::shell::FocusNext, window, cx| {
                window.focus_next(cx);
            }))
            .on_action(
                cx.listener(|_, _: &crate::shell::FocusPrevious, window, cx| {
                    window.focus_prev(cx);
                }),
            )
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(radius::LG)
            .bg(colors.bg_raised)
            .border_1()
            .border_color(colors.border_strong)
            .font_family(font::TEXT)
            .text_size(type_size::BODY)
            .line_height(relative(type_size::LINE_HEIGHT_TEXT))
            .text_color(colors.text_primary)
            .child(state(&now, clock, &env, i18n, &colors))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(space::S4)
                    .py(space::S3)
                    .border_t_1()
                    .border_color(colors.border_subtle)
                    .child(small(i18n.text(Text::HomeToday), colors.text_secondary))
                    .child(duration(
                        "popover-today",
                        today,
                        &DurationStyle::lead(&colors, FontWeight::NORMAL),
                        i18n,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .p(space::S1)
                    .border_t_1()
                    .border_color(colors.border_subtle)
                    .child(item(
                        "popover-open",
                        i18n.text(Text::TrayOpen),
                        &self.open_focus,
                        &colors,
                        cx.listener(Popover::open),
                    ))
                    .child(item(
                        "popover-quit",
                        i18n.text(Text::TrayQuit),
                        &self.quit_focus,
                        &colors,
                        cx.listener(Popover::stop),
                    )),
            )
    }
}

/// Le temps du jour : celui du dernier état, s'il est bien d'aujourd'hui.
fn today(now: &FeedNow, clock: &Clock) -> Duration {
    let ms = now
        .live()
        .filter(|live| live.on == Some(clock.now().date()))
        .map_or(0, |live| live.today_active_ms);
    Duration::from_millis(ms.max(0).unsigned_abs())
}

/// Le bloc du haut : la session en cours, sinon l'état du suivi.
fn state(now: &FeedNow, clock: &Clock, env: &Env, i18n: &I18n, colors: &Colors) -> Div {
    let block = || div().flex().flex_col().p(space::S4).gap(space::S3);
    let resting = |dot: Div, title: Text, detail: Text| {
        block().child(
            div()
                .flex()
                .items_center()
                .gap(space::S2)
                .child(dot)
                .child(line(
                    i18n.text(title),
                    FontWeight::SEMIBOLD,
                    colors.text_primary,
                ))
                .child(line(
                    i18n.text(detail),
                    FontWeight::NORMAL,
                    colors.text_secondary,
                )),
        )
    };
    // Sans liaison avec l'agent, le titre seul : le détail ne tient pas
    // sur la ligne, et la fenêtre, qui ne grandit que vers le bas, sortirait
    // de l'écran au-dessus d'une barre des tâches.
    let unlinked = |dot: Div, title: Text| {
        block().child(
            div()
                .flex()
                .items_center()
                .gap(space::S2)
                .child(dot)
                .child(line(
                    i18n.text(title),
                    FontWeight::SEMIBOLD,
                    colors.text_primary,
                )),
        )
    };
    match now {
        FeedNow::Live(live) => match &live.current {
            Some(current) => playing(block(), current, clock, env, i18n, colors),
            None => resting(idle_dot(colors), Text::LiveIdleTitle, Text::LiveIdleDetail),
        },
        FeedNow::Lost {
            loss: Loss::ProtocolMismatch,
            ..
        } => unlinked(idle_dot(colors), Text::LiveIdleTitle),
        FeedNow::Lost { .. } => unlinked(lost_dot(colors), Text::LiveLostTitle),
        FeedNow::Waiting => resting(idle_dot(colors), Text::LiveIdleTitle, Text::LiveIdleDetail),
    }
}

fn playing(
    block: Div,
    current: &CurrentSession,
    clock: &Clock,
    env: &Env,
    i18n: &I18n,
    colors: &Colors,
) -> Div {
    let active = Duration::from_millis(current.active_ms.max(0).unsigned_abs());
    let since = clock
        .local(current.session_started_at)
        .map(|started| since(started, clock.now(), i18n))
        .unwrap_or_default();
    let name = NameStyle {
        size: type_size::LEAD,
        weight: FontWeight::SEMIBOLD,
        color: colors.text_primary,
    };
    block
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::S2)
                .child(live_dot(
                    current.session_started_at,
                    colors,
                    env.reduce_motion,
                ))
                .child(line(
                    i18n.text(Text::LiveNow),
                    FontWeight::SEMIBOLD,
                    colors.accent_text,
                )),
        )
        .child(
            div()
                .flex()
                .items_start()
                .gap(space::S3)
                .child(monogram(&current.name, 32., colors))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(name_label("popover-game", &current.name, name, None))
                        .child(small(since, colors.text_secondary)),
                )
                .child(div().flex_none().pt(px(2.)).child(duration(
                    "popover-session",
                    active,
                    &DurationStyle {
                        size: type_size::TITLE,
                        ..DurationStyle::lead(colors, FontWeight::MEDIUM)
                    },
                    i18n,
                ))),
        )
}

/// Un texte d'une ligne, jamais coupé.
fn line(text: impl Into<SharedString>, weight: FontWeight, color: gpui::Rgba) -> Div {
    small(text, color)
        .flex_none()
        .whitespace_nowrap()
        .font_weight(weight)
}

/// Une ligne d'action, comme une entrée de menu : 32 px de haut, fond au
/// survol, anneau au clavier.
fn item(
    id: &'static str,
    label: String,
    focus: &FocusHandle,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let ring = focus_ring(colors, colors.bg_raised);
    let hover = colors.bg_hover;
    let label = SharedString::from(label);
    div()
        .id(id)
        .track_focus(focus)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .h(size::CONTROL_HEIGHT)
        .px(space::S3)
        .rounded(radius::MD)
        .cursor_pointer()
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::MEDIUM)
        .line_height(relative(1.))
        .text_color(colors.text_primary)
        .whitespace_nowrap()
        .hover(move |style| style.bg(hover))
        .focus_visible(move |style| style.shadow(ring))
        .on_click(on_click)
        .child(label)
}
