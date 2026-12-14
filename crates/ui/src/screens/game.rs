//! Fiche d'un jeu (T054, FR-011) : son temps de jeu, ses sessions, sa
//! session moyenne, le temps où il est resté ouvert et celui d'avant le
//! suivi, puis son évolution par semaine ou par jour et la liste de ses
//! sessions.
//!
//! On y arrive depuis l'onglet Jeux, qui reste l'onglet actif ; le lien
//! « Jeux » y ramène, la recherche intacte. La fiche est relue à
//! `data_changed` ; le temps de la session en cours avance avec l'état en
//! direct, sans requête ([`SheetView`]). « Aujourd'hui » et la semaine en
//! cours changent à minuit : l'écran se réveille chaque minute et se
//! redessine quand le jour a changé.

mod model;
#[cfg(test)]
mod tests;

use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Task, Window, div, px, relative,
};
use jiff::civil::Date;
use tdj_core::model::GameId;
use tdj_store::{GameDetail, GameSession};

use crate::appearance::Appearance;
use crate::chart::{Chart, Period, bar_chart};
use crate::clock::{Clock, until_next_minute};
use crate::cover::Covers;
use crate::data::Database;
use crate::duration::{DurationStyle, approximate, baseline_offset, duration, numeral};
use crate::env::Env;
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::link::{back_link, expander};
use crate::scroll::ScrollArea;
use crate::segmented::{Segment, segmented};
use crate::tab::{Screen, Tab};
use crate::text::{exposed, label, notice};
use crate::theme::{Colors, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

use model::{
    Expand, SESSION_PAGE, SHOWN_SESSIONS, SheetView, day_columns, expand, meta, session_day,
    session_day_spoken, week_columns,
};

/// Le regroupement du graphique de la fiche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grouping {
    Days,
    Weeks,
}

/// Côté du visuel du jeu : la plus grande jaquette affichée.
const COVER: f32 = 96.;
// L'agent enregistre les jaquettes au double de cette largeur, pas plus.
const _: () = assert!(COVER as u32 * 2 <= tdj_store::COVER_SAVED_WIDTH);

/// Place du bouton « … » d'une session, réservée (DESIGN.md, règle 1).
const MORE_WIDTH: gpui::Pixels = px(32.);

struct Loaded {
    version: u64,
    detail: GameDetail,
}

pub struct GameSheet {
    feed: Entity<Feed>,
    /// Le jeu montré ; `None` quand la fiche est fermée : elle ne relit
    /// plus rien.
    game: Option<GameId>,
    /// L'onglet d'où la fiche a été ouverte : le lien de retour y ramène.
    back: Tab,
    loaded: Option<Loaded>,
    /// Par semaine d'abord : c'est l'évolution dans le temps que la fiche
    /// raconte (FR-011).
    period: Grouping,
    /// Sessions montrées : 5, puis par pages de 50.
    shown: usize,
    scroll: ScrollArea,
    back_focus: FocusHandle,
    group_focus: [FocusHandle; 2],
    expander_focus: FocusHandle,
    /// Le jour du dernier dessin.
    today: Date,
    _minute: Task<()>,
}

/// Le lien « Jeux », ou un jeu disparu : la coquille ouvre l'écran dit.
impl EventEmitter<Screen> for GameSheet {}

impl GameSheet {
    pub fn new(feed: Entity<Feed>, cx: &mut Context<GameSheet>) -> GameSheet {
        cx.observe(&feed, |sheet, _, cx| {
            if sheet.game.is_some() {
                sheet.refresh(cx);
                cx.notify();
            }
        })
        .detach();
        GameSheet {
            feed,
            game: None,
            back: Tab::Games,
            loaded: None,
            period: Grouping::Weeks,
            shown: SHOWN_SESSIONS,
            scroll: ScrollArea::new("screen-game"),
            back_focus: cx.focus_handle().tab_stop(true),
            group_focus: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
            expander_focus: cx.focus_handle().tab_stop(true),
            today: cx.global::<Clock>().now().date(),
            _minute: cx.spawn(async move |sheet, cx| {
                loop {
                    let wait = cx.update(|cx| until_next_minute(cx.global::<Clock>().now()));
                    cx.background_executor().timer(wait).await;
                    let alive = sheet.update(cx, |sheet, cx| {
                        if sheet.game.is_some() && cx.global::<Clock>().now().date() != sheet.today
                        {
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }),
        }
    }

    /// Ouvre la fiche de `game`, en haut, par semaine, la liste repliée.
    pub fn show(&mut self, game: GameId, back: Tab, cx: &mut Context<GameSheet>) {
        self.loaded = None;
        self.back = back;
        self.period = Grouping::Weeks;
        self.shown = SHOWN_SESSIONS;
        self.game = Some(game);
        self.scroll.scroll_to_top();
        self.refresh(cx);
    }

    /// La fiche n'est plus à l'écran : elle cesse de suivre la base.
    pub fn close(&mut self) {
        self.game = None;
    }

    /// Le lien de retour : le premier arrêt de tabulation de la fiche.
    pub fn back_focus(&self) -> &FocusHandle {
        &self.back_focus
    }

    #[cfg(test)]
    pub(crate) fn detail_for_test(&self) -> Option<&GameDetail> {
        self.loaded.as_ref().map(|l| &l.detail)
    }

    /// Relit la fiche si les données ont changé. Un jeu effacé ou fusionné
    /// pendant qu'on le regarde renvoie à l'onglet Jeux ; une base absente
    /// ou illisible laisse ce qu'on avait.
    fn refresh(&mut self, cx: &mut Context<GameSheet>) {
        let Some(game) = self.game else {
            return;
        };
        let version = self.feed.read(cx).data_version();
        if self
            .loaded
            .as_ref()
            .is_some_and(|l| l.version == version && l.detail.id == game)
        {
            return;
        }
        match cx
            .global::<Database>()
            .read(|store| store.game_detail(game))
        {
            Some(Some(detail)) => {
                self.loaded = Some(Loaded { version, detail });
                cx.notify();
            }
            Some(None) => {
                self.loaded = None;
                cx.emit(Screen::Tab(self.back));
            }
            None => {}
        }
    }

    fn header(
        &self,
        view: &SheetView<'_>,
        i18n: &I18n,
        colors: &Colors,
        covers: &Covers,
        degraded: bool,
    ) -> Div {
        let detail = view.detail;
        let name = exposed("game-name", detail.name.clone())
            .role(Role::Heading)
            .text_size(type_size::H1)
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(relative(1.3))
            .text_color(colors.text_primary);
        let title = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S1)
            .child(name)
            .child(dots(meta(view, self.today, i18n), colors));
        let mut column = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S5)
            .child(title)
            .child(stats(view, i18n, colors, degraded));
        // La colonne passe sous le visuel quand elle n'a plus 420 px.
        let style = column.style();
        style.flex_grow = Some(1.);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(420.).into());
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(space::S6)
            .child(covers.visual(detail.id, &detail.name, COVER, colors))
            .child(column)
    }

    fn chart_block(
        &self,
        view: &SheetView<'_>,
        i18n: &I18n,
        colors: &Colors,
        cx: &Context<GameSheet>,
    ) -> Div {
        let first_weekday = cx.global::<Env>().first_weekday;
        let (title, columns) = match self.period {
            Grouping::Weeks => (
                Text::GameChartWeeks,
                week_columns(view, self.today, first_weekday, i18n),
            ),
            Grouping::Days => (
                Text::GameChartDays,
                day_columns(view, self.today, first_weekday, i18n),
            ),
        };
        let segments = [
            (Grouping::Days, Text::GameGroupDays),
            (Grouping::Weeks, Text::GameGroupWeeks),
        ]
        .into_iter()
        .zip(&self.group_focus)
        .map(|((value, text), focus)| Segment {
            value,
            label: i18n.text(text),
            focus,
        })
        .collect();
        let sheet = cx.entity().downgrade();
        let switch = segmented(
            "game-grouping",
            i18n.text(Text::GameGroupLabel),
            segments,
            self.period,
            colors,
            move |period, _, cx| {
                sheet
                    .update(cx, |sheet, cx| {
                        if sheet.period != period {
                            sheet.period = period;
                            cx.notify();
                        }
                    })
                    .ok();
            },
        );
        let title = i18n.text(title);
        let mut column = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S4)
            .child(title_row(
                label("game-chart-title", title.clone(), colors).into_any_element(),
                Some(switch.into_any_element()),
            ))
            .child(bar_chart(
                &Chart {
                    id: "game-chart",
                    title: title.clone(),
                    period: match self.period {
                        Grouping::Days => Period::Day,
                        Grouping::Weeks => Period::Week,
                    },
                    columns: &columns,
                    bar_max_width: size::CHART_BAR_MAX_WIDTH_HISTORY,
                    select: None,
                },
                i18n,
                colors,
            ));
        let style = column.style();
        style.flex_grow = Some(1.2);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(360.).into());
        column
    }

    fn sessions_block(
        &self,
        view: &SheetView<'_>,
        i18n: &I18n,
        colors: &Colors,
        cx: &Context<GameSheet>,
    ) -> Div {
        let sessions = &view.detail.sessions;
        let shown = self.shown.min(sessions.len());
        let button = expand(sessions.len(), shown);
        let rows = sessions[..shown]
            .iter()
            .enumerate()
            .map(|(index, session)| {
                session_row(
                    index,
                    session,
                    view.session_active(index),
                    view.is_ongoing(index),
                    self.today,
                    i18n,
                    colors,
                )
            });
        let list = div()
            .id("game-sessions")
            .role(Role::List)
            .aria_label(SharedString::from(i18n.text(Text::GameSessions)))
            .flex()
            .flex_col()
            .children(rows);
        let mut column = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S4)
            .child(title_row(
                label("game-sessions-title", i18n.text(Text::GameSessions), colors)
                    .into_any_element(),
                None,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(list)
                    .children(button.map(|button| {
                        let text = match button {
                            Expand::All(total) => {
                                i18n.count(Counted::GameAllSessions, total as u64)
                            }
                            Expand::More(more) => {
                                i18n.count(Counted::GameMoreSessions, more as u64)
                            }
                            Expand::Collapse => i18n.text(Text::HomeCollapse),
                        };
                        expander(
                            "game-sessions-expander",
                            text,
                            button == Expand::Collapse,
                            &self.expander_focus,
                            colors,
                            cx.listener(move |sheet, _: &ClickEvent, _, cx| {
                                sheet.shown = match button {
                                    Expand::Collapse => SHOWN_SESSIONS,
                                    _ => sheet.shown + SESSION_PAGE,
                                };
                                cx.notify();
                            }),
                        )
                    })),
            );
        let style = column.style();
        style.flex_grow = Some(1.);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(320.).into());
        column
    }
}

/// « Steam · suivi depuis le 12 oct. 2026 · dernière session aujourd'hui » :
/// le même écart autour de chaque point.
fn dots(parts: Vec<String>, colors: &Colors) -> Stateful<Div> {
    let spoken = parts.join(", ");
    let mut line = div()
        .id("game-meta")
        .role(Role::Label)
        .aria_label(SharedString::from(spoken))
        .flex()
        .flex_wrap()
        .items_baseline()
        .text_size(type_size::SMALL)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .text_color(colors.text_secondary);
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            line = line.child(div().mx(px(6.)).child("·"));
        }
        line = line.child(div().child(SharedString::from(part)));
    }
    line
}

/// Une ligne de titre de bloc : l'étiquette, et un contrôle à droite.
fn title_row(label: AnyElement, control: Option<AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap(space::S4)
        .min_h(size::CONTROL_HEIGHT)
        .child(label)
        .children(control)
}

/// Une valeur de l'en-tête : son étiquette (et son infobulle) au-dessus, la
/// valeur posée sur la ligne de base commune, quelle que soit sa taille.
fn stat(label_el: Stateful<Div>, tip: Option<String>, value: impl IntoElement) -> Div {
    let label_el = match tip {
        Some(tip) => {
            let tip = SharedString::from(tip);
            with_tooltip(label_el, Anchor::start(), move |_, _| Some(tip.clone()))
        }
        None => label_el,
    };
    div()
        .flex()
        .flex_col()
        .gap(space::S2)
        .child(label_el.text_size(type_size::SMALL))
        .child(div().h(type_size::DISPLAY).flex().items_end().child(value))
}

fn stats(view: &SheetView<'_>, i18n: &I18n, colors: &Colors, degraded: bool) -> Div {
    let detail = view.detail;
    let none = detail.sessions.is_empty();
    let h1 = |color| DurationStyle {
        size: type_size::H1,
        optical: false,
        color,
        ..DurationStyle::display(colors)
    };
    // Une valeur de 24 px pose sa ligne de base sur celle d'une valeur de 40 px.
    let lift = baseline_offset(type_size::DISPLAY, type_size::H1);
    let play_tip = i18n.text(if degraded {
        Text::GamePlayTimeTipDegraded
    } else {
        Text::GamePlayTimeTip
    });
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap_x(space::S10)
        .gap_y(space::S5)
        .child(stat(
            label("game-play-time", i18n.text(Text::GamePlayTime), colors),
            Some(play_tip),
            duration(
                "game-play-time-value",
                view.active(),
                &DurationStyle::display(colors),
                i18n,
            ),
        ));
    if !none {
        row = row
            .child(stat(
                label("game-sessions-count", i18n.text(Text::GameSessions), colors),
                None,
                numeral(
                    "game-sessions-value",
                    detail.sessions.len() as u64,
                    &h1(colors.text_primary),
                    i18n,
                )
                .mb(lift),
            ))
            .children(view.average().map(|average| {
                stat(
                    label("game-average", i18n.text(Text::GameAverage), colors),
                    None,
                    duration(
                        "game-average-value",
                        average,
                        &h1(colors.text_primary),
                        i18n,
                    )
                    .mb(lift),
                )
            }))
            .child(stat(
                label("game-open", i18n.text(Text::GameOpen), colors),
                Some(i18n.text(Text::GameOpenTip)),
                duration(
                    "game-open-value",
                    view.launched(),
                    &DurationStyle {
                        unit_color: colors.text_secondary,
                        ..h1(colors.text_secondary)
                    },
                    i18n,
                )
                .mb(lift),
            ));
    }
    row.children(
        detail
            .before_tracking
            .iter()
            .enumerate()
            .map(|(index, prior)| {
                let launcher = prior.launcher.display_name();
                stat(
                    label(
                        ("game-before", index),
                        i18n.template(Template::GameBefore { launcher }),
                        colors,
                    ),
                    Some(i18n.template(Template::GameBeforeTip { launcher })),
                    approximate(
                        ("game-before-value", index),
                        prior.total,
                        &h1(colors.text_secondary),
                        i18n,
                    )
                    .mb(lift),
                )
            }),
    )
}

/// Une session : le jour au-dessus, les heures en dessous (la ligne tient à
/// toutes les largeurs), la durée à droite et la place du « … ».
fn session_row(
    index: usize,
    session: &GameSession,
    active: std::time::Duration,
    ongoing: bool,
    today: Date,
    i18n: &I18n,
    colors: &Colors,
) -> Stateful<Div> {
    let day = session_day(session.started.date(), today, i18n);
    let from = i18n.clock_time(session.started);
    let times = if ongoing {
        format!("{from} – {}", i18n.text(Text::GameOngoing))
    } else {
        format!("{from} – {}", i18n.clock_time(session.ended))
    };
    let spoken_day = session_day_spoken(session.started.date(), today, i18n);
    let spoken = i18n.duration_spoken(active);
    let aria = if ongoing {
        i18n.template(Template::SessionAriaOngoing {
            day: &spoken_day,
            from: &from,
            duration: &spoken,
        })
    } else {
        i18n.template(Template::SessionAria {
            day: &spoken_day,
            from: &from,
            to: &i18n.clock_time(session.ended),
            duration: &spoken,
        })
    };
    let hours = div()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .map(|line| {
            if ongoing {
                line.text_color(colors.accent_text)
                    .font_weight(FontWeight::SEMIBOLD)
            } else {
                line.text_color(colors.text_secondary)
            }
        })
        .child(SharedString::from(times));
    div()
        .id(("game-session", index))
        .role(Role::ListItem)
        .aria_label(SharedString::from(aria))
        .h(size::ROW_SESSION_SHEET)
        .flex()
        .items_center()
        .gap(space::S4)
        .when(index > 0, |row| {
            row.border_t_1().border_color(colors.border_subtle)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                        .text_color(colors.text_primary)
                        .child(SharedString::from(day)),
                )
                .child(hours),
        )
        .child(duration(
            ("game-session-time", index),
            active,
            &DurationStyle {
                size: type_size::BODY,
                ..DurationStyle::lead(colors, FontWeight::NORMAL)
            },
            i18n,
        ))
        .child(div().flex_none().w(MORE_WIDTH))
}

impl Render for GameSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<GameSheet>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let clock = cx.global::<Clock>();
        self.today = clock.now().date();
        let now = self.feed.read(cx).now(Instant::now(), clock);
        let i18n = cx.global::<I18n>();
        let back = back_link(
            "game-back",
            i18n.text(self.back.msg()),
            &self.back_focus,
            &colors,
            cx.listener(|sheet, _: &ClickEvent, _, cx| cx.emit(Screen::Tab(sheet.back))),
        );
        let mut content = div()
            .w_full()
            .max_w(size::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(size::PAGE_MARGIN)
            .pt(space::S5)
            .pb(size::PAGE_MARGIN)
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(back);
        if let Some(loaded) = &self.loaded {
            let live = now.live();
            let view = SheetView::new(&loaded.detail, live);
            let degraded = live.is_some_and(|live| live.degraded);
            content =
                content.child(self.header(&view, i18n, &colors, cx.global::<Covers>(), degraded));
            content = if view.detail.sessions.is_empty() {
                content.child(notice(
                    "game-no-session",
                    i18n.text(Text::GameNoSession),
                    colors.text_secondary,
                ))
            } else {
                content.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x(space::S12)
                        .gap_y(space::S8)
                        .child(self.chart_block(&view, i18n, &colors, cx))
                        .child(self.sessions_block(&view, i18n, &colors, cx)),
                )
            };
        }
        self.scroll.render(&colors, content)
    }
}
