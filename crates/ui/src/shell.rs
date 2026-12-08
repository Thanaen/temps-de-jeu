//! Coquille de l'app (T042) : barre d'onglets Accueil / Historique / Jeux et
//! icône Réglages, puis l'écran de l'onglet choisi. La coquille ne défile
//! pas : chaque écran appelle lui-même sa zone qui défile ([`ScrollArea`]),
//! pour garder un en-tête fixe quand il en a un.
//!
//! [`ScrollArea`]: crate::scroll::ScrollArea

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, actions, div, px, relative, svg,
};

use crate::appearance::Appearance;
use crate::focus::focus_ring;
use crate::i18n::{I18n, Text};
use crate::placeholder::Placeholder;
use crate::tab::Tab;
use crate::theme::{Colors, font, motion, radius, size, space, type_size};
use crate::tooltip::tooltip;

actions!(shell, [FocusNext, FocusPrevious]);

const SETTINGS_ICON: &[u8] = include_bytes!("../assets/icons/settings.svg");

pub struct Shell {
    tab: Tab,
    /// Reçoit le focus à l'ouverture : sans lui, GPUI n'enverrait Tab qu'au
    /// nœud racine et rien ne bougerait avant un premier clic.
    root_focus: FocusHandle,
    tab_focus: [FocusHandle; 4],
    screens: [Placeholder; 4],
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Shell {
        // Changer de langue ou de thème : `set_global`, et la coquille se redessine.
        cx.observe_global::<I18n>(|_, cx| cx.notify()).detach();
        cx.observe_global::<Appearance>(|_, cx| cx.notify())
            .detach();
        let root_focus = cx.focus_handle();
        // Le focus est donné, mais l'anneau reste caché jusqu'à une saisie au
        // clavier (`focus_visible`).
        window.focus(&root_focus, cx);
        Shell {
            tab: Tab::Home,
            root_focus,
            tab_focus: Tab::ALL.map(|_| cx.focus_handle().tab_stop(true)),
            screens: Tab::ALL.map(Placeholder::new),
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
            self.screens[tab.index()].scroll_to_top();
            cx.notify();
        }
    }

    /// Ce qu'on atteint au clavier : un onglet ou l'icône. Entrée et Espace
    /// y deviennent un clic (GPUI), sans gestionnaire de touches ici.
    fn target(&self, tab: Tab, colors: &Colors, cx: &Context<Self>) -> Stateful<Div> {
        let ring = focus_ring(colors, colors.bg_app);
        div()
            .id(("shell-target", tab.index()))
            .track_focus(&self.tab_focus[tab.index()])
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius::MD)
            .cursor_pointer()
            .focus_visible(move |style| style.shadow(ring))
            .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| shell.select(tab, cx)))
    }

    /// Un onglet : toute la hauteur de la barre se clique, le libellé de 32 px
    /// porte le focus, le trait de 2 px du bas dit l'onglet actif sans changer
    /// de graisse.
    fn nav_tab(
        &self,
        tab: Tab,
        label: String,
        colors: &Colors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let on = tab == self.tab;
        let group = SharedString::from(format!("tab-{}", tab.index()));
        let text = if on {
            colors.text_primary
        } else {
            colors.text_secondary
        };
        let hover = colors.text_primary;
        div()
            .id(("tab-slot", tab.index()))
            .group(group.clone())
            .relative()
            .h(size::TAB_BAR_HEIGHT)
            .flex()
            .items_center()
            .cursor_pointer()
            .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| shell.select(tab, cx)))
            .when(on, |slot| {
                slot.child(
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
                self.target(tab, colors, cx)
                    .role(Role::Tab)
                    .aria_label(label.clone())
                    .aria_selected(on)
                    .h(size::CONTROL_HEIGHT)
                    .px(space::S2)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(text)
                    .group_hover(group, move |style| style.text_color(hover))
                    .child(SharedString::from(label)),
            )
    }

    fn settings_button(&self, label: String, colors: &Colors, cx: &Context<Self>) -> Stateful<Div> {
        let on = self.tab == Tab::Settings;
        let icon = if on {
            colors.text_primary
        } else {
            colors.text_secondary
        };
        let hover = colors.text_primary;
        let label = SharedString::from(label);
        self.target(Tab::Settings, colors, cx)
            .group("settings")
            .role(Role::Button)
            .aria_label(label.clone())
            .size(size::CONTROL_HEIGHT)
            .when(on, |button| button.bg(colors.bg_raised))
            .hover(|style| style.bg(colors.bg_hover))
            .tooltip_show_delay(motion::TOOLTIP_DELAY)
            .tooltip(tooltip(label))
            .child(
                svg()
                    .data(SETTINGS_ICON)
                    .size(px(18.))
                    .text_color(icon)
                    .group_hover("settings", move |style| style.text_color(hover)),
            )
    }

    fn tab_bar(&self, colors: &Colors, cx: &Context<Self>) -> Div {
        let i18n = cx.global::<I18n>();
        let tabs: Vec<_> = Tab::NAV
            .iter()
            .map(|tab| self.nav_tab(*tab, i18n.text(tab.msg()), colors, cx))
            .collect();
        let nav_label = SharedString::from(i18n.text(Text::NavLabel));
        let settings = self.settings_button(i18n.text(Tab::Settings.msg()), colors, cx);
        div()
            .flex_none()
            .border_b_1()
            .border_color(colors.border_subtle)
            .bg(colors.bg_app)
            .child(
                div()
                    .max_w(size::CONTENT_MAX_WIDTH)
                    .mx_auto()
                    .px(size::PAGE_MARGIN)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("tab-list")
                            .role(Role::TabList)
                            .aria_label(nav_label)
                            .flex()
                            .gap(space::S2)
                            // Le libellé du premier onglet s'aligne sur la marge de la page.
                            .ml(-space::S2)
                            .children(tabs),
                    )
                    .child(settings),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        div()
            .id("shell")
            .track_focus(&self.root_focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.bg_app)
            .font_family(font::TEXT)
            .text_size(type_size::BODY)
            .line_height(relative(type_size::LINE_HEIGHT_TEXT))
            .text_color(colors.text_primary)
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .child(self.tab_bar(&colors, cx))
            .child(self.screens[self.tab.index()].render(cx))
    }
}

#[cfg(test)]
mod tests;
