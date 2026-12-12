//! Onglet Historique (T059, FR-012) : le temps de jeu d'une semaine, d'un
//! mois ou d'une année, et ce qu'a été un jour.
//!
//! En tête, les flèches de période, le titre et le choix Semaine, Mois ou
//! Année ; dessous, deux colonnes. À gauche, le total de la période (sa
//! ligne de comparaison est réservée pour L21), puis le calendrier à
//! teintes du mois, les sept barres de la semaine ou les douze barres de
//! l'année. À droite, le jour choisi, son total et ses sessions ; pour
//! l'année, les jeux les plus joués. L'écran s'ouvre sur le mois en cours,
//! aujourd'hui choisi.
//!
//! La période et les sessions du jour sont relues à `data_changed`, quand le
//! choix change et quand le jour tourne (un réveil par minute, comme
//! l'accueil) ; le temps du jour et de la session en cours avance avec
//! l'état en direct, sans requête ([`HistoryView`]).

mod calendar;
mod model;
mod parts;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, Window, div, px, relative,
};
use jiff::civil::Date;
use tdj_core::platform::Weekday;
use tdj_store::{DaySession, HistoryPeriod};

use crate::appearance::Appearance;
use crate::button::icon_button;
use crate::chart::{Chart, ChartColumn, Period, Select, bar_chart};
use crate::clock::{Clock, until_next_minute};
use crate::cover::Covers;
use crate::data::Database;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::feed::Feed;
use crate::i18n::{I18n, Template, Text};
use crate::icon::Icon;
use crate::rank::rank_list;
use crate::scroll::ScrollArea;
use crate::segmented::{Segment, segmented};
use crate::tab::Screen;
use crate::text::{capitalized, label, notice, small};
use crate::theme::{Colors, size, space, type_size};

use calendar::{Calendar, OnDay, calendar, legend};
use model::{HistoryView, Range, View, neighbor};
use parts::{period_total, session_list};

/// Les jeux montrés pour une année.
const TOP_GAMES: usize = 5;

/// Ce que la base a donné, et pour quel choix.
struct Loaded {
    version: u64,
    view: View,
    selected: Date,
    period: HistoryPeriod,
    /// Les sessions du jour choisi ; aucune pour une année.
    sessions: Vec<DaySession>,
}

pub struct History {
    feed: Entity<Feed>,
    view: View,
    selected: Date,
    /// Le jour de la dernière relecture : à minuit, le jour choisi suit
    /// aujourd'hui s'il l'était.
    today: Date,
    loaded: Option<Loaded>,
    scroll: ScrollArea,
    previous_focus: FocusHandle,
    next_focus: FocusHandle,
    view_focus: [FocusHandle; 3],
    /// Un focus par jour d'un mois, ou de la semaine (les sept premiers).
    day_focus: Vec<FocusHandle>,
    /// Un focus par session du jour choisi, ajoutés au besoin.
    row_focus: Vec<FocusHandle>,
    _minute: Task<()>,
}

/// Une session cliquée : la coquille ouvre la fiche de son jeu.
impl EventEmitter<Screen> for History {}

impl History {
    pub fn new(feed: Entity<Feed>, cx: &mut Context<History>) -> History {
        cx.observe(&feed, |history, _, cx| {
            history.refresh(cx);
            cx.notify();
        })
        .detach();
        cx.observe_global::<Env>(|history, cx| {
            // Un autre premier jour de la semaine change la semaine affichée.
            history.loaded = None;
            history.refresh(cx);
            cx.notify();
        })
        .detach();
        let today = cx.global::<Clock>().now().date();
        let mut history = History {
            feed,
            view: View::Month,
            selected: today,
            today,
            loaded: None,
            scroll: ScrollArea::new("screen-history"),
            previous_focus: cx.focus_handle().tab_stop(true),
            next_focus: cx.focus_handle().tab_stop(true),
            view_focus: View::ALL.map(|_| cx.focus_handle().tab_stop(true)),
            day_focus: (0..31).map(|_| cx.focus_handle()).collect(),
            row_focus: Vec::new(),
            _minute: cx.spawn(async move |history, cx| {
                loop {
                    let wait = cx.update(|cx| until_next_minute(cx.global::<Clock>().now()));
                    cx.background_executor().timer(wait).await;
                    let alive = history.update(cx, |history, cx| {
                        if cx.global::<Clock>().now().date() != history.today {
                            history.refresh(cx);
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }),
        };
        history.refresh(cx);
        history
    }

    /// Chaque onglet s'ouvre en haut.
    pub fn scroll_to_top(&self) {
        self.scroll.scroll_to_top();
    }

    #[cfg(test)]
    pub fn scroll_to(&self, y: gpui::Pixels) {
        self.scroll.scroll_to(y);
    }

    #[cfg(test)]
    pub fn scroll_y(&self) -> gpui::Pixels {
        self.scroll.offset_y()
    }

    fn first_weekday(cx: &App) -> Weekday {
        cx.global::<Env>().first_weekday
    }

    /// Du début du suivi à aujourd'hui.
    fn range(&self) -> Range {
        let start = self.loaded.as_ref().and_then(|l| l.period.tracking_start);
        Range::new(start, self.today)
    }

    /// Relit la base si les données, le choix ou le jour ont changé. Une base
    /// absente ou illisible laisse ce qu'on avait.
    fn refresh(&mut self, cx: &mut Context<History>) {
        let today = cx.global::<Clock>().now().date();
        if today != self.today {
            if self.selected == self.today {
                self.selected = today;
            }
            self.today = today;
        }
        let version = self.feed.read(cx).data_version();
        let (view, selected) = (self.view, self.selected);
        if self
            .loaded
            .as_ref()
            .is_some_and(|l| l.version == version && l.view == view && l.selected == selected)
        {
            return;
        }
        let (first, last) = view.period(selected, Self::first_weekday(cx));
        let read = cx.global::<Database>().read(|store| {
            let period = store.history_period(first, last)?;
            let sessions = match view {
                View::Year => Vec::new(),
                View::Week | View::Month => store.day_sessions(selected)?,
            };
            Ok((period, sessions))
        });
        if let Some((period, sessions)) = read {
            self.loaded = Some(Loaded {
                version,
                view,
                selected,
                period,
                sessions,
            });
        }
    }

    fn select(&mut self, day: Date, cx: &mut Context<History>) {
        if self.selected != day {
            self.selected = day;
            self.refresh(cx);
            cx.notify();
        }
    }

    fn show(&mut self, view: View, cx: &mut Context<History>) {
        if self.view != view {
            self.view = view;
            self.refresh(cx);
            cx.notify();
        }
    }

    /// Le jour choisi par la flèche de rang `by` (-1 ou 1), ou `None` si elle
    /// est désactivée.
    fn neighbor(&self, by: i64, cx: &App) -> Option<Date> {
        neighbor(
            self.view,
            self.selected,
            by,
            self.range(),
            Self::first_weekday(cx),
        )
    }

    fn title(&self, first: Date, i18n: &I18n) -> String {
        match self.view {
            View::Week => {
                let mut date = i18n.date_month(first);
                if first.year() != self.today.year() {
                    date = i18n.template(Template::DateWithYear {
                        date: &date,
                        year: &first.year().to_string(),
                    });
                }
                capitalized(&i18n.template(Template::WeekOf { date: &date }))
            }
            View::Month => capitalized(&i18n.month_year(first)),
            View::Year => first.year().to_string(),
        }
    }

    fn header(&self, first: Date, i18n: &I18n, colors: &Colors, cx: &Context<History>) -> Div {
        let (previous, next) = match self.view {
            View::Week => (Text::HistoryPrevWeek, Text::HistoryNextWeek),
            View::Month => (Text::HistoryPrevMonth, Text::HistoryNextMonth),
            View::Year => (Text::HistoryPrevYear, Text::HistoryNextYear),
        };
        let arrow = |id, icon, text, focus, by: i64| {
            let target = self.neighbor(by, cx);
            icon_button(
                id,
                icon,
                i18n.text(text),
                focus,
                colors,
                target.map(|day| {
                    cx.listener(move |history, _: &ClickEvent, _, cx| history.select(day, cx))
                }),
            )
        };
        let title = SharedString::from(self.title(first, i18n));
        let segments = View::ALL
            .into_iter()
            .zip([Text::HistoryWeek, Text::HistoryMonth, Text::HistoryYear])
            .zip(&self.view_focus)
            .map(|((value, text), focus)| Segment {
                value,
                label: i18n.text(text),
                focus,
            })
            .collect();
        let entity = cx.entity().downgrade();
        let switch = segmented(
            "history-view",
            i18n.text(Text::HistoryPeriodLabel),
            segments,
            self.view,
            colors,
            move |view, _, cx| {
                entity.update(cx, |history, cx| history.show(view, cx)).ok();
            },
        );
        // Flèches avant le titre : elles ne bougent pas quand le libellé
        // change de longueur (DESIGN.md, règle 4).
        div()
            .flex()
            .flex_wrap()
            .justify_between()
            .items_center()
            .gap(space::S4)
            .min_h(size::CONTROL_HEIGHT)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S2)
                    .child(arrow(
                        "history-previous",
                        Icon::ChevronLeft,
                        previous,
                        &self.previous_focus,
                        -1,
                    ))
                    .child(arrow(
                        "history-next",
                        Icon::ChevronRight,
                        next,
                        &self.next_focus,
                        1,
                    ))
                    .child(
                        div()
                            .id("history-title")
                            .role(Role::Heading)
                            .aria_label(title.clone())
                            .ml(space::S2)
                            .text_size(type_size::TITLE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(relative(1.2))
                            .text_color(colors.text_primary)
                            .child(title),
                    ),
            )
            .child(switch)
    }

    /// Ce que fait le choix d'un jour dans le calendrier ou les barres.
    fn on_select(cx: &Context<History>) -> OnDay {
        let entity = cx.entity().downgrade();
        Rc::new(move |day, _, cx| {
            entity
                .update(cx, |history, cx| history.select(day, cx))
                .ok();
        })
    }

    fn left(
        &self,
        view: &HistoryView<'_>,
        period: &HistoryPeriod,
        i18n: &I18n,
        colors: &Colors,
        cx: &Context<History>,
    ) -> Div {
        let first_weekday = Self::first_weekday(cx);
        let mut column = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S5)
            .child(period_total(view.total, i18n, colors));
        column = match self.view {
            View::Month => column
                .child(calendar(
                    Calendar {
                        slots: &view.slots,
                        peak: view.peak(),
                        today: self.today,
                        first_weekday,
                        focus: &self.day_focus,
                        label: i18n.template(Template::HistoryCalendar {
                            month: &i18n.month_year(self.selected),
                        }),
                        on_select: Self::on_select(cx),
                    },
                    i18n,
                    colors,
                ))
                .child(legend(i18n, colors)),
            View::Week => {
                let columns: Vec<ChartColumn> = view
                    .slots
                    .iter()
                    .map(|slot| ChartColumn {
                        label: i18n.weekday_day(slot.date),
                        name: i18n.date_long(slot.date),
                        active: slot.active,
                        current: slot.current,
                        selected: slot.selected,
                    })
                    .collect();
                let select = Self::on_select(cx);
                let dates: Vec<Date> = view.slots.iter().map(|slot| slot.date).collect();
                column.child(bar_chart(
                    &Chart {
                        id: "history-week-chart",
                        title: i18n.text(Text::HistoryChartDays),
                        period: Period::Day,
                        columns: &columns,
                        bar_max_width: size::CHART_BAR_MAX_WIDTH_HISTORY,
                        select: Some(Select {
                            focus: &self.day_focus[..columns.len()],
                            on_select: Rc::new(move |index, window, cx| {
                                select(dates[index], window, cx);
                            }),
                        }),
                    },
                    i18n,
                    colors,
                ))
            }
            View::Year => {
                let columns: Vec<ChartColumn> = view
                    .slots
                    .iter()
                    .map(|slot| ChartColumn {
                        label: i18n.month_initial(slot.date),
                        name: i18n.month_name(slot.date),
                        active: slot.active,
                        current: slot.current,
                        selected: false,
                    })
                    .collect();
                // Le suivi a commencé cette année : les mois d'avant n'ont
                // pas de mesure, la phrase dit pourquoi.
                let since = period
                    .tracking_start
                    .map(|start| start.date())
                    .filter(|start| start.year() == period.first.year())
                    .map(|start| {
                        let date = i18n.template(Template::DateWithYear {
                            date: &i18n.date_month(start),
                            year: &start.year().to_string(),
                        });
                        i18n.template(Template::HistoryTrackingSince { date: &date })
                    });
                column
                    .child(bar_chart(
                        &Chart {
                            id: "history-year-chart",
                            title: i18n.text(Text::HistoryChartMonths),
                            period: Period::Month,
                            columns: &columns,
                            bar_max_width: size::CHART_BAR_MAX_WIDTH_HISTORY,
                            select: None,
                        },
                        i18n,
                        colors,
                    ))
                    .children(since.map(|since| small(since, colors.text_secondary)))
            }
        };
        let style = column.style();
        style.flex_grow = Some(1.2);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(360.).into());
        column
    }

    fn right(
        &self,
        view: &HistoryView<'_>,
        period: &HistoryPeriod,
        i18n: &I18n,
        colors: &Colors,
        cx: &Context<History>,
    ) -> Div {
        let mut column = div().min_w_0().flex().flex_col().gap(space::S3);
        column = match self.view {
            View::Year => {
                let column = column.child(label("history-top", i18n.text(Text::HomeTop), colors));
                if view.games.is_empty() {
                    let year = period.first.year().to_string();
                    let text = if period.last >= self.today {
                        Template::HistoryNoGamesYearCurrent { year: &year }
                    } else {
                        Template::HistoryNoGamesYear { year: &year }
                    };
                    column.child(notice(
                        "history-no-games",
                        i18n.template(text),
                        colors.text_secondary,
                    ))
                } else {
                    let shown = view.games.len().min(TOP_GAMES);
                    column.child(rank_list(
                        &view.games[..shown],
                        i18n,
                        colors,
                        cx.global::<Covers>(),
                    ))
                }
            }
            View::Week | View::Month => {
                let column = column
                    .child(label(
                        "history-day",
                        capitalized(&i18n.date_long(self.selected)),
                        colors,
                    ))
                    .child(duration(
                        "history-day-time",
                        view.selected_total,
                        &DurationStyle::display(colors),
                        i18n,
                    ));
                if view.rows.is_empty() {
                    let text = if self.selected == self.today {
                        Text::HistoryNoSessionToday
                    } else {
                        Text::HistoryNoSessionDay
                    };
                    column.child(notice(
                        "history-no-session",
                        i18n.text(text),
                        colors.text_secondary,
                    ))
                } else {
                    let games: Vec<_> = view.rows.iter().map(|row| row.session.game).collect();
                    let entity = cx.entity().downgrade();
                    column.child(session_list(
                        &view.rows,
                        &self.row_focus,
                        i18n,
                        colors,
                        cx.global::<Covers>(),
                        move |index, _, cx| {
                            let game = games[index];
                            entity.update(cx, |_, cx| cx.emit(Screen::Game(game))).ok();
                        },
                    ))
                }
            }
        };
        let style = column.style();
        style.flex_grow = Some(1.);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(320.).into());
        column
    }
}

impl Render for History {
    fn render(&mut self, _: &mut Window, cx: &mut Context<History>) -> impl IntoElement {
        let rows = self.loaded.as_ref().map_or(0, |l| l.sessions.len());
        while self.row_focus.len() < rows {
            self.row_focus.push(cx.focus_handle().tab_stop(true));
        }
        let colors = Appearance::colors(cx);
        let now = self.feed.read(cx).now(Instant::now(), cx.global::<Clock>());
        let (first, last) = self.view.period(self.selected, Self::first_weekday(cx));
        let empty = HistoryPeriod {
            first,
            last,
            tracking_start: None,
            days: Vec::new(),
            games: Vec::new(),
        };
        let (period, sessions) = match &self.loaded {
            Some(loaded) => (&loaded.period, loaded.sessions.as_slice()),
            None => (&empty, [].as_slice()),
        };
        let view = HistoryView::compose(
            period,
            sessions,
            now.live(),
            self.view,
            self.selected,
            self.today,
        );
        let i18n = cx.global::<I18n>();
        let content = div()
            .w_full()
            .max_w(size::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(size::PAGE_MARGIN)
            .pt(space::S6)
            .pb(size::PAGE_MARGIN)
            .flex()
            .flex_col()
            .gap(space::S6)
            .child(self.header(first, i18n, &colors, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(size::COLUMN_GUTTER)
                    .gap_y(space::S8)
                    .child(self.left(&view, period, i18n, &colors, cx))
                    .child(self.right(&view, period, i18n, &colors, cx)),
            );
        self.scroll.render(&colors, content)
    }
}
