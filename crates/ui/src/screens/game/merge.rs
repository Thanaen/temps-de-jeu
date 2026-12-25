//! « Fusionner avec… » (design-system.md, planche « Fusionner avec… ») : un
//! menu ancré au « … » de la fiche, le champ de recherche de Jeux sur toute
//! sa largeur, puis les autres jeux dans l'ordre de l'écran Jeux. Le focus
//! arrive dans le champ, taper filtre, les flèches choisissent la ligne,
//! Entrée valide ; Échap vide le champ s'il contient du texte, sinon ferme
//! le menu. Six lignes visibles au plus, puis la liste défile à l'intérieur ;
//! seules les lignes visibles sont dessinées (docs/perf/menu-corriger.md).
//!
//! La fiche l'ouvre et le ferme ; il lui dit le jeu choisi, ou qu'il se
//! ferme ([`MergeEvent`]).

use std::ops::Range;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Div, EventEmitter, FontWeight, InteractiveElement as _, IntoElement,
    MouseDownEvent, ParentElement as _, Pixels, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, uniform_list,
};
use tdj_store::LibraryGame;

use crate::appearance::Appearance;
use crate::cover::Covers;
use crate::duration::{DurationStyle, duration};
use crate::i18n::{I18n, Template, Text};
use crate::menu::panel;
use crate::name::{NameStyle, name_label};
use crate::scroll::ListArea;
use crate::search::{Enter, Escape, ICON_INSET, MoveDown, MoveUp, SearchField, echo, matches};
use crate::shell::{FocusNext, FocusPrevious};
use crate::theme::{Colors, radius, space, type_size};

const WIDTH: Pixels = px(312.);
const ROW_HEIGHT: f32 = 44.;
const VISIBLE_ROWS: usize = 6;
const COVER: f32 = 24.;

/// Ce que « Fusionner avec… » dit à la fiche.
pub(super) enum MergeEvent {
    /// Le jeu avec qui fusionner.
    Chosen(LibraryGame),
    /// Échap le champ vide, Tab ou un clic ailleurs : il se ferme.
    Dismissed,
}

pub(super) struct MergePicker {
    /// Le jeu de la fiche, que nomme le titre.
    source: String,
    /// Les autres jeux, du plus joué au moins joué.
    games: Vec<LibraryGame>,
    field: SearchField,
    /// La saisie, telle que la compare `search_key`.
    query: String,
    /// Les jeux que la recherche garde : leurs places dans `games`.
    shown: Vec<usize>,
    /// La ligne qu'Entrée choisit, parmi celles que la recherche garde.
    active: usize,
    list: ListArea,
}

impl EventEmitter<MergeEvent> for MergePicker {}

impl MergePicker {
    pub(super) fn new(
        source: String,
        games: Vec<LibraryGame>,
        window: &mut Window,
        cx: &mut Context<MergePicker>,
    ) -> MergePicker {
        let field = SearchField::new(window, cx, |picker: &mut MergePicker, query, cx| {
            picker.query = query;
            picker.filter();
            picker.active = 0;
            picker.list.scroll_to_top();
            cx.notify();
        });
        MergePicker {
            source,
            shown: (0..games.len()).collect(),
            games,
            field,
            query: String::new(),
            active: 0,
            list: ListArea::new("merge-list"),
        }
    }

    #[cfg(test)]
    pub(super) fn source_for_test(&self) -> &str {
        &self.source
    }

    /// Le nom du jeu de la fiche, que le titre dit.
    pub(super) fn set_source(&mut self, source: String) {
        self.source = source;
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut App) {
        self.field.focus_and_select(window, cx);
    }

    /// Recalcule les jeux gardés, après une frappe.
    fn filter(&mut self) {
        self.shown = (0..self.games.len())
            .filter(|&index| matches(&self.games[index], &self.query))
            .collect();
    }

    /// Le jeu qu'Entrée choisirait.
    fn chosen(&self) -> Option<LibraryGame> {
        let index = *self.shown.get(self.active)?;
        Some(self.games[index].clone())
    }

    #[cfg(test)]
    pub(super) fn names_for_test(&self) -> Vec<String> {
        self.shown
            .iter()
            .map(|&index| self.games[index].name.clone())
            .collect()
    }

    fn step(&mut self, by: isize) {
        let count = self.shown.len();
        if count > 0 {
            self.active = (self.active as isize + by).clamp(0, count as isize - 1) as usize;
            self.list.reveal(self.active);
        }
    }

    /// Les lignes `range`, celles que la liste montre.
    fn rows(&self, range: Range<usize>, cx: &Context<MergePicker>) -> Vec<Stateful<Div>> {
        let colors = Appearance::colors(cx);
        range
            .filter_map(|row| {
                let game = &self.games[*self.shown.get(row)?];
                Some(self.row(row, game, &colors, cx))
            })
            .collect()
    }

    fn row(
        &self,
        index: usize,
        game: &LibraryGame,
        colors: &Colors,
        cx: &Context<MergePicker>,
    ) -> Stateful<Div> {
        let i18n = cx.global::<I18n>();
        let id = game.id;
        let target = game.clone();
        let hover = colors.bg_hover;
        let selector = format!("merge-row-{}", id.0);
        div()
            .id(("merge-row", id.0 as u64))
            .debug_selector(move || selector.clone())
            .role(Role::ListBoxOption)
            .aria_label(SharedString::from(game.name.clone()))
            .aria_selected(index == self.active)
            // `uniform_list` n'étire pas ses lignes.
            .w_full()
            .h(px(ROW_HEIGHT))
            // La jaquette s'aligne sur la loupe du champ, au-dessus : même
            // retrait, plus le contour du champ.
            .pl(ICON_INSET + px(1.))
            .pr(space::S2)
            .flex()
            .items_center()
            .gap(space::S3)
            .rounded(radius::MD)
            .cursor_pointer()
            .when(index == self.active, |row| row.bg(hover))
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                if event.click_count() == 1 {
                    cx.emit(MergeEvent::Chosen(target.clone()));
                }
            }))
            .child({
                let selector = format!("merge-cover-{}", id.0);
                cx.global::<Covers>()
                    .visual(id, &game.name, COVER, colors)
                    .debug_selector(move || selector.clone())
            })
            .child(name_label(
                ("merge-name", id.0 as u64),
                &game.name,
                NameStyle {
                    size: type_size::SMALL,
                    weight: FontWeight::MEDIUM,
                    color: colors.text_primary,
                    line_height: type_size::LINE_HEIGHT_TEXT,
                },
                None,
            ))
            .child({
                let selector = format!("merge-time-{}", id.0);
                duration(
                    ("merge-time", id.0 as u64),
                    game.active,
                    &DurationStyle {
                        size: type_size::SMALL,
                        ..DurationStyle::lead(colors, FontWeight::NORMAL)
                    },
                    i18n,
                )
                .debug_selector(move || selector.clone())
            })
    }
}

impl Render for MergePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<MergePicker>) -> impl IntoElement {
        let colors = &Appearance::colors(cx);
        let source = self.source.as_str();
        let i18n = cx.global::<I18n>();
        let title = i18n.template(Template::GameMergeTitle { name: source });
        let aria = SharedString::from(i18n.template(Template::GameMergeAria { name: source }));
        let caption = i18n.text(Text::GameMergeCaption);
        let search_label = i18n.text(Text::GamesSearchLabel);
        let list_label = SharedString::from(i18n.text(Text::MergeList));
        let typed = self.field.typed(cx);
        let no_match = i18n.template(Template::GamesNoMatch {
            query: &echo(&typed),
        });
        let count = self.shown.len();
        let list = if count == 0 {
            div()
                .px(space::S2)
                .py(space::S2)
                .text_size(type_size::SMALL)
                .text_color(colors.text_secondary)
                .child(SharedString::from(no_match))
                .into_any_element()
        } else {
            let rows = uniform_list(
                "merge-games",
                count,
                cx.processor(|picker, range, _, cx| picker.rows(range, cx)),
            );
            div()
                .debug_selector(|| "merge-games".to_owned())
                .flex()
                .h(px(ROW_HEIGHT * count.min(VISIBLE_ROWS) as f32))
                .child(
                    self.list
                        .render(list_label, colors, rows)
                        .role(Role::ListBox),
                )
                .into_any_element()
        };
        let field = self
            .field
            .element(
                "merge-search",
                search_label,
                colors.bg_raised,
                colors,
                window,
                cx,
            )
            .w_full()
            .capture_action(cx.listener(|picker, _: &MoveDown, _, cx| {
                picker.step(1);
                cx.notify();
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|picker, _: &MoveUp, _, cx| {
                picker.step(-1);
                cx.notify();
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|picker, _: &Enter, _, cx| {
                if let Some(target) = picker.chosen() {
                    cx.emit(MergeEvent::Chosen(target));
                }
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|picker, _: &Escape, _, cx| {
                // Avec du texte, le champ se vide de lui-même.
                if picker.field.is_empty(cx) {
                    cx.emit(MergeEvent::Dismissed);
                    cx.stop_propagation();
                }
            }));
        panel(colors)
            .id("merge-dialog")
            .debug_selector(|| "merge-dialog".to_owned())
            .role(Role::Dialog)
            .aria_label(aria)
            .w(WIDTH)
            .p(space::S2)
            .flex()
            .flex_col()
            .gap(space::S2)
            // Comme un menu : Tab et Maj+Tab le ferment, le focus rendu au
            // « … ».
            .capture_action(cx.listener(|_, _: &FocusNext, _, cx| {
                cx.emit(MergeEvent::Dismissed);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|_, _: &FocusPrevious, _, cx| {
                cx.emit(MergeEvent::Dismissed);
                cx.stop_propagation();
            }))
            .on_mouse_down_out(cx.listener(|_, event: &MouseDownEvent, _, cx| {
                if event.click_count == 1 {
                    cx.emit(MergeEvent::Dismissed);
                }
            }))
            .child(
                div()
                    // Dans la colonne des jaquettes et de la loupe.
                    .ml(ICON_INSET + px(1.))
                    .mr(space::S2)
                    .pt(space::S1)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .debug_selector(|| "merge-title".to_owned())
                            .text_size(type_size::CAPTION)
                            .text_color(colors.text_secondary)
                            .child(SharedString::from(title)),
                    )
                    .child(
                        div()
                            .debug_selector(|| "merge-caption".to_owned())
                            .text_size(type_size::CAPTION)
                            .text_color(colors.text_tertiary)
                            .child(SharedString::from(caption)),
                    ),
            )
            .child(field)
            .child(list)
    }
}
