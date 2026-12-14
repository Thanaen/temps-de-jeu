//! « Fusionner avec… » (design-system.md, planche « Fusionner avec… ») : un
//! menu ancré au « … » de la fiche, le champ de recherche de Jeux sur toute
//! sa largeur, puis les autres jeux dans l'ordre de l'écran Jeux. Le focus
//! arrive dans le champ, taper filtre, les flèches choisissent la ligne,
//! Entrée valide ; Échap vide le champ s'il contient du texte, sinon ferme
//! le menu. Six lignes visibles au plus, puis la liste défile à l'intérieur.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    ClickEvent, Context, Div, FontWeight, InteractiveElement as _, IntoElement, MouseDownEvent,
    ParentElement as _, Pixels, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};
use tdj_store::LibraryGame;

use super::GameSheet;
use super::correct::Popup;
use crate::cover::Covers;
use crate::duration::{DurationStyle, duration};
use crate::i18n::{I18n, Template, Text};
use crate::menu::panel;
use crate::name::{NameStyle, name_label};
use crate::screens::games::{echo, matches};
use crate::scroll::ScrollArea;
use crate::search::{Enter, Escape, ICON_INSET, MoveDown, MoveUp, SearchField};
use crate::shell::{FocusNext, FocusPrevious};
use crate::theme::{Colors, radius, space, type_size};

const WIDTH: Pixels = px(312.);
const ROW_HEIGHT: f32 = 44.;
const VISIBLE_ROWS: usize = 6;
const COVER: f32 = 24.;

pub(in crate::screens::game) struct Merge {
    /// Les autres jeux, du plus joué au moins joué.
    games: Vec<LibraryGame>,
    field: SearchField,
    /// La saisie, telle que la compare `search_key`.
    query: String,
    /// La ligne qu'Entrée choisit, parmi celles que la recherche garde.
    active: usize,
    scroll: ScrollArea,
}

impl Merge {
    pub(super) fn new(
        games: Vec<LibraryGame>,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) -> Merge {
        let field = SearchField::new(window, cx, |sheet: &mut GameSheet, query, cx| {
            if let Some(Popup::Merge(merge)) = &mut sheet.popup {
                merge.query = query;
                merge.active = 0;
                merge.scroll.scroll_to_top();
                cx.notify();
            }
        });
        Merge {
            games,
            field,
            query: String::new(),
            active: 0,
            scroll: ScrollArea::new("merge-list"),
        }
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut gpui::App) {
        self.field.focus_and_select(window, cx);
    }

    fn shown(&self) -> impl Iterator<Item = &LibraryGame> {
        self.games.iter().filter(|game| matches(game, &self.query))
    }

    /// Le jeu qu'Entrée choisirait.
    pub(super) fn chosen(&self) -> Option<LibraryGame> {
        self.shown().nth(self.active).cloned()
    }

    #[cfg(test)]
    pub(super) fn names_for_test(&self) -> Vec<String> {
        self.shown().map(|game| game.name.clone()).collect()
    }

    fn step(&mut self, by: isize) {
        let count = self.shown().count();
        if count > 0 {
            self.active = (self.active as isize + by).clamp(0, count as isize - 1) as usize;
        }
    }

    pub(super) fn element(
        &mut self,
        source: &str,
        colors: &Colors,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) -> impl IntoElement + use<> {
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
        let rows: Vec<gpui::Stateful<Div>> = self
            .shown()
            .enumerate()
            .map(|(index, game)| self.row(index, game, colors, cx))
            .collect();
        let count = rows.len();
        let focused = self
            .shown()
            .nth(self.active)
            .map(|game| (self.active, game.id.0 as u64));
        let list = if count == 0 {
            div()
                .px(space::S2)
                .py(space::S2)
                .text_size(type_size::SMALL)
                .text_color(colors.text_secondary)
                .child(SharedString::from(no_match))
                .into_any_element()
        } else {
            div()
                .id("merge-games")
                .role(Role::ListBox)
                .aria_label(list_label)
                .flex()
                .h(px(ROW_HEIGHT * count.min(VISIBLE_ROWS) as f32))
                .child(self.scroll.render_rows(colors, rows, px(0.), focused))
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
            .capture_action(cx.listener(|sheet, _: &MoveDown, _, cx| {
                if let Some(Popup::Merge(merge)) = &mut sheet.popup {
                    merge.step(1);
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|sheet, _: &MoveUp, _, cx| {
                if let Some(Popup::Merge(merge)) = &mut sheet.popup {
                    merge.step(-1);
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|sheet, _: &Enter, window, cx| {
                let chosen = match &sheet.popup {
                    Some(Popup::Merge(merge)) => merge.chosen(),
                    _ => None,
                };
                if let Some(target) = chosen {
                    sheet.merge_into(target, window, cx);
                }
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|sheet, _: &Escape, window, cx| {
                // Avec du texte, le champ se vide de lui-même.
                let empty = match &sheet.popup {
                    Some(Popup::Merge(merge)) => merge.field.is_empty(cx),
                    _ => true,
                };
                if empty {
                    sheet.close_popup(window, cx);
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
            .capture_action(cx.listener(|sheet, _: &FocusNext, window, cx| {
                sheet.close_popup(window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|sheet, _: &FocusPrevious, window, cx| {
                sheet.close_popup(window, cx);
                cx.stop_propagation();
            }))
            .on_mouse_down_out(cx.listener(|sheet, event: &MouseDownEvent, window, cx| {
                if event.click_count == 1 {
                    sheet.close_popup(window, cx);
                }
            }))
            .child(
                div()
                    .px(space::S2)
                    .pt(space::S1)
                    .flex()
                    .flex_col()
                    .child(
                        div()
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

    fn row(
        &self,
        index: usize,
        game: &LibraryGame,
        colors: &Colors,
        cx: &Context<GameSheet>,
    ) -> gpui::Stateful<Div> {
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
            .on_click(cx.listener(move |sheet, event: &ClickEvent, window, cx| {
                if event.click_count() == 1 {
                    sheet.merge_into(target.clone(), window, cx);
                }
            }))
            .child(cx.global::<Covers>().visual(id, &game.name, COVER, colors))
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
            .child(duration(
                ("merge-time", id.0 as u64),
                game.active,
                &DurationStyle {
                    size: type_size::SMALL,
                    ..DurationStyle::lead(colors, FontWeight::NORMAL)
                },
                i18n,
            ))
    }
}
