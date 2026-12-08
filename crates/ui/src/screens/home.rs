//! Écran d'accueil (T044, T045, FR-010) : combien de temps joué aujourd'hui et
//! cette semaine, et à quoi, sans rien demander.
//!
//! Deux colonnes. À gauche, le temps du jour, ses jeux et le graphique de la
//! semaine. À droite, le temps de la semaine avec son écart en mots, et les
//! jeux les plus joués, ou le bloc « Tout est prêt » tant que rien n'a été
//! mesuré : c'est le même écran à zéro, pas un autre écran (DESIGN.md, règle 5).
//!
//! Les agrégats sont relus à `data_changed` ; le temps du jour et de la
//! semaine avance avec l'état en direct, sans requête.

mod model;
mod parts;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::time::Instant;

use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px, relative,
};
use tdj_store::ReadStore;

use crate::appearance::Appearance;
use crate::banners::{Destination, Go};
use crate::chart::week_chart;
use crate::clock::LocalNow;
use crate::duration::{DurationStyle, duration};
use crate::env::Env;
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::scroll::ScrollArea;
use crate::theme::{Colors, size, space, type_size};

use model::{Compare, HomeView, Stats};
use parts::{expander, label, rank_list, ready_card, small, today_lines};

/// Où l'accueil lit la base, posé une fois au lancement.
pub struct Database(pub Option<PathBuf>);

impl gpui::Global for Database {}

pub struct Home {
    scroll: ScrollArea,
    feed: Entity<Feed>,
    store: Option<ReadStore>,
    stats: Option<Stats>,
    /// Ce que `stats` a lu : version des données et jour.
    loaded: Option<(u64, jiff::civil::Date)>,
    expanded: bool,
    expander_focus: FocusHandle,
    waiting_focus: FocusHandle,
}

/// Sous cette hauteur de fenêtre, l'accueil montre 4 jeux au lieu de 5 : le
/// lien « et N autres jeux » reste visible sans défiler.
const FIVE_GAMES_MIN_HEIGHT: gpui::Pixels = size::HOME_FIVE_GAMES_MIN_HEIGHT;

impl EventEmitter<Destination> for Home {}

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
            store: None,
            stats: None,
            loaded: None,
            expanded: false,
            expander_focus: cx.focus_handle().tab_stop(true),
            waiting_focus: cx.focus_handle().tab_stop(true),
        };
        home.refresh(cx);
        home
    }

    /// Chaque onglet s'ouvre en haut.
    pub fn scroll_to_top(&self) {
        self.scroll.scroll_to_top();
    }

    /// Relit la base si les données ont changé ou si le jour a tourné. La base
    /// est peut-être pas encore créée par l'agent : on réessaie à chaque
    /// passage tant qu'on n'a rien lu.
    fn refresh(&mut self, cx: &mut Context<Home>) {
        let now = LocalNow::now();
        let version = self.feed.read(cx).data_version();
        if self.stats.is_some() && self.loaded == Some((version, now.date)) {
            return;
        }
        if self.store.is_none()
            && let Some(Database(Some(path))) = cx.try_global::<Database>()
            && path.exists()
        {
            self.store = ReadStore::open(path).ok();
        }
        let Some(store) = &self.store else { return };
        let first_weekday = cx.global::<Env>().first_weekday;
        match Stats::load(store, &now, first_weekday) {
            Ok(stats) => {
                self.stats = Some(stats);
                self.loaded = Some((version, now.date));
            }
            Err(e) => eprintln!("temps-de-jeu : lecture des statistiques : {e}"),
        }
    }

    fn view(&self, live: Option<&crate::feed::LiveNow>, env: &Env) -> HomeView {
        let stats = self
            .stats
            .clone()
            .unwrap_or_else(|| Stats::empty(&LocalNow::now(), env.first_weekday));
        HomeView::compose(&stats, live)
    }

    fn compare_text(compare: Option<Compare>, i18n: &I18n) -> String {
        let duration = |ms: i64| {
            tdj_core::format::duration(
                std::time::Duration::from_millis(ms.max(0) as u64),
                i18n.lang(),
            )
        };
        match compare {
            None => String::new(),
            Some(Compare::Same) => i18n.text(Text::CompareSame),
            Some(Compare::More(ms)) => {
                i18n.template(Template::CompareMore, &[("duration", &duration(ms))])
            }
            Some(Compare::Less(ms)) => {
                i18n.template(Template::CompareLess, &[("duration", &duration(ms))])
            }
        }
    }

    fn left(&self, view: &HomeView, i18n: &I18n, colors: &Colors) -> gpui::Div {
        let mut column = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S3)
            .child(label("home-today", i18n.text(Text::HomeToday), colors))
            .child(duration(
                "home-today-time",
                view.today_ms,
                &DurationStyle {
                    size: type_size::HERO,
                    weight: FontWeight::NORMAL,
                    color: colors.text_primary,
                    unit_color: colors.text_secondary,
                    optical: true,
                },
                i18n,
            ))
            // Trois lignes réservées : le graphique ne descend pas quand le
            // premier jeu du jour arrive.
            .child(
                div()
                    .min_h(px(57.))
                    .child(today_lines(&view.today_games, i18n, colors)),
            )
            .child(
                div()
                    .mt(space::S6)
                    .child(week_chart(&view.days, i18n, colors)),
            );
        let style = column.style();
        style.flex_grow = Some(1.2);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(360.).into());
        column
    }

    fn right(view: &HomeView, lower: gpui::AnyElement, i18n: &I18n, colors: &Colors) -> gpui::Div {
        let column = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S3)
            .child(label("home-week", i18n.text(Text::HomeWeek), colors))
            .child(duration(
                "home-week-time",
                view.week_ms,
                &DurationStyle {
                    size: type_size::DISPLAY,
                    weight: FontWeight::NORMAL,
                    color: colors.text_primary,
                    unit_color: colors.text_secondary,
                    optical: true,
                },
                i18n,
            ))
            .child(div().min_h(px(18.)).child(small(
                SharedString::from(Self::compare_text(view.compare, i18n)),
                colors.text_secondary,
            )));
        let mut column = column.child(lower);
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
        let shown = if self.expanded {
            games.len()
        } else {
            top.min(games.len())
        };
        let rest = games.len() - shown.min(games.len());
        let mut block = div()
            .mt(space::S4)
            .flex()
            .flex_col()
            .child(div().mb(space::S1).child(
                label("home-top", i18n.text(Text::HomeTop), colors).text_size(type_size::SMALL),
            ));
        if games.is_empty() {
            return block.child(
                div().pt(space::S2).max_w(px(640.)).child(
                    div()
                        .text_size(type_size::BODY)
                        .line_height(relative(1.5))
                        .text_color(colors.text_secondary)
                        .child(SharedString::from(i18n.text(Text::HomeNoGames))),
                ),
            );
        }
        block = block.child(rank_list(&games[..shown.min(games.len())], i18n, colors));
        if rest > 0 || (self.expanded && games.len() > top) {
            let text = if self.expanded {
                i18n.text(Text::HomeCollapse)
            } else {
                i18n.count(Counted::OthersWeek, rest as u64)
            };
            block = block.child(div().mt(space::S1).flex().child(expander(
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
            )));
        }
        block
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Home>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let env = *cx.global::<Env>();
        let live = self.feed.read(cx).live_now(Instant::now());
        let view = self.view(live.as_ref(), &env);
        let waiting = live.as_ref().map_or(0, |l| l.unrecognized_pending);
        let top = if window.viewport_size().height < FIVE_GAMES_MIN_HEIGHT {
            4
        } else {
            5
        };
        let this = cx.entity().downgrade();
        let go: Go = std::rc::Rc::new(move |to: Destination, _: &mut Window, cx: &mut App| {
            this.update(cx, |_, cx| cx.emit(to)).ok();
        });
        let i18n = cx.global::<I18n>();
        let lower = if view.first_launch {
            ready_card(waiting, &self.waiting_focus, i18n, &colors, &go).into_any_element()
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
            .child(self.left(&view, i18n, &colors))
            .child(Self::right(&view, lower, i18n, &colors));
        self.scroll.render(&colors, content)
    }
}
