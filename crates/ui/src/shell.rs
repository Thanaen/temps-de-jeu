//! Coquille de l'app (T042) : barre d'onglets Accueil / Historique / Jeux et
//! icône Réglages, puis l'écran de l'onglet choisi. La coquille ne défile
//! pas : chaque écran appelle lui-même sa zone qui défile ([`ScrollArea`]),
//! pour garder un en-tête fixe quand il en a un.
//!
//! [`ScrollArea`]: crate::scroll::ScrollArea

use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, actions, div, px, relative, svg,
};

use crate::appearance::Appearance;
use crate::banners::{self, Destination, Go, Signals};
use crate::env::Env;
use crate::feed::{Feed, FeedHandle};
use crate::focus::focus_ring;
use crate::i18n::{I18n, Text};
use crate::placeholder::Placeholder;
use crate::screens::home::Home;
use crate::strip::{StripState, live_strip};
use crate::tab::Tab;
use crate::theme::{Colors, font, motion, radius, size, space, type_size};
use crate::tooltip::tooltip;

actions!(shell, [FocusNext, FocusPrevious]);

const SETTINGS_ICON: &[u8] = include_bytes!("../assets/icons/settings.svg");

pub struct Shell {
    tab: Tab,
    /// L'écran des programmes non reconnus, atteint par un lien et non par un
    /// onglet : aucun onglet n'est alors actif.
    unrecognized_open: bool,
    /// Les Réglages ont été ouverts : le lien du démarrage automatique
    /// désactivé a fait son travail (design-system.md, planche « Bandeau »).
    settings_seen: bool,
    /// Reçoit le focus à l'ouverture : sans lui, GPUI n'enverrait Tab qu'au
    /// nœud racine et rien ne bougerait avant un premier clic.
    root_focus: FocusHandle,
    tab_focus: [FocusHandle; 4],
    unrecognized_focus: FocusHandle,
    autostart_focus: FocusHandle,
    feed: Entity<Feed>,
    home: Entity<Home>,
    /// Écrans provisoires indexés par onglet, en attendant les lots suivants (l'emplacement de l'Accueil reste inutilisé : `home` le remplace).
    screens: [Placeholder; 4],
    unrecognized: Placeholder,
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
        let feed = cx.global::<FeedHandle>().0.clone();
        // Le bandeau avance à la seconde : l'entité se notifie, la coquille se redessine.
        cx.observe(&feed, |_, _, cx| cx.notify()).detach();
        let home = cx.new(|cx| Home::new(feed.clone(), cx));
        cx.subscribe(&home, |shell, _, to: &Destination, cx| shell.go(*to, cx))
            .detach();
        Shell {
            tab: Tab::Home,
            unrecognized_open: false,
            settings_seen: false,
            root_focus,
            tab_focus: Tab::ALL.map(|_| cx.focus_handle().tab_stop(true)),
            unrecognized_focus: cx.focus_handle().tab_stop(true),
            autostart_focus: cx.focus_handle().tab_stop(true),
            feed,
            home,
            screens: Tab::ALL.map(|tab| Placeholder::new(tab.index(), tab.msg())),
            unrecognized: Placeholder::new(Tab::ALL.len(), Text::UnrecognizedTitle),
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
        if tab == Tab::Settings {
            self.settings_seen = true;
        }
        if tab != self.tab || self.unrecognized_open {
            self.tab = tab;
            self.unrecognized_open = false;
            self.scroll_to_top(tab, cx);
            cx.notify();
        }
    }

    /// Un lien de l'accueil ou un signal de la fenêtre.
    fn go(&mut self, to: Destination, cx: &mut Context<Self>) {
        match to {
            Destination::Settings => self.select(Tab::Settings, cx),
            Destination::Unrecognized => {
                self.unrecognized_open = true;
                self.unrecognized.scroll_to_top();
                cx.notify();
            }
        }
    }

    fn scroll_to_top(&self, tab: Tab, cx: &mut Context<Self>) {
        match tab {
            Tab::Home => self.home.update(cx, |home, _| home.scroll_to_top()),
            _ => self.screens[tab.index()].scroll_to_top(),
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
        let on = tab == self.tab && !self.unrecognized_open;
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
        let on = self.tab == Tab::Settings && !self.unrecognized_open;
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

    fn tab_bar(&self, signals: &Signals, go: &Go, colors: &Colors, cx: &Context<Self>) -> Div {
        let i18n = cx.global::<I18n>();
        let tabs: Vec<_> = Tab::NAV
            .iter()
            .map(|tab| self.nav_tab(*tab, i18n.text(tab.msg()), colors, cx))
            .collect();
        let nav_label = SharedString::from(i18n.text(Text::NavLabel));
        let settings = self.settings_button(i18n.text(Tab::Settings.msg()), colors, cx);
        let mut right = Vec::new();
        if signals.unrecognized > 0 {
            right.push(banners::unrecognized_link(
                signals.unrecognized,
                &self.unrecognized_focus,
                i18n,
                colors,
                go,
            ));
        }
        if let Some(version) = &signals.update {
            right.push(banners::update_label(version, i18n, colors));
        }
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
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(space::S3)
                            .children(right)
                            .child(settings),
                    ),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let env = *cx.global::<Env>();
        let live = self.feed.read(cx).live_now(Instant::now());
        let signals = Signals::of(live.as_ref(), self.settings_seen);
        let this = cx.entity().downgrade();
        let go: Go = std::rc::Rc::new(move |to: Destination, _: &mut Window, cx: &mut App| {
            this.update(cx, |shell, cx| shell.go(to, cx)).ok();
        });
        let i18n = cx.global::<I18n>();
        let state = match (&live, self.feed.read(cx).is_closed()) {
            (_, true) => StripState::Lost,
            (None, false) => StripState::Waiting,
            (Some(live), false) => live
                .current
                .as_ref()
                .map_or(StripState::Idle, StripState::Playing),
        };
        let strip = live_strip(
            state,
            banners::strip_signals(&signals, &self.autostart_focus, i18n, &colors, &go),
            &env,
            i18n,
            &colors,
        );
        let screen = if self.unrecognized_open {
            self.unrecognized.render(cx).into_any_element()
        } else if self.tab == Tab::Home {
            self.home.clone().into_any_element()
        } else {
            self.screens[self.tab.index()].render(cx).into_any_element()
        };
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
            .child(self.tab_bar(&signals, &go, &colors, cx))
            .child(strip)
            .child(screen)
    }
}

#[cfg(test)]
mod tests;
