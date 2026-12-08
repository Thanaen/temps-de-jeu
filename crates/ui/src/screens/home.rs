//! Écran d'accueil (T044, T045, FR-010) : combien de temps joué aujourd'hui et
//! cette semaine, et à quoi, sans rien demander.
//!
//! Deux colonnes. À gauche, le temps du jour, ses jeux et le graphique de la
//! semaine. À droite, le temps de la semaine avec son écart en mots, et les
//! jeux les plus joués, ou le bloc « Tout est prêt » tant que rien n'a été
//! mesuré : c'est le même écran à zéro, pas un autre écran (DESIGN.md, règle 5).
//!
//! Les agrégats sont relus à `data_changed` et à chaque minute locale (la
//! comparaison « à ce stade » avance avec l'heure, et minuit ouvre un nouveau
//! jour, voire une nouvelle semaine) : un minuteur ponctuel, calé sur la
//! prochaine minute et réarmé à chaque fois, tourne quel que soit l'état du
//! flux, y compris sans jeu ni agent. Le temps du jour et de la semaine avance
//! avec l'état en direct, sans requête.

mod model;
mod parts;
#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    ClickEvent, Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window, div, px,
};
use jiff::civil::DateTime;
use tdj_store::WeekStats;

use crate::appearance::Appearance;
use crate::chart::week_chart;
use crate::clock::Clock;
use crate::data::Database;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::scroll::ScrollArea;
use crate::tab::Screen;
use crate::text::exposed;
use crate::theme::{Colors, size, space, type_size};
use crate::tooltip::{BoundsCell, measure};

use model::{Compare, HomeView};
use parts::{expander, label, rank_list, ready_card, today_lines};

/// Ce que la base a donné, et quand.
struct Loaded {
    /// La version des données qu'il décrit.
    version: u64,
    /// La minute où il a été lu : la comparaison « à ce stade » s'arrête à
    /// l'heure qu'il est.
    minute: DateTime,
    stats: WeekStats,
}

pub struct Home {
    scroll: ScrollArea,
    feed: Entity<Feed>,
    loaded: Option<Loaded>,
    expanded: bool,
    expander_focus: FocusHandle,
    pub(crate) waiting_focus: FocusHandle,
    /// Le réveil de la prochaine minute locale ; rien d'autre ne le réveille
    /// hors session.
    _minute: Task<()>,
}

impl EventEmitter<Screen> for Home {}

fn minute_of(now: DateTime) -> DateTime {
    now.date().at(now.hour(), now.minute(), 0, 0)
}

/// Le temps jusqu'à la prochaine minute pleine de l'horloge locale, au moins
/// une milliseconde pour ne pas tourner à vide si le réveil arrive en avance.
fn until_next_minute(now: DateTime) -> Duration {
    let into_minute = Duration::new(now.second() as u64, now.subsec_nanosecond() as u32);
    (Duration::from_secs(60) - into_minute).max(Duration::from_millis(1))
}

impl Home {
    pub fn new(feed: Entity<Feed>, cx: &mut Context<Home>) -> Home {
        cx.observe(&feed, |home, _, cx| {
            home.refresh(cx);
            cx.notify();
        })
        .detach();
        cx.observe_global::<Env>(|home, cx| {
            // Un autre premier jour de la semaine change la semaine affichée.
            home.loaded = None;
            home.refresh(cx);
            cx.notify();
        })
        .detach();
        let mut home = Home {
            scroll: ScrollArea::new("screen-home"),
            feed,
            loaded: None,
            expanded: false,
            expander_focus: cx.focus_handle().tab_stop(true),
            waiting_focus: cx.focus_handle().tab_stop(true),
            _minute: cx.spawn(async move |home, cx| {
                loop {
                    let wait = cx.update(|cx| until_next_minute(cx.global::<Clock>().now()));
                    cx.background_executor().timer(wait).await;
                    let alive = home.update(cx, |home, cx| {
                        home.refresh(cx);
                        cx.notify();
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }),
        };
        home.refresh(cx);
        home
    }

    /// Chaque onglet s'ouvre en haut.
    pub fn scroll_to_top(&self) {
        self.scroll.scroll_to_top();
    }

    /// Ce que l'écran a lu de la base, et la version des données qu'il décrit.
    #[cfg(test)]
    pub(crate) fn loaded_for_test(&self) -> Option<(u64, &WeekStats)> {
        self.loaded.as_ref().map(|l| (l.version, &l.stats))
    }

    /// Relit la base si les données ont changé, si la minute a tourné ou si le
    /// jour a tourné. Une base absente ou illisible laisse ce qu'on avait.
    fn refresh(&mut self, cx: &mut Context<Home>) {
        let now = cx.global::<Clock>().now();
        let version = self.feed.read(cx).data_version();
        let minute = minute_of(now);
        if let Some(loaded) = &self.loaded
            && loaded.version == version
            && loaded.minute == minute
        {
            return;
        }
        let first_weekday = cx.global::<Env>().first_weekday;
        if let Some(stats) = cx
            .global::<Database>()
            .read(|store| store.week_stats(now, first_weekday))
        {
            self.loaded = Some(Loaded {
                version,
                minute,
                stats,
            });
        }
    }

    fn compare_text(compare: Option<Compare>, i18n: &I18n, spoken: bool) -> String {
        let write = |d| {
            if spoken {
                i18n.duration_spoken(d)
            } else {
                i18n.duration(d)
            }
        };
        match compare {
            None => String::new(),
            Some(Compare::Same) => i18n.text(Text::CompareSame),
            Some(Compare::More(d)) => i18n.template(Template::CompareMore {
                duration: &write(d),
            }),
            Some(Compare::Less(d)) => i18n.template(Template::CompareLess {
                duration: &write(d),
            }),
        }
    }

    fn left(view: &HomeView, i18n: &I18n, colors: &Colors) -> gpui::Div {
        // Les infobulles des noms coupés passent sous les trois lignes.
        let lines = BoundsCell::default();
        let mut column = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S3)
            .child(label("home-today", i18n.text(Text::HomeToday), colors))
            .child(duration(
                "home-today-time",
                view.today,
                &DurationStyle::hero(colors),
                i18n,
            ))
            // Trois lignes réservées : le graphique ne descend pas quand le
            // premier jeu du jour arrive.
            .child(
                div()
                    .relative()
                    .min_h(px(57.))
                    .child(today_lines(&view.today_games, &lines, i18n, colors))
                    .child(measure(&lines)),
            )
            .child(week_chart(&view.days, i18n, colors));
        let style = column.style();
        style.flex_grow = Some(1.2);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(360.).into());
        column
    }

    fn right(view: &HomeView, lower: gpui::AnyElement, i18n: &I18n, colors: &Colors) -> gpui::Div {
        let compare = Self::compare_text(view.compare, i18n, false);
        // La ligne est réservée, écrite ou non (DESIGN.md, règle 1).
        let compare_line = div().min_h(px(18.)).when(!compare.is_empty(), |line| {
            let spoken = Self::compare_text(view.compare, i18n, true);
            line.child(
                exposed("home-compare", compare)
                    .aria_label(SharedString::from(spoken))
                    .text_size(type_size::SMALL)
                    .line_height(gpui::relative(type_size::LINE_HEIGHT_TEXT))
                    .text_color(colors.text_secondary),
            )
        });
        let mut column = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S3)
            .child(label("home-week", i18n.text(Text::HomeWeek), colors))
            .child(duration(
                "home-week-time",
                view.week,
                &DurationStyle::display(colors),
                i18n,
            ))
            .child(compare_line)
            .child(lower);
        let style = column.style();
        style.flex_grow = Some(1.);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(320.).into());
        column
    }

    fn top_games(
        &self,
        view: &HomeView,
        top: usize,
        i18n: &I18n,
        colors: &Colors,
        cx: &Context<Home>,
    ) -> gpui::Div {
        let games = &view.week_games;
        let collapsible = games.len() > top;
        let shown = if self.expanded || !collapsible {
            games.len()
        } else {
            top
        };
        let block = div()
            .mt(space::S4)
            .flex()
            .flex_col()
            .child(div().mb(space::S1).child(
                label("home-top", i18n.text(Text::HomeTop), colors).text_size(type_size::SMALL),
            ));
        if games.is_empty() {
            return block.child(
                exposed("home-no-games", i18n.text(Text::HomeNoGames))
                    .pt(space::S2)
                    .max_w(px(640.))
                    .text_size(type_size::BODY)
                    .line_height(gpui::relative(1.5))
                    .text_color(colors.text_secondary),
            );
        }
        let block = block.child(rank_list(&games[..shown], i18n, colors));
        if !collapsible {
            return block;
        }
        let text = if self.expanded {
            i18n.text(Text::HomeCollapse)
        } else {
            i18n.count(Counted::OthersWeek, (games.len() - shown) as u64)
        };
        block.child(div().mt(space::S1).flex().child(expander(
            text,
            self.expanded,
            &self.expander_focus,
            colors,
            cx.listener(|home, _: &ClickEvent, _, cx| {
                home.expanded = !home.expanded;
                if !home.expanded {
                    // La liste se replie : la page revient pour que le bouton reste visible.
                    home.scroll.scroll_to_top();
                }
                cx.notify();
            }),
        )))
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Home>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let clock = cx.global::<Clock>();
        let first_weekday = cx.global::<Env>().first_weekday;
        let now = self.feed.read(cx).now(Instant::now(), clock);
        let stats = match &self.loaded {
            Some(loaded) => loaded.stats.clone(),
            None => WeekStats::empty(clock.now(), first_weekday),
        };
        let view = HomeView::compose(&stats, now.live());
        let top = if window.viewport_size().height < size::HOME_FIVE_GAMES_MIN_HEIGHT {
            4
        } else {
            5
        };
        let i18n = cx.global::<I18n>();
        let lower = if view.first_launch {
            ready_card(
                now.unrecognized(),
                &self.waiting_focus,
                i18n,
                &colors,
                cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Screen::Unrecognized)),
            )
        } else {
            self.top_games(&view, top, i18n, &colors, cx)
                .into_any_element()
        };
        let content = div()
            .w_full()
            .max_w(size::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(size::PAGE_MARGIN)
            .pt(size::PAGE_MARGIN)
            .pb(space::S5)
            .flex()
            .gap(size::COLUMN_GUTTER)
            .child(Self::left(&view, i18n, &colors))
            .child(Self::right(&view, lower, i18n, &colors));
        self.scroll.render(&colors, content)
    }
}
