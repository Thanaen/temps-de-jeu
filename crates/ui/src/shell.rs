//! Coquille de l'app (T042) : barre d'onglets Accueil / Historique / Jeux,
//! icône Réglages, et la zone qui défile d'un bloc sous la barre. Les écrans
//! des lots suivants prennent la place du contenu provisoire de chaque onglet.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, BoxShadow, ClickEvent, Context, FocusHandle, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled as _, Window, actions,
    div, point, px, svg,
};

use std::rc::Rc;

use crate::env::Env;
use crate::i18n::{I18n, msg};
use crate::scrollbar::{ScrollbarState, scroll_area};
use crate::theme::{Colors, font, motion, radius, size, space, type_size};

actions!(shell, [FocusNext, FocusPrevious]);

const SETTINGS_ICON: &[u8] = include_bytes!("../assets/icons/settings.svg");

/// Les écrans de premier niveau : trois onglets, plus les Réglages en icône.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    History,
    Games,
    Settings,
}

impl Tab {
    const NAV: [Tab; 3] = [Tab::Home, Tab::History, Tab::Games];
    const ALL: [Tab; 4] = [Tab::Home, Tab::History, Tab::Games, Tab::Settings];

    fn label(self) -> &'static str {
        match self {
            Tab::Home => msg::TAB_HOME,
            Tab::History => msg::TAB_HISTORY,
            Tab::Games => msg::TAB_GAMES,
            Tab::Settings => msg::TAB_SETTINGS,
        }
    }

    fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

pub struct Shell {
    colors: Colors,
    i18n: Rc<I18n>,
    tab: Tab,
    focus: [FocusHandle; 4],
    scroll: ScrollHandle,
    scrollbar: ScrollbarState,
}

impl Shell {
    pub fn new(cx: &mut Context<Self>) -> Shell {
        Shell {
            colors: Colors::dark(),
            i18n: Rc::new(I18n::new(cx.global::<Env>().lang)),
            tab: Tab::Home,
            focus: [(); 4].map(|()| cx.focus_handle().tab_stop(true)),
            scroll: ScrollHandle::new(),
            scrollbar: ScrollbarState::default(),
        }
    }

    /// Raccorde Tab et Maj+Tab : GPUI ne le fait pas de lui-même.
    pub fn bind_keys(cx: &mut App) {
        cx.bind_keys([
            gpui::KeyBinding::new("tab", FocusNext, None),
            gpui::KeyBinding::new("shift-tab", FocusPrevious, None),
        ]);
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn select(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab != self.tab {
            self.tab = tab;
            // Chaque onglet s'ouvre en haut.
            self.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }
    }

    /// Un onglet ou l'icône : la même cible au clavier, à la souris.
    fn target(&self, tab: Tab, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let focus = &self.focus[tab.index()];
        let ring = focus_ring(&self.colors);
        div()
            .id(("shell-target", tab.index()))
            .track_focus(focus)
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius::MD)
            .cursor_pointer()
            .focus_visible(move |style: StyleRefinement| style.shadow(ring))
            .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| shell.select(tab, cx)))
            .on_key_down(cx.listener(move |shell, event: &KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    shell.select(tab, cx);
                    cx.stop_propagation();
                }
            }))
    }

    fn nav_tab(&self, tab: Tab, cx: &mut Context<Self>) -> gpui::Div {
        let colors = &self.colors;
        let on = tab == self.tab;
        let text = if on {
            colors.text_primary
        } else {
            colors.text_secondary
        };
        // Le trait de 2 px du bas dit l'onglet actif sans changer de graisse.
        div()
            .relative()
            .h(size::TAB_BAR_HEIGHT)
            .flex()
            .items_center()
            .when(on, |tab| {
                tab.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(2.))
                        .bg(colors.text_primary),
                )
            })
            .child(
                self.target(tab, cx)
                    .h(size::CONTROL_HEIGHT)
                    .px(space::S2)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(text)
                    .hover(|s| s.text_color(colors.text_primary))
                    .child(SharedString::from(self.i18n.text(tab.label()))),
            )
    }

    fn settings_button(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = &self.colors;
        let on = self.tab == Tab::Settings;
        let label = SharedString::from(self.i18n.text(msg::TAB_SETTINGS));
        let tip = label.clone();
        let tip_colors = (colors.bg_raised, colors.border_strong, colors.text_primary);
        self.target(Tab::Settings, cx)
            .size(size::CONTROL_HEIGHT)
            .text_color(if on {
                colors.text_primary
            } else {
                colors.text_secondary
            })
            .when(on, |d| d.bg(colors.bg_raised))
            .hover(|s| s.bg(colors.bg_hover).text_color(colors.text_primary))
            .tooltip_show_delay(motion::TOOLTIP_DELAY)
            .tooltip(move |_, cx| {
                cx.new(|_| Tooltip {
                    text: tip.clone(),
                    colors: tip_colors,
                })
                .into()
            })
            .child(svg().data(SETTINGS_ICON).size(px(18.)).text_color(if on {
                colors.text_primary
            } else {
                colors.text_secondary
            }))
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> gpui::Div {
        let colors = &self.colors;
        let tabs: Vec<_> = Tab::NAV.iter().map(|tab| self.nav_tab(*tab, cx)).collect();
        div()
            .flex_none()
            .border_b_1()
            .border_color(colors.border_subtle)
            .bg(colors.bg_app)
            .child(
                div()
                    .id("tab-bar")
                    .max_w(size::CONTENT_MAX_WIDTH)
                    .mx_auto()
                    .px(size::PAGE_MARGIN)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .gap(space::S2)
                            // Le libellé du premier onglet s'aligne sur la marge de la page.
                            .ml(-space::S2)
                            .children(tabs),
                    )
                    .child(self.settings_button(cx)),
            )
    }

    /// Contenu provisoire : le titre de l'écran. Chaque lot le remplace.
    fn page(&self) -> gpui::Div {
        div()
            .max_w(size::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(size::PAGE_MARGIN)
            .pt(space::S6)
            .pb(size::PAGE_MARGIN)
            .child(
                div()
                    .text_size(type_size::TITLE)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .line_height(gpui::relative(1.2))
                    .text_color(self.colors.text_primary)
                    .child(SharedString::from(self.i18n.text(self.tab.label()))),
            )
    }
}

/// Anneau de focus : deux ombres étalées, 2 px de la couleur du fond puis
/// 2 px de `focus_ring` (design-system.md, section 4).
fn focus_ring(colors: &Colors) -> Vec<BoxShadow> {
    let shadow = |color: Hsla, spread: gpui::Pixels| BoxShadow {
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: spread,
        inset: false,
    };
    vec![
        shadow(colors.focus_ring.into(), size::FOCUS_GAP + size::FOCUS_RING),
        shadow(colors.bg_app.into(), size::FOCUS_GAP),
    ]
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab_bar = self.tab_bar(cx);
        let page = self.page();
        div()
            .id("shell")
            .size_full()
            .flex()
            .flex_col()
            .bg(self.colors.bg_app)
            .font_family(font::TEXT)
            .text_size(type_size::BODY)
            .line_height(gpui::relative(type_size::LINE_HEIGHT_TEXT))
            .text_color(self.colors.text_primary)
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .child(tab_bar)
            .child(scroll_area(
                &self.scroll,
                &self.scrollbar,
                &self.colors,
                page,
            ))
    }
}

/// Infobulle de l'icône Réglages : elle la nomme, puisque l'icône n'a pas de
/// libellé visible.
struct Tooltip {
    text: SharedString,
    colors: (gpui::Rgba, gpui::Rgba, gpui::Rgba),
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (background, border, text) = self.colors;
        div()
            .px(space::S2)
            .py(space::S1)
            .rounded(radius::MD)
            .border_1()
            .border_color(border)
            .bg(background)
            .text_color(text)
            .font_family(font::TEXT)
            .text_size(type_size::SMALL)
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(0.4),
                offset: point(px(0.), px(4.)),
                blur_radius: px(12.),
                spread_radius: px(0.),
                inset: false,
            }])
            .child(self.text.clone())
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, VisualTestContext};
    use tdj_core::format::Lang;

    use super::*;

    fn open(cx: &mut TestAppContext) -> (gpui::Entity<Shell>, &mut VisualTestContext) {
        cx.update(|cx| {
            cx.set_global(Env {
                lang: Lang::Fr,
                reduce_motion: false,
            });
            Shell::bind_keys(cx);
        });
        cx.add_window_view(|_, cx| Shell::new(cx))
    }

    #[gpui::test]
    fn the_app_opens_on_the_home_tab(cx: &mut TestAppContext) {
        let (shell, cx) = open(cx);
        assert_eq!(shell.read_with(cx, |shell, _| shell.tab()), Tab::Home);
    }

    #[gpui::test]
    fn tab_and_enter_walk_through_the_tabs(cx: &mut TestAppContext) {
        let (shell, cx) = open(cx);
        let focus = shell.read_with(cx, |shell, _| shell.focus[Tab::Home.index()].clone());
        cx.update(|window, cx| window.focus(&focus, cx));
        cx.simulate_keystrokes("tab enter");
        assert_eq!(shell.read_with(cx, |shell, _| shell.tab()), Tab::History);
        cx.simulate_keystrokes("tab space");
        assert_eq!(shell.read_with(cx, |shell, _| shell.tab()), Tab::Games);
        cx.simulate_keystrokes("tab enter");
        assert_eq!(shell.read_with(cx, |shell, _| shell.tab()), Tab::Settings);
        cx.simulate_keystrokes("shift-tab shift-tab enter");
        assert_eq!(shell.read_with(cx, |shell, _| shell.tab()), Tab::History);
    }

    #[gpui::test]
    fn a_new_tab_opens_scrolled_to_the_top(cx: &mut TestAppContext) {
        let (shell, cx) = open(cx);
        shell.update(cx, |shell, _| {
            shell.scroll.set_offset(point(px(0.), px(-120.)));
        });
        shell.update(cx, |shell, cx| shell.select(Tab::Games, cx));
        let offset = shell.read_with(cx, |shell, _| shell.scroll.offset());
        assert_eq!(offset.y, px(0.));
    }
}
