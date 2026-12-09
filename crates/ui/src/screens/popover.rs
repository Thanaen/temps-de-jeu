//! Popover de la zone de notification (T049, FR-014, planche « Zone de
//! notification ») : `temps-de-jeu --popover`, lancé par l'agent au clic sur
//! l'icône sous Windows et macOS. Le jeu en cours et sa durée, le temps du
//! jour, « Ouvrir Temps de Jeu » et « Quitter et arrêter le suivi ».
//!
//! Il se ferme quand il perd le focus, à Échap, et quand l'agent qui l'a
//! lancé ferme son entrée standard (second clic sur l'icône, agent arrêté).

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, actions, div, px, relative,
};
use tdj_core::protocol::CurrentSession;

use crate::appearance::Appearance;
use crate::clock::Clock;
use crate::data::Database;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::feed::{Feed, FeedHandle, FeedNow, Loss};
use crate::focus::focus_ring;
use crate::i18n::{I18n, Template, Text};
use crate::monogram::monogram;
use crate::name::{NameStyle, name_label};
use crate::strip::{idle_dot, live_dot, lost_dot, since};
use crate::text::small;
use crate::theme::{Colors, font, radius, size, space, type_size};

actions!(popover, [Dismiss]);

/// Interligne du nom du jeu en cours, celui de la planche : la ligne
/// « depuis » suit le nom de près.
const NAME_LINE_HEIGHT: f32 = 1.25;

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
    /// `None` tant que l'agent n'a rien dit : la forme reste celle que
    /// l'agent a donnée au lancement.
    pub fn of(now: &FeedNow) -> Option<Shape> {
        match now {
            FeedNow::Waiting => None,
            FeedNow::Live(live) if live.current.is_some() => Some(Shape::Playing),
            FeedNow::Live(_) | FeedNow::Lost { .. } => Some(Shape::Resting),
        }
    }

    /// Hauteurs mesurées sur le rendu, bords compris : la planche fait
    /// 227 px en jeu, à l'arrondi des interlignes près.
    pub fn height(self) -> Pixels {
        match self {
            Shape::Resting => px(168.),
            Shape::Playing => px(228.),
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
    /// Le popover est au-dessus de l'icône : grandir le ferait passer sous
    /// la barre des tâches.
    above: bool,
    /// L'agent a donné un premier état.
    heard: bool,
}

impl Popover {
    /// `shape` : ce que la fenêtre, déjà ouverte, a la hauteur de montrer ;
    /// `above` : elle est au-dessus de l'icône.
    pub fn new(
        actions: Actions,
        shape: Shape,
        above: bool,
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
            above,
            heard: false,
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
        let now = self.feed.read(cx).now(Instant::now(), cx.global::<Clock>());
        // Une session commence ou finit popover ouvert, ou l'agent s'arrête :
        // la fenêtre suit, depuis son coin haut gauche. Au-dessus de l'icône,
        // elle passerait sous la barre des tâches ou laisserait un vide : elle
        // se ferme, un nouveau clic la rouvre à la bonne taille. Sauf au
        // premier état reçu, que le popover doit montrer : l'agent a donné
        // la forme au lancement, un écart y est rare (une session finie entre
        // le clic et la réponse, une version d'agent différente).
        if let Some(shape) = Shape::of(&now) {
            let first = !std::mem::replace(&mut self.heard, true);
            if shape != self.shape {
                if self.above && !first {
                    cx.quit();
                } else {
                    self.shape = shape;
                    window.resize(gpui::size(WIDTH, shape.height()));
                }
            }
        }
        let stored = matches!(now, FeedNow::Lost { .. })
            .then(|| stored_today(cx))
            .flatten();
        let i18n = cx.global::<I18n>();
        let clock = cx.global::<Clock>();
        let today = today(&now, stored, clock, i18n, &colors);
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
            )
    }
}

/// Le temps du jour écrit en base, comme l'accueil le compte sans l'agent.
fn stored_today(cx: &App) -> Option<Duration> {
    let now = cx.global::<Clock>().now();
    let first_weekday = cx.global::<Env>().first_weekday;
    let stats = cx
        .global::<Database>()
        .read(|store| store.week_stats(now, first_weekday))?;
    let today = stats.days.iter().find(|day| day.date == stats.today);
    Some(today.map_or(Duration::ZERO, |day| day.active))
}

/// Le temps du jour, celui du dernier état s'il est d'aujourd'hui. Sans
/// liaison avec l'agent, celui de la base (`stored`) ; sans base, il n'est
/// pas connu : ni zéro, qui dirait « rien joué » (DESIGN.md, règle 14), ni
/// rien du tout tant que l'agent n'a pas répondu.
fn today(
    now: &FeedNow,
    stored: Option<Duration>,
    clock: &Clock,
    i18n: &I18n,
    colors: &Colors,
) -> Option<AnyElement> {
    let style = DurationStyle::lead(colors, FontWeight::NORMAL);
    match now {
        FeedNow::Live(live) => {
            let ms = if live.on == Some(clock.now().date()) {
                live.today_active_ms
            } else {
                0
            };
            let today = Duration::from_millis(ms.max(0).unsigned_abs());
            Some(duration("popover-today", today, &style, i18n).into_any_element())
        }
        FeedNow::Lost { .. } if let Some(stored) = stored => {
            Some(duration("popover-today", stored, &style, i18n).into_any_element())
        }
        FeedNow::Lost { .. } => Some(
            small(i18n.text(Text::PopoverTodayUnknown), colors.text_secondary).into_any_element(),
        ),
        FeedNow::Waiting => None,
    }
}

/// Le bloc du haut : la session en cours, sinon l'état du suivi, avec ce
/// qu'en lit un lecteur d'écran.
fn state(now: &FeedNow, clock: &Clock, env: &Env, i18n: &I18n, colors: &Colors) -> Stateful<Div> {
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
            Some(current) => playing(block(), current, clock, env, i18n, colors),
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
        FeedNow::Lost { .. } => resting(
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
    let block = block.id("popover-state");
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
) -> (Div, Option<String>) {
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
        );
    (block, Some(aria))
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
