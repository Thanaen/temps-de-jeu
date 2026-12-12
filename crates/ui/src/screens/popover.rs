//! Popover de la zone de notification (T049, FR-014, planche « Zone de
//! notification ») : `temps-de-jeu --popover`, lancé par l'agent au clic sur
//! l'icône sous Windows et macOS. Le jeu en cours et sa durée, le temps du
//! jour, « Ouvrir Temps de Jeu » et « Quitter et arrêter le suivi ».
//!
//! Il se ferme quand il perd le focus, à Échap, après une action, et quand
//! l'agent qui l'a lancé ferme son entrée standard (second clic sur l'icône,
//! agent arrêté).
//!
//! La fenêtre a la hauteur du panneau dans l'état que l'agent voit au clic
//! (en jeu ou non), et le panneau la remplit : sous Windows, un fond
//! « transparent » reste teinté, et une marge vide se voyait. Une session qui
//! commence popover ouvert agrandit la fenêtre, côté opposé à l'icône ; une
//! qui finit laisse le panneau plus haut que son contenu.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, actions, div, px, relative,
};
use tdj_core::protocol::CurrentSession;

use crate::appearance::Appearance;
use crate::clock::Clock;
use crate::cover::Covers;
use crate::data::Database;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::feed::{Feed, FeedHandle, FeedNow, Loss};
use crate::focus::focus_ring;
use crate::i18n::{I18n, Text};
use crate::name::{NameStyle, name_label};
use crate::strip::{SessionText, idle_dot, line, live_dot, lost_dot};
use crate::text::small;
use crate::theme::{Colors, font, radius, size, space, type_size};

actions!(popover, [Dismiss]);

/// Interligne du nom du jeu en cours, celui de la planche : la ligne
/// « depuis » suit le nom de près.
const NAME_LINE_HEIGHT: f32 = 1.25;

/// Taille de la fenêtre : la largeur de la planche, et la hauteur du panneau
/// mesurée sur le rendu, en jeu (la planche fait 227 px à l'arrondi des
/// interlignes près) et au repos (aucun jeu, agent injoignable ou d'une autre
/// version : une ligne).
pub const WIDTH: Pixels = px(312.);
pub const HEIGHT_PLAYING: Pixels = px(228.);
pub const HEIGHT_RESTING: Pixels = px(168.);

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
    /// Hauteur de la fenêtre.
    height: Pixels,
    /// Le popover est au-dessus de l'icône : la fenêtre grandit vers le
    /// haut.
    above: bool,
    /// Le temps du jour écrit en base, lu quand l'état en direct ne le donne
    /// pas : agent injoignable, ou dernier état d'un autre jour.
    stored: Option<Duration>,
}

impl Popover {
    pub fn new(
        actions: Actions,
        height: Pixels,
        above: bool,
        window: &mut Window,
        cx: &mut Context<Popover>,
    ) -> Popover {
        let feed = cx.global::<FeedHandle>().0.clone();
        cx.observe_in(&feed, window, |popover: &mut Popover, _, window, cx| {
            popover.read_stored(cx);
            popover.fit(window, cx);
            cx.notify();
        })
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
            height,
            above,
            stored: None,
        }
    }

    pub fn bind_keys(cx: &mut App) {
        cx.bind_keys([gpui::KeyBinding::new("escape", Dismiss, None)]);
    }

    /// Relit le temps du jour en base quand l'état en direct ne le donne
    /// pas, une fois par état reçu.
    fn read_stored(&mut self, cx: &mut Context<Popover>) {
        let clock = cx.global::<Clock>();
        let now = self.feed.read(cx).now(Instant::now(), clock);
        let today = clock.now();
        self.stored = None;
        if matches!(now, FeedNow::Waiting) || live_today(&now, clock).is_some() {
            return;
        }
        let first_weekday = cx.global::<Env>().first_weekday;
        self.stored = cx
            .global::<Database>()
            .read(|store| store.week_stats(today, first_weekday))
            .map(|stats| {
                let day = stats.days.iter().find(|day| day.date == stats.today);
                day.map_or(Duration::ZERO, |day| day.active)
            });
    }

    /// Une session a commencé alors que la fenêtre a la hauteur du repos :
    /// elle prend celle du panneau en jeu, qui sinon couperait les actions.
    fn fit(&mut self, window: &mut Window, cx: &mut Context<Popover>) {
        let now = self.feed.read(cx).now(Instant::now(), cx.global::<Clock>());
        let playing = matches!(&now, FeedNow::Live(live) if live.current.is_some());
        if !playing || self.height >= HEIGHT_PLAYING {
            return;
        }
        let extra = HEIGHT_PLAYING - self.height;
        self.height = HEIGHT_PLAYING;
        grow(window, extra, self.above);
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Popover>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let env = *cx.global::<Env>();
        let clock = cx.global::<Clock>();
        let i18n = cx.global::<I18n>();
        let now = self.feed.read(cx).now(Instant::now(), clock);
        let today = today(&now, self.stored, clock, i18n, &colors);
        let panel = div()
            .flex_1()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(radius::LG)
            .bg(colors.bg_raised)
            .border_1()
            .border_color(colors.border_strong)
            .child(state(
                &now,
                clock,
                &env,
                i18n,
                &colors,
                cx.global::<Covers>(),
            ))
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
                    .children(today),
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
            );
        let root = div()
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
            .font_family(font::TEXT)
            .text_size(type_size::BODY)
            .line_height(relative(type_size::LINE_HEIGHT_TEXT))
            .text_color(colors.text_primary);
        root.child(panel)
    }
}

/// Le temps du jour : celui du dernier état s'il est d'aujourd'hui, sinon
/// celui de la base (`stored`) ; sans l'un ni l'autre, il n'est pas connu :
/// ni zéro, qui dirait « rien joué » (DESIGN.md, règle 14), ni rien du tout
/// tant que l'agent n'a pas répondu.
fn today(
    now: &FeedNow,
    stored: Option<Duration>,
    clock: &Clock,
    i18n: &I18n,
    colors: &Colors,
) -> Option<AnyElement> {
    let style = DurationStyle::lead(colors, FontWeight::NORMAL);
    match (live_today(now, clock).or(stored), now) {
        (Some(today), _) => Some(duration("popover-today", today, &style, i18n).into_any_element()),
        (None, FeedNow::Waiting) => None,
        (None, _) => Some(
            small(i18n.text(Text::PopoverTodayUnknown), colors.text_secondary).into_any_element(),
        ),
    }
}

/// Le temps du jour selon l'agent, s'il parle bien d'aujourd'hui.
fn live_today(now: &FeedNow, clock: &Clock) -> Option<Duration> {
    now.live()
        .filter(|live| live.on == Some(clock.now().date()))
        .map(|live| Duration::from_millis(live.today_active_ms.max(0).unsigned_abs()))
}

/// Le bloc du haut : la session en cours, sinon l'état du suivi, avec ce
/// qu'en lit un lecteur d'écran.
fn state(
    now: &FeedNow,
    clock: &Clock,
    env: &Env,
    i18n: &I18n,
    colors: &Colors,
    covers: &Covers,
) -> Stateful<Div> {
    let block = || div().flex().flex_col().p(space::S4).gap(space::S3);
    let resting = |dot: Div, title: Text, detail: Text, aria: Text| {
        let row = div()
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
            ));
        (block().child(row), Some(i18n.text(aria)))
    };
    let (block, aria) = match now {
        FeedNow::Live(live) => match &live.current {
            Some(current) => playing(block(), current, clock, env, i18n, colors, covers),
            None => resting(
                idle_dot(colors),
                Text::LiveIdleTitle,
                Text::LiveIdleDetail,
                Text::LiveIdleAria,
            ),
        },
        FeedNow::Lost {
            loss: Loss::ProtocolMismatch,
            ..
        } => resting(
            idle_dot(colors),
            Text::LiveIdleTitle,
            Text::PopoverMismatchDetail,
            Text::LiveMismatchAria,
        ),
        FeedNow::Lost {
            loss: Loss::AgentGone,
            ..
        } => resting(
            lost_dot(colors),
            Text::LiveLostTitle,
            Text::PopoverLostDetail,
            Text::LiveLostAria,
        ),
        // Une ligne vide de la hauteur d'un texte, le temps que l'agent
        // réponde : quelques millisecondes.
        FeedNow::Waiting => (
            block().child(div().h(type_size::SMALL * type_size::LINE_HEIGHT_TEXT)),
            None,
        ),
    };
    let block = block.flex_1().id("popover-state");
    match aria {
        Some(aria) => block
            .role(Role::Status)
            .aria_label(SharedString::from(aria)),
        None => block,
    }
}

fn playing(
    block: Div,
    current: &CurrentSession,
    clock: &Clock,
    env: &Env,
    i18n: &I18n,
    colors: &Colors,
    covers: &Covers,
) -> (Div, Option<String>) {
    let SessionText {
        active,
        since,
        aria,
    } = SessionText::of(current, clock, i18n);
    let name = NameStyle {
        size: type_size::LEAD,
        weight: FontWeight::SEMIBOLD,
        color: colors.text_primary,
        line_height: NAME_LINE_HEIGHT,
    };
    let block = block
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
                .child(covers.visual(current.game_id, &current.name, 32., colors))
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
        );
    (block, Some(aria))
}

/// Agrandit la fenêtre de `extra`. GPUI ne l'agrandit que vers le bas, depuis
/// son coin haut gauche : au-dessus de l'icône, sous Windows, elle grandit
/// vers le haut pour rester collée à la barre des tâches.
fn grow(window: &mut Window, extra: Pixels, above: bool) {
    #[cfg(windows)]
    if above && let Some(hwnd) = hwnd(window) {
        let physical = (extra / px(1.) * window.scale_factor()).round() as i32;
        match tdj_platform::windows::grow_upward(hwnd, physical) {
            Ok(()) => return,
            Err(e) => eprintln!("temps-de-jeu : agrandissement du popover : {e}"),
        }
    }
    let _ = above;
    let bounds = window.bounds();
    window.resize(gpui::size(bounds.size.width, bounds.size.height + extra));
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    // `Window` a aussi une méthode `window_handle` à lui, qui passerait
    // devant celle du trait.
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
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
