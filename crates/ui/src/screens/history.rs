//! Onglet Historique (T059, FR-012) : le temps de jeu d'une semaine, d'un
//! mois ou d'une année, et ce qu'a été un jour.
//!
//! En tête, les flèches de période, le titre et le choix Semaine, Mois ou
//! Année ; dessous, deux colonnes. À gauche, le total de la période et son
//! écart en mots avec la période d'avant (FR-012), puis le calendrier à
//! teintes du mois, les sept barres de la semaine ou les douze barres de
//! l'année. À droite, le jour choisi, son total et ses sessions ; pour
//! l'année, les jeux les plus joués. L'écran s'ouvre sur le mois en cours,
//! aujourd'hui choisi.
//!
//! La période et les sessions du jour sont relues à `data_changed`, quand le
//! choix change, quand le jour tourne et, pour la période en cours, à chaque
//! minute, puisque sa comparaison « à ce stade » avance avec l'heure (un
//! réveil par minute, comme l'accueil) ; le temps du jour et de la session
//! en cours avance avec l'état en direct, sans requête ([`HistoryView`]).

mod calendar;
mod model;
mod parts;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, Window, div, px,
};
use jiff::civil::{Date, DateTime};
use tdj_core::model::SessionId;
use tdj_core::platform::Weekday;
use tdj_store::{GameTotal, HistoryDetail, HistoryPeriod};

use crate::appearance::Appearance;
use crate::button::{Look, icon_button};
use crate::chart::{Chart, ChartColumn, Period, Select, bar_chart};
use crate::clock::{Clock, until_next_minute};
use crate::cover::Covers;
use crate::data::Database;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::feed::Feed;
use crate::i18n::{I18n, Template, Text};
use crate::icon::Icon;
use crate::link::expander;
use crate::rank::rank_list;
use crate::scroll::ScrollArea;
use crate::segmented::{Segment, segmented};
use crate::tab::{Screen, Tab};
use crate::text::{capitalized, label, notice, page_title, small};
use crate::theme::{Colors, size, space};

use calendar::{Calendar, OnDay, calendar, legend};
use model::{HistoryView, Range, View, neighbor};
use parts::{ROW_BLEED, period_total, session_rows};

/// Les jeux montrés pour une année.
const TOP_GAMES: usize = 5;

/// Ce que la base a donné, et pour quel choix.
struct Loaded {
    version: u64,
    view: View,
    selected: Date,
    /// La minute de la lecture, pour la période en cours seulement : la
    /// période d'avant y est arrêtée.
    minute: Option<DateTime>,
    /// Avec les sessions du jour choisi, ou les jeux pour une année.
    period: HistoryPeriod,
}

pub struct History {
    feed: Entity<Feed>,
    view: View,
    selected: Date,
    /// Le jour de la dernière relecture : à minuit, le jour choisi suit
    /// aujourd'hui s'il l'était.
    today: Date,
    loaded: Option<Loaded>,
    /// La colonne de gauche : fixe, elle ne défile que si la fenêtre est
    /// plus basse qu'elle.
    left_scroll: ScrollArea,
    /// Les sessions du jour ou les jeux de l'année, seuls à défiler.
    list_scroll: ScrollArea,
    previous_focus: FocusHandle,
    next_focus: FocusHandle,
    view_focus: [FocusHandle; 3],
    /// Un focus par jour d'un mois, ou de la semaine (les sept premiers).
    day_focus: Vec<FocusHandle>,
    /// Un focus par session du jour choisi, ajoutés au besoin.
    row_focus: Vec<FocusHandle>,
    /// La session dont la fiche du jeu a été ouverte : son focus revient au
    /// retour.
    opened: Option<SessionId>,
    /// Les jeux de l'année au-delà des cinq premiers sont montrés.
    expanded: bool,
    expander_focus: FocusHandle,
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
            left_scroll: ScrollArea::new("history-left"),
            list_scroll: ScrollArea::new("history-list"),
            previous_focus: cx.focus_handle().tab_stop(true),
            next_focus: cx.focus_handle().tab_stop(true),
            view_focus: View::ALL.map(|_| cx.focus_handle().tab_stop(true)),
            day_focus: (0..31).map(|_| cx.focus_handle()).collect(),
            row_focus: Vec::new(),
            opened: None,
            expanded: false,
            expander_focus: cx.focus_handle().tab_stop(true),
            _minute: cx.spawn(async move |history, cx| {
                loop {
                    let wait = cx.update(|cx| until_next_minute(cx.global::<Clock>().now()));
                    cx.background_executor().timer(wait).await;
                    let alive = history.update(cx, |history, cx| {
                        if history.refresh(cx) {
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
        self.left_scroll.scroll_to_top();
        self.list_scroll.scroll_to_top();
    }

    /// L'onglet choisi dans la barre, et non le retour d'une fiche.
    pub fn enter(&mut self) {
        self.opened = None;
        self.scroll_to_top();
    }

    /// Au retour de la fiche d'un jeu, la page reste où elle était et le
    /// focus revient sur la session qui l'a ouverte (design-system.md,
    /// « Ligne de jeu »).
    pub fn come_back(&mut self, window: &mut Window, cx: &mut Context<History>) {
        let Some(opened) = self.opened.take() else {
            return;
        };
        let row = self
            .loaded
            .as_ref()
            .filter(|l| l.view == self.view && l.selected == self.selected)
            .and_then(|l| l.period.sessions.iter().position(|s| s.id == opened));
        if let Some(focus) = row.and_then(|row| self.row_focus.get(row)) {
            window.focus(focus, cx);
        }
    }

    #[cfg(test)]
    pub fn scroll_to(&self, y: gpui::Pixels) {
        self.list_scroll.scroll_to(y);
    }

    #[cfg(test)]
    pub(crate) fn row_focus_for_test(&self, row: usize) -> Option<FocusHandle> {
        self.row_focus.get(row).cloned()
    }

    #[cfg(test)]
    pub fn scroll_y(&self) -> gpui::Pixels {
        self.list_scroll.offset_y()
    }

    fn first_weekday(cx: &App) -> Weekday {
        cx.global::<Env>().first_weekday
    }

    /// Du début du suivi à aujourd'hui.
    fn range(&self) -> Range {
        let start = self.loaded.as_ref().and_then(|l| l.period.tracking_start);
        Range::new(start, self.today)
    }

    /// Relit la base si les données, le choix ou le jour ont changé, et à
    /// chaque minute pour la période en cours. Une base absente ou illisible
    /// laisse ce qu'on avait. Rend vrai si l'écran a changé.
    fn refresh(&mut self, cx: &mut Context<History>) -> bool {
        let now = cx.global::<Clock>().now();
        let today = now.date();
        let new_day = today != self.today;
        if new_day {
            if self.selected == self.today {
                self.selected = today;
                self.expanded = false;
                self.list_scroll.scroll_to_top();
            }
            self.today = today;
        }
        let version = self.feed.read(cx).data_version();
        let (view, selected) = (self.view, self.selected);
        let shown = view.period(selected, Self::first_weekday(cx));
        let minute = today.at(now.hour(), now.minute(), 0, 0);
        let stage = shown.contains(today).then_some(minute);
        if self.loaded.as_ref().is_some_and(|l| {
            l.version == version && l.view == view && l.selected == selected && l.minute == stage
        }) {
            return new_day;
        }
        let detail = match view {
            View::Year => HistoryDetail::Games,
            View::Week | View::Month => HistoryDetail::Day(selected),
        };
        if let Some(period) = cx
            .global::<Database>()
            .read(|store| store.history_period(shown, minute, detail))
        {
            self.loaded = Some(Loaded {
                version,
                view,
                selected,
                minute: stage,
                period,
            });
            return true;
        }
        new_day
    }

    fn select(&mut self, day: Date, cx: &mut Context<History>) {
        if self.selected != day {
            self.selected = day;
            self.expanded = false;
            self.list_scroll.scroll_to_top();
            self.refresh(cx);
            cx.notify();
        }
    }

    fn show(&mut self, view: View, cx: &mut Context<History>) {
        if self.view != view {
            self.view = view;
            self.expanded = false;
            self.scroll_to_top();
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
            let button = icon_button(id, Look::Secondary, icon, i18n.text(text), focus);
            match target {
                Some(day) => button.on_click(
                    cx.listener(move |history, _: &ClickEvent, _, cx| history.select(day, cx)),
                ),
                None => button,
            }
            .element(colors)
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
                    .child(page_title("history-title", title, colors).ml(space::S2)),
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
            .child(period_total(view.total, view.compare, i18n, colors));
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
                        parts: Vec::new(),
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
                        parts: Vec::new(),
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
        column
    }

    /// La colonne de droite : son en-tête, fixe, et ce qui défile dessous.
    fn right(
        &self,
        view: &HistoryView<'_>,
        period: &HistoryPeriod,
        i18n: &I18n,
        colors: &Colors,
        window: &Window,
        cx: &Context<History>,
    ) -> (Div, Body) {
        let header = div().flex().flex_col().gap(space::S3);
        match self.view {
            View::Year => {
                let header = header.child(label("history-top", i18n.text(Text::HomeTop), colors));
                let body = if view.games.is_empty() {
                    let year = period.first.year().to_string();
                    let text = if period.last >= self.today {
                        Template::HistoryNoGamesYearCurrent { year: &year }
                    } else {
                        Template::HistoryNoGamesYear { year: &year }
                    };
                    Body::Notice(notice(
                        "history-no-games",
                        i18n.template(text),
                        colors.text_secondary,
                    ))
                } else {
                    let (rows, focused) =
                        self.top_games(&view.games, period.first, i18n, colors, window, cx);
                    Body::Rows {
                        rows,
                        focused,
                        sessions: false,
                    }
                };
                (header, body)
            }
            View::Week | View::Month => {
                let header = header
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
                    let body = Body::Notice(notice(
                        "history-no-session",
                        i18n.text(text),
                        colors.text_secondary,
                    ));
                    return (header, body);
                }
                let opened: Vec<_> = view
                    .rows
                    .iter()
                    .map(|row| (row.session.id, row.session.game))
                    .collect();
                // La ligne qui a le focus, et une clé qui la suit : la liste
                // défile pour la montrer quand il y arrive.
                let focused = self.row_focus[..view.rows.len()]
                    .iter()
                    .position(|focus| focus.is_focused(window))
                    .map(|index| (index, opened[index].0.0 as u64));
                let entity = cx.entity().downgrade();
                let rows = session_rows(
                    &view.rows,
                    &self.row_focus,
                    i18n,
                    colors,
                    cx.global::<Covers>(),
                    move |index, _, cx| {
                        let (session, game) = opened[index];
                        entity
                            .update(cx, |history, cx| {
                                history.opened = Some(session);
                                cx.emit(Screen::Game(game, Tab::History));
                            })
                            .ok();
                    },
                );
                let rows = rows
                    .into_iter()
                    .map(IntoElement::into_any_element)
                    .collect();
                (
                    header,
                    Body::Rows {
                        rows,
                        focused,
                        sessions: true,
                    },
                )
            }
        }
    }
}

/// La clé qui suit le bouton qui déplie les jeux de l'année : aucune session
/// n'a cet id.
const EXPANDER_KEY: u64 = u64::MAX;

/// Ce qui suit l'en-tête de la colonne de droite.
enum Body {
    /// Une phrase : rien ne défile.
    Notice(gpui::Stateful<Div>),
    /// Ce qui défile, ligne à ligne, et la ligne qui a le focus (son rang et
    /// une clé qui la suit) : la liste défile pour la montrer quand il y
    /// arrive. Les sessions du jour (`sessions`), une par ligne ; ou les jeux
    /// de l'année, puis le bouton qui déplie les autres.
    Rows {
        rows: Vec<gpui::AnyElement>,
        focused: Option<(usize, u64)>,
        sessions: bool,
    },
}

impl History {
    /// Les cinq jeux les plus joués de l'année, puis un bouton qui déplie
    /// les autres, comme sur l'accueil ; et le rang du bouton s'il a le
    /// focus.
    fn top_games(
        &self,
        games: &[GameTotal],
        first: Date,
        i18n: &I18n,
        colors: &Colors,
        window: &Window,
        cx: &Context<History>,
    ) -> (Vec<gpui::AnyElement>, Option<(usize, u64)>) {
        let collapsible = games.len() > TOP_GAMES;
        let shown = if self.expanded || !collapsible {
            games.len()
        } else {
            TOP_GAMES
        };
        let list = div().flex().flex_col().child(rank_list(
            &games[..shown],
            None,
            i18n,
            colors,
            cx.global::<Covers>(),
        ));
        if !collapsible {
            return (vec![list.into_any_element()], None);
        }
        let text = if self.expanded {
            i18n.text(Text::HomeCollapse)
        } else {
            i18n.count_in_year((games.len() - shown) as u64, first.year())
        };
        let button = div().mt(space::S1).flex().child(
            expander(
                "history-expander",
                text,
                self.expanded,
                &self.expander_focus,
                colors,
                // Déplier ou replier ne fait pas défiler : la clé du bouton
                // ne change pas, et la liste ne le suit qu'à l'arrivée du
                // focus. Repliée, elle s'arrête sur sa nouvelle fin, et le
                // bouton reste en vue.
                cx.listener(|history, _: &ClickEvent, _, cx| {
                    history.expanded = !history.expanded;
                    cx.notify();
                }),
            )
            .debug_selector(|| "history-expander".into()),
        );
        let rows = vec![list.into_any_element(), button.into_any_element()];
        let focused = self
            .expander_focus
            .is_focused(window)
            .then_some((rows.len() - 1, EXPANDER_KEY));
        (rows, focused)
    }
}

impl Render for History {
    fn render(&mut self, window: &mut Window, cx: &mut Context<History>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let now = self.feed.read(cx).now(Instant::now(), cx.global::<Clock>());
        let shown = self.view.period(self.selected, Self::first_weekday(cx));
        // Une lecture ratée laisse l'ancienne période : elle n'est pas
        // dessinée sous un autre choix.
        let empty = HistoryPeriod::empty(shown.first, shown.last);
        let period = match &self.loaded {
            Some(loaded) if loaded.view == self.view && loaded.selected == self.selected => {
                &loaded.period
            }
            _ => &empty,
        };
        while self.row_focus.len() < period.sessions.len() {
            self.row_focus.push(cx.focus_handle().tab_stop(true));
        }
        let view = HistoryView::compose(period, now.live(), self.view, self.selected, self.today);
        let i18n = cx.global::<I18n>();
        let header = self.header(shown.first, i18n, &colors, cx);
        let left = self.left(&view, period, i18n, &colors, cx);
        let (right_header, body) = self.right(&view, period, i18n, &colors, window, cx);

        // L'en-tête de l'écran (flèches, période, sélecteur), la colonne de
        // gauche et l'en-tête de la colonne de droite restent fixes ; seule la
        // liste de droite défile (design-system.md, « Défilement »). Si la
        // fenêtre est plus basse que la colonne de gauche (un mois de six
        // semaines près de la hauteur minimale), celle-ci défile elle aussi :
        // sa barre se pose au milieu de la gouttière, et un filet marque son
        // bord haut dès qu'elle a défilé. Sa marge basse, plus courte que
        // celle des listes, évite que la colonne défile pour une simple marge
        // vide. Sa marge gauche laisse place aux anneaux de focus des jours et
        // des barres, que le cadre du défilement couperait. La zone de sa barre
        // (8 px de part et d'autre du milieu de la gouttière) et le débord de
        // la liste (ROW_BLEED) tiennent ensemble dans la demi-gouttière.
        let half_gutter = size::COLUMN_GUTTER / 2.;
        let bar_half = size::SCROLLBAR_HIT / 2.;
        let left = div()
            .relative()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .child(
                self.left_scroll
                    .render(
                        &colors,
                        left.pl(ROW_BLEED).pr(half_gutter + bar_half).pb(space::S4),
                    )
                    .ml(-ROW_BLEED)
                    .mr(-bar_half),
            )
            .when(self.left_scroll.is_scrolled(), |left| {
                left.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right(half_gutter)
                        .h(px(1.))
                        .bg(colors.border_subtle),
                )
            });
        // La liste déborde de la colonne : à gauche pour le fond du survol
        // des lignes, à droite jusqu'au bord du contenu, où se pose sa barre.
        // Son contenu reste dans la colonne.
        let bleed = |list: Div| list.ml(-ROW_BLEED).mr(-size::PAGE_MARGIN);
        let inset =
            |content: gpui::AnyElement| div().pl(ROW_BLEED).pr(size::PAGE_MARGIN).child(content);
        // Un filet sous l'en-tête de la colonne de droite marque le bord sous
        // lequel la liste passe ; la phrase d'une liste vide (Body::Notice)
        // n'en a pas et ne défile pas.
        let filet = || div().flex_none().h(px(1.)).bg(colors.border_subtle);
        let right = div()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .pl(half_gutter)
            .child(right_header.pb(space::S3));
        let right = match body {
            Body::Notice(notice) => right.child(notice),
            Body::Rows {
                rows,
                focused,
                sessions,
            } => {
                let list = bleed(self.list_scroll.render_rows(
                    &colors,
                    rows.into_iter().map(inset),
                    size::PAGE_MARGIN,
                    focused,
                ));
                let list = if sessions {
                    list.id("history-sessions")
                        .role(Role::List)
                        .aria_label(SharedString::from(i18n.text(Text::GameSessions)))
                        .into_any_element()
                } else {
                    list.into_any_element()
                };
                right.child(filet()).child(list)
            }
        };
        let (left, right) = (
            sized(left, 1.2, px(360.) + half_gutter),
            sized(right, 1., px(320.) + half_gutter),
        );
        div().flex_1().min_h_0().flex().flex_col().child(
            div()
                .w_full()
                .max_w(size::CONTENT_MAX_WIDTH)
                .mx_auto()
                .px(size::PAGE_MARGIN)
                .pt(space::S6)
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(space::S6)
                .child(header)
                .child(div().flex_1().min_h_0().flex().child(left).child(right)),
        )
    }
}

/// Une colonne qui grandit de `grow` à partir de `basis`, comme les deux
/// colonnes de l'accueil.
fn sized(column: Div, grow: f32, basis: gpui::Pixels) -> Div {
    let mut column = column;
    let style = column.style();
    style.flex_grow = Some(grow);
    style.flex_shrink = Some(1.);
    style.flex_basis = Some(basis.into());
    column
}
