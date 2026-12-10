//! Onglet Jeux (FR-013) : tous les jeux suivis, triés par temps de jeu ou
//! par dernière session. La recherche par nom, le reste de T052, viendra
//! s'ajouter au bloc d'en-tête.
//!
//! Le bloc d'en-tête (titre, nombre de jeux, tri et en-têtes de colonnes)
//! reste fixe ; seules les lignes défilent, et seules les lignes visibles
//! sont dessinées (DESIGN.md, règle 31). La liste est relue à `data_changed`.
//! « aujourd'hui » et « hier » changent de sens à minuit : l'écran se
//! réveille chaque minute et se redessine quand le jour a changé.

#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Context, Div, Entity, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Task, Window, div, px, relative, uniform_list,
};
use jiff::civil::Date;
use tdj_core::format::{NBSP, number};
use tdj_store::{LibraryGame, LibraryOrder};

use crate::appearance::Appearance;
use crate::clock::{Clock, until_next_minute};
use crate::data::Database;
use crate::duration::{DurationStyle, duration};
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::monogram::monogram;
use crate::name::{NameStyle, name_label};
use crate::scroll::ListArea;
use crate::segmented::{Segment, segmented};
use crate::text::exposed;
use crate::theme::{Colors, size, space, type_size};

/// Largeur de la colonne « Dernière session ».
const LAST_WIDTH: gpui::Pixels = px(140.);
/// Largeur minimale de la colonne « Temps de jeu ».
const TIME_WIDTH: gpui::Pixels = px(96.);
/// Largeur du visuel d'un jeu dans une ligne.
const COVER_WIDTH: f32 = 32.;
/// Place du bouton « … » du menu Corriger, réservée (DESIGN.md, règle 1).
const MORE_WIDTH: gpui::Pixels = px(32.);

struct Loaded {
    version: u64,
    games: Rc<Vec<LibraryGame>>,
}

pub struct Games {
    feed: Entity<Feed>,
    loaded: Option<Loaded>,
    order: LibraryOrder,
    list: ListArea,
    sort_focus: [FocusHandle; 2],
    /// Le jour du dernier dessin : la date des dernières sessions en dépend.
    today: Date,
    _minute: Task<()>,
}

impl Games {
    pub fn new(feed: Entity<Feed>, cx: &mut Context<Games>) -> Games {
        cx.observe(&feed, |games, _, cx| games.refresh(cx)).detach();
        let mut games = Games {
            feed,
            loaded: None,
            order: LibraryOrder::default(),
            list: ListArea::new("screen-games"),
            sort_focus: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
            today: cx.global::<Clock>().now().date(),
            _minute: cx.spawn(async move |games, cx| {
                loop {
                    let wait = cx.update(|cx| until_next_minute(cx.global::<Clock>().now()));
                    cx.background_executor().timer(wait).await;
                    let alive = games.update(cx, |games, cx| {
                        if cx.global::<Clock>().now().date() != games.today {
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }),
        };
        games.refresh(cx);
        games
    }

    /// Chaque onglet s'ouvre en haut.
    pub fn scroll_to_top(&self) {
        self.list.scroll_to_top();
    }

    #[cfg(test)]
    pub(crate) fn names_for_test(&self) -> Vec<String> {
        self.loaded
            .as_ref()
            .map(|l| l.games.iter().map(|g| g.name.clone()).collect())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn list_for_test(&self) -> ListArea {
        self.list.clone()
    }

    #[cfg(test)]
    pub(crate) fn sort_focus_for_test(&self) -> [FocusHandle; 2] {
        self.sort_focus.clone()
    }

    /// Relit la base si les données ont changé. Une base absente ou
    /// illisible laisse ce qu'on avait.
    fn refresh(&mut self, cx: &mut Context<Games>) {
        let version = self.feed.read(cx).data_version();
        if self.loaded.as_ref().is_some_and(|l| l.version == version) {
            return;
        }
        if let Some(mut games) = cx.global::<Database>().read(|store| store.library()) {
            self.order.sort(&mut games);
            self.loaded = Some(Loaded {
                version,
                games: Rc::new(games),
            });
            cx.notify();
        }
    }

    fn sort(&mut self, order: LibraryOrder, cx: &mut Context<Games>) {
        if order == self.order {
            return;
        }
        self.order = order;
        if let Some(loaded) = &mut self.loaded {
            order.sort(Rc::make_mut(&mut loaded.games).as_mut_slice());
        }
        self.list.scroll_to_top();
        cx.notify();
    }

    fn title_row(&self, count: usize, colors: &Colors, cx: &Context<Games>) -> Div {
        let i18n = cx.global::<I18n>();
        let title = div()
            .flex()
            .items_baseline()
            .gap(space::S3)
            .child(
                exposed("games-title", i18n.text(Text::TabGames))
                    .role(Role::Heading)
                    .text_size(type_size::TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(relative(1.2))
                    .text_color(colors.text_primary),
            )
            .when(count > 0, |title| {
                title.child(
                    exposed("games-count", i18n.count(Counted::GamesCount, count as u64))
                        .text_size(type_size::SMALL)
                        .text_color(colors.text_secondary),
                )
            });
        let sort = (count > 1).then(|| {
            let segments = [
                (LibraryOrder::Time, Text::GamesSortTime),
                (LibraryOrder::LastSession, Text::GamesSortLast),
            ]
            .into_iter()
            .zip(&self.sort_focus)
            .map(|((value, text), focus)| Segment {
                value,
                label: i18n.text(text),
                focus,
            })
            .collect();
            let games = cx.entity().downgrade();
            div()
                .flex()
                .items_center()
                .gap(space::S3)
                .child(
                    div()
                        .text_size(type_size::SMALL)
                        .text_color(colors.text_secondary)
                        .child(SharedString::from(i18n.text(Text::GamesSortLabel))),
                )
                .child(segmented(
                    "games-sort",
                    i18n.text(Text::GamesSortLabel),
                    segments,
                    self.order,
                    colors,
                    move |order, _, cx| {
                        games.update(cx, |games, cx| games.sort(order, cx)).ok();
                    },
                ))
        });
        div()
            .flex()
            .flex_wrap()
            .justify_between()
            .items_center()
            .gap(space::S4)
            .min_h(size::CONTROL_HEIGHT)
            .child(title)
            .children(sort)
    }
}

/// Les quatre colonnes d'une ligne et des en-têtes : alignées par
/// construction.
fn columns(lead: Div, last: impl IntoElement, time: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(space::S4)
        .child(lead.flex_1().min_w_0())
        .child(div().flex_none().w(MORE_WIDTH))
        .child(div().flex_none().w(LAST_WIDTH).child(last))
        .child(
            div()
                .flex_none()
                .min_w(TIME_WIDTH)
                .flex()
                .justify_end()
                .child(time),
        )
}

/// Les en-têtes de colonnes, alignés sur les lignes.
fn column_headers(i18n: &I18n, colors: &Colors) -> Div {
    let header = |text: Text| {
        div()
            .text_size(type_size::CAPTION)
            .text_color(colors.text_tertiary)
            .child(SharedString::from(i18n.text(text)))
    };
    // Le filet sous les en-têtes reste quand les lignes défilent dessous.
    columns(
        header(Text::GamesColumnGame).pl(px(COVER_WIDTH) + space::S4),
        header(Text::GamesSortLast),
        header(Text::GamesSortTime),
    )
    .pb(space::S2)
    .border_b_1()
    .border_color(colors.border_subtle)
}

/// Le temps d'avant le suivi tel qu'il s'écrit et se lit : la durée
/// entière sous une heure (« 0 h » ne dirait rien), sinon l'heure arrondie.
enum Before {
    Exact(Duration),
    Hours(u64),
}

impl Before {
    fn of(before: Duration) -> Before {
        let minutes = before.as_secs() / 60;
        if minutes < 60 {
            Before::Exact(before)
        } else {
            Before::Hours((minutes + 30) / 60)
        }
    }

    /// « 118 h », « 41 min ».
    fn text(&self, i18n: &I18n) -> String {
        match *self {
            Before::Exact(before) => i18n.duration(before),
            Before::Hours(hours) => format!("{}{NBSP}h", number(hours, i18n.lang())),
        }
    }

    /// « 118 heures », « 41 minutes ».
    fn spoken(&self, i18n: &I18n) -> String {
        match *self {
            Before::Exact(before) => i18n.duration_spoken(before),
            Before::Hours(hours) => i18n.count(Counted::SpokenHours, hours),
        }
    }
}

/// Ce que lit un lecteur d'écran pour une ligne.
fn row_aria(game: &LibraryGame, last: &str, i18n: &I18n) -> String {
    let duration = i18n.duration_spoken(game.active);
    if game.before_tracking.is_zero() {
        i18n.template(Template::GamesRowAria {
            name: &game.name,
            duration: &duration,
            last,
        })
    } else {
        i18n.template(Template::GamesRowAriaBefore {
            name: &game.name,
            duration: &duration,
            last,
            before: &Before::of(game.before_tracking).spoken(i18n),
        })
    }
}

/// Une ligne : visuel, nom (et temps d'avant le suivi), dernière session,
/// temps de jeu.
fn game_row(index: usize, game: &LibraryGame, today: Date, cx: &App) -> Stateful<Div> {
    let colors = Appearance::colors(cx);
    let i18n = cx.global::<I18n>();
    let last = match game.last_session {
        Some(last) => i18n.day_from(last.wall.date(), today),
        None => i18n.text(Text::GamesNever),
    };
    let name = NameStyle {
        size: type_size::LEAD,
        weight: FontWeight::MEDIUM,
        color: colors.text_primary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    };
    let label = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(name_label(("games-name", index), &game.name, name, None))
        .when(!game.before_tracking.is_zero(), |label| {
            label.child(
                div()
                    .text_size(type_size::CAPTION)
                    .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                    .text_color(colors.text_tertiary)
                    .child(SharedString::from(i18n.template(Template::GamesBefore {
                        duration: &Before::of(game.before_tracking).text(i18n),
                    }))),
            )
        });
    div()
        .id(("games-row", index))
        .role(Role::ListItem)
        .aria_label(SharedString::from(row_aria(game, &last, i18n)))
        .w_full()
        .flex()
        .justify_center()
        .child(
            div()
                .w_full()
                .max_w(size::CONTENT_MAX_WIDTH)
                .px(size::PAGE_MARGIN)
                .child(
                    columns(
                        div()
                            .flex()
                            .items_center()
                            .gap(space::S4)
                            .child(monogram(&game.name, COVER_WIDTH, &colors))
                            .child(label),
                        div()
                            .whitespace_nowrap()
                            .text_size(type_size::SMALL)
                            .text_color(colors.text_secondary)
                            .child(SharedString::from(last)),
                        duration(
                            ("games-time", index),
                            game.active,
                            &DurationStyle::lead(&colors, FontWeight::NORMAL),
                            i18n,
                        ),
                    )
                    .py(space::S2)
                    .border_b_1()
                    .border_color(colors.border_subtle),
                ),
        )
}

impl Render for Games {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Games>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        self.today = cx.global::<Clock>().now().date();
        let today = self.today;
        let games = self
            .loaded
            .as_ref()
            .map_or_else(|| Rc::new(Vec::new()), |l| Rc::clone(&l.games));
        let i18n = cx.global::<I18n>();
        let header = div()
            .w_full()
            .max_w(size::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(size::PAGE_MARGIN)
            .pt(space::S6)
            .flex()
            .flex_col()
            .gap(space::S5)
            .child(self.title_row(games.len(), &colors, cx))
            .map(|header| {
                if games.is_empty() {
                    header.pb(size::PAGE_MARGIN).child(
                        exposed("games-empty", i18n.text(Text::GamesEmpty))
                            .max_w(px(640.))
                            .text_size(type_size::BODY)
                            .line_height(relative(1.5))
                            .text_color(colors.text_secondary),
                    )
                } else {
                    header.child(column_headers(i18n, &colors))
                }
            });
        let screen = div().flex_1().min_h_0().flex().flex_col().child(header);
        if games.is_empty() {
            return screen;
        }
        let count = games.len();
        let list = uniform_list("games-list", count, move |range, _, cx| {
            range
                .map(|index| game_row(index, &games[index], today, cx))
                .collect()
        })
        .pb(size::PAGE_MARGIN);
        screen.child(
            self.list
                .render(i18n.text(Text::TabGames).into(), &colors, list),
        )
    }
}
