//! Onglet Jeux (FR-013) : tous les jeux suivis, triés par temps de jeu ou
//! par dernière session, et la recherche par nom (T052).
//!
//! Le bloc d'en-tête (titre, nombre de jeux, recherche, tri et en-têtes de
//! colonnes) reste fixe ; seules les lignes défilent, et seules les lignes visibles
//! sont dessinées (DESIGN.md, règle 31). La liste est relue à `data_changed`.
//! « aujourd'hui » et « hier » changent de sens à minuit : l'écran se
//! réveille chaque minute et se redessine quand le jour a changé.
//!
//! Une ligne s'ouvre d'un clic, ou d'Entrée quand elle a le focus : la fiche
//! du jeu (T054). Au retour, la recherche et la place dans la liste restent,
//! et le focus revient sur la ligne du jeu.
//!
//! Dans le champ de recherche, Bas passe à la première ligne, Entrée ouvre le
//! premier résultat, et Échap, le champ déjà vide, rend le focus à la liste.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    div, px, relative, uniform_list,
};
use jiff::civil::Date;
use tdj_core::format::{NBSP, number, search_key};
use tdj_store::{GameId, LibraryGame, LibraryOrder};

use crate::appearance::Appearance;
use crate::button::secondary_button;
use crate::clock::{Clock, until_next_minute};
use crate::cover::Covers;
use crate::data::Database;
use crate::duration::{DurationStyle, duration};
use crate::feed::Feed;
use crate::focus::inset_focus_ring;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::name::{NameStyle, name_label};
use crate::scroll::ListArea;
use crate::search::{Enter, Escape, MoveDown, SearchField};
use crate::segmented::{Segment, segmented};
use crate::tab::{Screen, Tab};
use crate::text::{exposed, notice, page_title};
use crate::theme::{Colors, radius, size, space, type_size};

/// Largeur de la colonne « Dernière session ».
const LAST_WIDTH: gpui::Pixels = px(140.);
/// Largeur minimale de la colonne « Temps de jeu ».
const TIME_WIDTH: gpui::Pixels = px(96.);
/// Largeur du visuel d'un jeu dans une ligne.
const COVER_WIDTH: f32 = 32.;
/// Place du bouton « … » du menu Corriger, réservée (DESIGN.md, règle 1).
const MORE_WIDTH: gpui::Pixels = px(32.);
/// Le fond du survol d'une ligne déborde d'autant de chaque côté ; le
/// contenu ne bouge pas (design-system.md, « Ligne de jeu »).
const ROW_BLEED: gpui::Pixels = px(12.);
/// Longueur de la saisie redite dans « Aucun jeu ne correspond à … ».
const QUERY_ECHO_CHARS: usize = 24;

struct Loaded {
    version: u64,
    games: Rc<Vec<LibraryGame>>,
}

pub struct Games {
    feed: Entity<Feed>,
    loaded: Option<Loaded>,
    order: LibraryOrder,
    search: SearchField,
    /// La saisie, telle que la compare `search_key` ; vide, tout passe.
    query: String,
    /// Les jeux que la recherche garde : leurs places dans `loaded`, dans
    /// l'ordre du tri. [`Games::filter`] le recalcule après chaque lecture,
    /// tri ou frappe.
    shown: Rc<Vec<usize>>,
    list: ListArea,
    /// Le focus de chaque ligne, par jeu : il suit le jeu quand le tri ou
    /// la recherche le déplacent.
    row_focus: Rc<HashMap<GameId, FocusHandle>>,
    sort_focus: [FocusHandle; 2],
    show_all_focus: FocusHandle,
    /// Le jour du dernier dessin : la date des dernières sessions en dépend.
    today: Date,
    _minute: Task<()>,
}

/// Une ligne ouvre la fiche de son jeu.
impl EventEmitter<Screen> for Games {}

impl Games {
    pub fn new(feed: Entity<Feed>, window: &mut Window, cx: &mut Context<Games>) -> Games {
        cx.observe(&feed, |games, _, cx| games.refresh(cx)).detach();
        let search = SearchField::new(window, cx, Games::set_query);
        let mut games = Games {
            feed,
            loaded: None,
            order: LibraryOrder::default(),
            search,
            query: String::new(),
            shown: Rc::default(),
            list: ListArea::new("screen-games"),
            row_focus: Rc::default(),
            sort_focus: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
            show_all_focus: cx.focus_handle().tab_stop(true),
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

    /// L'onglet s'ouvre en haut, la recherche effacée.
    pub fn enter(&self, window: &mut Window, cx: &mut App) {
        self.list.scroll_to_top();
        self.search.clear(window, cx);
    }

    /// Retour de la fiche de `game` : la recherche et la place dans la liste
    /// restent, et le focus revient sur la ligne du jeu. La liste est relue :
    /// l'agent a pu écrire avant que `data_changed` n'arrive. Un jeu supprimé
    /// ou fusionné entre-temps passe le focus à la ligne qui prend sa place,
    /// ou à la précédente s'il était le dernier. Sans ligne où aller, le
    /// focus va dans le champ de recherche s'il est affiché ; sinon la
    /// coquille le donne à l'onglet.
    pub fn come_back(&mut self, game: GameId, window: &mut Window, cx: &mut Context<Games>) {
        let was = self.shown_games().position(|shown| shown.id == game);
        self.reread(cx);
        let count = self.shown.len();
        let row = self
            .shown_games()
            .position(|shown| shown.id == game)
            .or_else(|| was.map(|was| was.min(count.saturating_sub(1))))
            .unwrap_or(0);
        if !self.focus_row(row, window, cx) && self.has_search(window, cx) {
            self.search.focus_and_select(window, cx);
        }
    }

    /// Les jeux que la recherche garde, dans l'ordre du tri.
    fn shown_games(&self) -> impl Iterator<Item = &LibraryGame> {
        self.loaded
            .iter()
            .flat_map(|l| self.shown.iter().map(move |&i| &l.games[i]))
    }

    /// Montre la ligne `row` et y place le focus ; `false` si elle n'existe
    /// pas.
    fn focus_row(&self, row: usize, window: &mut Window, cx: &mut App) -> bool {
        let Some(focus) = self
            .shown_games()
            .nth(row)
            .and_then(|game| self.row_focus.get(&game.id))
        else {
            return false;
        };
        self.list.reveal(row);
        window.focus(focus, cx);
        true
    }

    /// Ctrl+F ou Cmd+F : le focus dans le champ, son texte sélectionné.
    /// Sans champ, rien ne bouge.
    pub fn focus_search(&self, window: &mut Window, cx: &mut App) {
        if self.has_search(window, cx) {
            self.search.focus_and_select(window, cx);
        }
    }

    /// Le champ se montre dès deux jeux, et reste tant qu'il filtre ou qu'il
    /// a le focus : une fusion pendant une recherche ne doit laisser ni un
    /// filtre sans champ, ni le focus sur un champ disparu.
    fn has_search(&self, window: &Window, cx: &App) -> bool {
        self.count() > 1 || !self.query.is_empty() || self.search.is_focused(window, cx)
    }

    #[cfg(test)]
    pub(crate) fn names_for_test(&self) -> Vec<String> {
        self.shown_games().map(|game| game.name.clone()).collect()
    }

    /// Le focus de la ligne du jeu nommé `name`.
    #[cfg(test)]
    pub(crate) fn row_focus_for_test(&self, name: &str) -> Option<FocusHandle> {
        let game = self
            .loaded
            .as_ref()?
            .games
            .iter()
            .find(|g| g.name == name)?;
        self.row_focus.get(&game.id).cloned()
    }

    #[cfg(test)]
    pub(crate) fn search_for_test(&self) -> SearchField {
        self.search.clone()
    }

    #[cfg(test)]
    pub(crate) fn show_all_focus_for_test(&self) -> FocusHandle {
        self.show_all_focus.clone()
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
        self.reread(cx);
    }

    /// Relit la bibliothèque, même sans `data_changed` ; une base absente
    /// ou illisible laisse ce qu'on avait.
    fn reread(&mut self, cx: &mut Context<Games>) {
        let version = self.feed.read(cx).data_version();
        if let Some(mut games) = cx.global::<Database>().read(|store| store.library()) {
            self.order.sort(&mut games);
            let previous = Rc::clone(&self.row_focus);
            self.row_focus = Rc::new(
                games
                    .iter()
                    .map(|game| {
                        let handle = previous
                            .get(&game.id)
                            .cloned()
                            .unwrap_or_else(|| cx.focus_handle().tab_stop(true));
                        (game.id, handle)
                    })
                    .collect(),
            );
            self.loaded = Some(Loaded {
                version,
                games: Rc::new(games),
            });
            self.filter();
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
        self.filter();
        self.list.scroll_to_top();
        cx.notify();
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Games>) {
        if query == self.query {
            return;
        }
        self.query = query;
        self.filter();
        self.list.scroll_to_top();
        cx.notify();
    }

    /// Recalcule les jeux gardés, après une lecture, un tri ou une frappe.
    fn filter(&mut self) {
        let Some(loaded) = &self.loaded else {
            return;
        };
        self.shown = Rc::new(
            loaded
                .games
                .iter()
                .enumerate()
                .filter(|(_, game)| matches(game, &self.query))
                .map(|(index, _)| index)
                .collect(),
        );
    }

    /// « 9 jeux », ou « 2 sur 9 jeux » pendant une recherche.
    pub(crate) fn count_label(&self, i18n: &I18n) -> String {
        let total = i18n.count(Counted::GamesCount, self.count() as u64);
        if self.query.is_empty() {
            return total;
        }
        i18n.template(Template::GamesFound {
            shown: &number(self.shown.len() as u64, i18n.lang()),
            total: &total,
        })
    }

    /// Le nombre de jeux suivis, recherche ou non.
    fn count(&self) -> usize {
        self.loaded.as_ref().map_or(0, |l| l.games.len())
    }

    fn title_row(&self, colors: &Colors, window: &mut Window, cx: &mut Context<Games>) -> Div {
        let count = self.count();
        let search = self.has_search(window, cx).then(|| {
            let label = cx.global::<I18n>().text(Text::GamesSearchLabel);
            self.search
                .element("games-search", label, colors.bg_app, colors, window, cx)
                .w(size::SEARCH_FIELD_WIDTH)
                // Avant le champ : un geste qui sert ici ne lui parvient pas.
                .capture_action(cx.listener(|games, _: &MoveDown, window, cx| {
                    if games.focus_row(0, window, cx) {
                        cx.stop_propagation();
                    }
                }))
                .capture_action(cx.listener(|games, enter: &Enter, _, cx| {
                    // Ctrl+Entrée ou Cmd+Entrée n'ouvre rien.
                    if enter.secondary {
                        return;
                    }
                    if let Some(first) = games.shown_games().next().map(|game| game.id) {
                        cx.emit(Screen::Game(first, Tab::Games));
                        cx.stop_propagation();
                    }
                }))
                .capture_action(cx.listener(|games, _: &Escape, window, cx| {
                    if games.search.is_empty(cx) && games.focus_row(0, window, cx) {
                        cx.stop_propagation();
                    }
                }))
        });
        let i18n = cx.global::<I18n>();
        let counted = self.count_label(i18n);
        let title = div()
            .flex()
            .items_baseline()
            .gap(space::S3)
            .child(page_title("games-title", i18n.text(Text::TabGames), colors))
            .when(count > 0, |title| {
                title.child(
                    exposed("games-count", counted)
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::S4)
                    .children(search)
                    .children(sort),
            )
    }

    /// À la place des lignes quand la recherche ne garde rien.
    fn no_match(&self, colors: &Colors, cx: &Context<Games>) -> Div {
        let i18n = cx.global::<I18n>();
        let query = echo(&self.search.typed(cx));
        let search = self.search.clone();
        div()
            .pt(space::S4)
            .pl(px(COVER_WIDTH) + space::S4)
            .flex()
            .flex_col()
            .items_start()
            .gap(space::S4)
            .child(notice(
                "games-no-match",
                i18n.template(Template::GamesNoMatch { query: &query }),
                colors.text_secondary,
            ))
            .child(secondary_button(
                "games-show-all",
                i18n.text(Text::GamesShowAll),
                &self.show_all_focus,
                colors.bg_app,
                colors,
                move |_, window, cx| search.clear_and_focus(window, cx),
            ))
    }
}

/// La saisie redite dans « Aucun jeu ne correspond à … » : coupée à
/// [`QUERY_ECHO_CHARS`] caractères, sans espace avant les points de
/// suspension.
pub(crate) fn echo(typed: &str) -> String {
    match typed.char_indices().nth(QUERY_ECHO_CHARS) {
        Some((cut, _)) => format!("{}…", typed[..cut].trim_end()),
        None => typed.to_owned(),
    }
}

/// Le jeu répond à la recherche par son nom ou par celui d'un jeu qu'il a
/// absorbé, sans tenir compte des majuscules, des accents ni des ligatures.
pub(crate) fn matches(game: &LibraryGame, query: &str) -> bool {
    query.is_empty()
        || std::iter::once(&game.name)
            .chain(game.absorbed.iter().map(|absorbed| &absorbed.name))
            .any(|name| search_key(name).contains(query))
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

/// Ce qu'une ligne sait de la liste pour s'ouvrir et passer le focus à ses
/// voisines.
struct RowNav {
    focus: FocusHandle,
    previous: Option<FocusHandle>,
    next: Option<FocusHandle>,
    list: ListArea,
    screen: WeakEntity<Games>,
}

/// Une ligne : visuel, nom (et temps d'avant le suivi), dernière session,
/// temps de jeu. Un clic, ou Entrée quand elle a le focus, ouvre la fiche ;
/// les flèches haut et bas passent à la ligne voisine, même hors de la vue
/// (seules les lignes visibles sont dessinées, Tab ne les atteint pas).
fn game_row(index: usize, game: &LibraryGame, nav: RowNav, today: Date, cx: &App) -> Stateful<Div> {
    let RowNav {
        focus,
        previous,
        next,
        list,
        screen,
    } = nav;
    let colors = Appearance::colors(cx);
    let id = game.id;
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
    let aria = SharedString::from(row_aria(game, &last, i18n));
    let ring = inset_focus_ring(&colors);
    div()
        .id(("games-row", index))
        .role(Role::ListItem)
        .w_full()
        .flex()
        .justify_center()
        .child(
            div()
                .w_full()
                .max_w(size::CONTENT_MAX_WIDTH)
                .px(size::PAGE_MARGIN)
                .child(
                    div()
                        .id(("games-open", index))
                        .role(Role::Link)
                        .aria_label(aria)
                        .track_focus(&focus)
                        .on_key_down(move |event: &KeyDownEvent, window, cx| {
                            let (target, row) = match event.keystroke.key.as_str() {
                                "up" => (previous.as_ref(), index.checked_sub(1)),
                                "down" => (next.as_ref(), Some(index + 1)),
                                _ => return,
                            };
                            if let (Some(target), Some(row)) = (target, row) {
                                list.reveal(row);
                                window.focus(target, cx);
                                cx.stop_propagation();
                            }
                        })
                        .mx(-ROW_BLEED)
                        .px(ROW_BLEED)
                        .rounded(radius::MD)
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.bg_hover))
                        .focus_visible(move |style| style.shadow(ring.clone()))
                        .on_click(move |_: &ClickEvent, _, cx| {
                            screen
                                .update(cx, |_, cx| cx.emit(Screen::Game(id, Tab::Games)))
                                .ok();
                        })
                        .child(
                            columns(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(space::S4)
                                    .child(cx.global::<Covers>().visual(
                                        game.id,
                                        &game.name,
                                        COVER_WIDTH,
                                        &colors,
                                    ))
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
                ),
        )
}

impl Render for Games {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Games>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        self.today = cx.global::<Clock>().now().date();
        let today = self.today;
        let games = self
            .loaded
            .as_ref()
            .map_or_else(|| Rc::new(Vec::new()), |l| Rc::clone(&l.games));
        let shown = Rc::clone(&self.shown);
        let title = self.title_row(&colors, window, cx);
        let no_match = (!games.is_empty() && shown.is_empty()).then(|| self.no_match(&colors, cx));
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
            .child(title)
            .map(|header| {
                if games.is_empty() {
                    header.pb(size::PAGE_MARGIN).child(notice(
                        "games-empty",
                        i18n.text(Text::GamesEmpty),
                        colors.text_secondary,
                    ))
                } else {
                    // Le bloc sans résultat suit le filet des en-têtes, sans
                    // l'écart du bloc d'en-tête.
                    header.child(
                        div()
                            .flex()
                            .flex_col()
                            .child(column_headers(i18n, &colors))
                            .children(no_match),
                    )
                }
            });
        let screen = div().flex_1().min_h_0().flex().flex_col().child(header);
        if shown.is_empty() {
            return screen;
        }
        let row_focus = Rc::clone(&self.row_focus);
        let screen_entity = cx.entity().downgrade();
        let area = self.list.clone();
        let list = uniform_list("games-list", shown.len(), move |range, _, cx| {
            let focus_at = |row: Option<usize>| {
                let index = *shown.get(row?)?;
                row_focus.get(&games[index].id).cloned()
            };
            range
                .filter_map(|row| {
                    let game = &games[shown[row]];
                    let nav = RowNav {
                        focus: row_focus.get(&game.id)?.clone(),
                        previous: focus_at(row.checked_sub(1)),
                        next: focus_at(Some(row + 1)),
                        list: area.clone(),
                        screen: screen_entity.clone(),
                    };
                    Some(game_row(row, game, nav, today, cx))
                })
                .collect()
        })
        .pb(size::PAGE_MARGIN);
        screen.child(
            self.list
                .render(i18n.text(Text::TabGames).into(), &colors, list),
        )
    }
}
