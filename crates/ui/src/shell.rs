//! Coquille de l'app (T042) : barre d'onglets Accueil / Historique / Jeux et
//! icône Réglages, puis l'écran de l'onglet choisi. La coquille ne défile
//! pas : chaque écran appelle lui-même sa zone qui défile ([`ScrollArea`]),
//! pour garder un en-tête fixe quand il en a un.
//!
//! [`ScrollArea`]: crate::scroll::ScrollArea

use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, actions, div, px,
    relative, svg,
};

use tdj_core::protocol::{Outcome, UiMessage};

use crate::appearance::Appearance;
use crate::banners;
use crate::button::secondary_button;
use crate::clock::Clock;
use crate::commands::{Commands, log};
use crate::cover::Covers;
use crate::env::Env;
use crate::feed::{Feed, FeedHandle, FeedNow};
use crate::focus::focus_ring;
use crate::i18n::{I18n, Template, Text};
use crate::message::{MessageArea, MessageEvent, Notice, Subject};
use crate::screens::game::GameSheet;
use crate::screens::games::Games;
use crate::screens::history::History;
use crate::screens::home::Home;
use crate::screens::programs::dismissed::Dismissed;
use crate::screens::programs::unrecognized::Unrecognized;
use crate::screens::settings::Settings;
use crate::strip::live_strip;
use crate::tab::{Screen, Tab};
use crate::theme::{Colors, font, radius, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

actions!(shell, [FocusNext, FocusPrevious, FocusSearch, Undo]);

/// Ctrl+F, ou Cmd+F sous macOS : la recherche de l'onglet Jeux.
#[cfg(target_os = "macos")]
const SEARCH_KEY: &str = "cmd-f";
#[cfg(not(target_os = "macos"))]
const SEARCH_KEY: &str = "ctrl-f";

/// Ctrl+Z, ou Cmd+Z sous macOS : défait ce que dit le message affiché.
#[cfg(target_os = "macos")]
pub(crate) const UNDO_KEY: &str = "cmd-z";
#[cfg(not(target_os = "macos"))]
pub(crate) const UNDO_KEY: &str = "ctrl-z";

const SETTINGS_ICON: &[u8] = include_bytes!("../assets/icons/settings.svg");

pub struct Shell {
    screen: Screen,
    /// Les Réglages ont été ouverts : le lien du démarrage automatique
    /// désactivé a fait son travail (design-system.md, planche « Bandeau »).
    settings_seen: bool,
    /// Reçoit le focus à l'ouverture : sans lui, GPUI n'enverrait Tab qu'au
    /// nœud racine et rien ne bougerait avant un premier clic.
    root_focus: FocusHandle,
    tab_focus: [FocusHandle; 4],
    unrecognized_focus: FocusHandle,
    autostart_focus: FocusHandle,
    update_focus: FocusHandle,
    /// « Installer la version X » est envoyé : le bouton attend la réponse.
    installing: bool,
    feed: Entity<Feed>,
    home: Entity<Home>,
    history: Entity<History>,
    games: Entity<Games>,
    game: Entity<GameSheet>,
    settings: Entity<Settings>,
    unrecognized: Entity<Unrecognized>,
    dismissed: Entity<Dismissed>,
    /// Le message en bas à gauche du contenu, que les écrans demandent.
    message: Entity<MessageArea>,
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
        let history = cx.new(|cx| History::new(feed.clone(), cx));
        let games = cx.new(|cx| Games::new(feed.clone(), window, cx));
        let message = cx.new(|cx| MessageArea::new(window, cx));
        let message_button = message.read(cx).button_focus().clone();
        let game = cx.new(|cx| GameSheet::new(feed.clone(), &message, cx));
        let settings = cx.new(|cx| Settings::new(feed.clone(), cx));
        let unrecognized = cx.new(|cx| Unrecognized::new(feed.clone(), message_button, cx));
        let dismissed = cx.new(|cx| Dismissed::new(feed.clone(), cx));
        Shell::route_notices(&settings, cx);
        Shell::route_notices(&unrecognized, cx);
        Shell::route_notices(&dismissed, cx);
        Shell::route_notices(&game, cx);
        // Chaque message revient à l'écran de son sujet.
        cx.subscribe_in(
            &message,
            window,
            |shell, _, event: &MessageEvent, window, cx| match event.subject() {
                Subject::Programs => shell.unrecognized.update(cx, |screen, cx| {
                    screen.message_event(*event, window, cx);
                }),
                Subject::Dismissed => shell.dismissed.update(cx, |screen, cx| {
                    screen.message_event(*event, cx);
                }),
                Subject::Game => shell.game.update(cx, |sheet, cx| {
                    sheet.message_event(*event, window, cx);
                }),
                Subject::InternetAccess | Subject::Export | Subject::Wipe | Subject::Update => {}
            },
        )
        .detach();
        Shell::route_screens(&unrecognized, window, cx);
        Shell::route_screens(&dismissed, window, cx);
        Shell::route_screens(&settings, window, cx);
        Shell::route_screens(&home, window, cx);
        Shell::route_screens(&history, window, cx);
        Shell::route_screens(&games, window, cx);
        // La fiche fermée ne relit plus la base : elle n'émet qu'à l'écran.
        Shell::route_screens(&game, window, cx);
        Shell {
            screen: Screen::Tab(Tab::Home),
            settings_seen: false,
            root_focus,
            tab_focus: Tab::ALL.map(|_| cx.focus_handle().tab_stop(true)),
            unrecognized_focus: cx.focus_handle().tab_stop(true),
            autostart_focus: cx.focus_handle().tab_stop(true),
            update_focus: cx.focus_handle().tab_stop(true),
            installing: false,
            feed,
            home,
            history,
            games,
            game,
            settings,
            unrecognized,
            dismissed,
            message,
        }
    }

    /// Les messages d'un écran vont à la zone des messages.
    fn route_notices<S: EventEmitter<Notice>>(screen: &Entity<S>, cx: &mut Context<Shell>) {
        cx.subscribe(screen, |shell, _, notice: &Notice, cx| {
            shell
                .message
                .update(cx, |message, cx| message.notice(notice, cx));
        })
        .detach();
    }

    /// Les liens d'un écran ouvrent l'écran qu'ils nomment.
    fn route_screens<S: EventEmitter<Screen>>(
        screen: &Entity<S>,
        window: &mut Window,
        cx: &mut Context<Shell>,
    ) {
        cx.subscribe_in(screen, window, |shell, _, to: &Screen, window, cx| {
            shell.open(*to, window, cx);
        })
        .detach();
    }

    /// Raccorde Tab et Maj+Tab, que GPUI ne raccorde pas de lui-même, et
    /// Ctrl+F ou Cmd+F, la recherche de l'onglet Jeux.
    pub fn bind_keys(cx: &mut App) {
        cx.bind_keys([
            gpui::KeyBinding::new("tab", FocusNext, None),
            gpui::KeyBinding::new("shift-tab", FocusPrevious, None),
            gpui::KeyBinding::new(SEARCH_KEY, FocusSearch, None),
            gpui::KeyBinding::new(UNDO_KEY, Undo, None),
        ]);
    }

    #[cfg(test)]
    pub fn message(&self, cx: &App) -> Option<String> {
        self.message.read(cx).text().map(ToString::to_string)
    }

    /// Le bouton du message affiché.
    #[cfg(test)]
    pub fn message_button(&self, cx: &App) -> Option<(String, FocusHandle)> {
        let message = self.message.read(cx);
        message.undo_scope().map(|scope| {
            (
                scope.label(cx.global::<I18n>()),
                message.button_focus().clone(),
            )
        })
    }

    #[cfg(test)]
    pub fn unrecognized(&self) -> &Entity<Unrecognized> {
        &self.unrecognized
    }

    /// Le bouton de l'onglet `tab`, dans la barre de navigation.
    #[cfg(test)]
    pub fn tab_focus(&self, tab: Tab) -> &FocusHandle {
        &self.tab_focus[tab.index()]
    }

    /// Le lien « N programmes non reconnus » de la barre d'onglets.
    #[cfg(test)]
    pub fn unrecognized_link(&self) -> &FocusHandle {
        &self.unrecognized_focus
    }

    #[cfg(test)]
    pub fn dismissed(&self) -> &Entity<Dismissed> {
        &self.dismissed
    }

    #[cfg(test)]
    pub fn game(&self) -> &Entity<GameSheet> {
        &self.game
    }

    #[cfg(test)]
    pub fn games(&self) -> &Entity<Games> {
        &self.games
    }

    #[cfg(test)]
    pub fn settings(&self) -> &Entity<Settings> {
        &self.settings
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn select(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.open(Screen::Tab(tab), window, cx);
    }

    /// Un onglet, un lien de l'accueil ou un signal de la fenêtre.
    pub fn open(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        if screen == Screen::Tab(Tab::Settings) {
            self.settings_seen = true;
        }
        if screen != self.screen {
            let from = std::mem::replace(&mut self.screen, screen);
            let from_sheet = matches!(from, Screen::Game(..));
            if from_sheet {
                self.game.update(cx, |game, _| game.close());
                // Le focus de la fiche ne reste pas dans une vue cachée :
                // l'écran d'arrivée le place, ou l'onglet le prend.
                window.blur(cx);
            }
            if from == Screen::Unrecognized {
                self.unrecognized.update(cx, |screen, _| screen.leave());
            }
            if from == Screen::Tab(Tab::Games) {
                self.games.update(cx, |games, _| games.leave());
            }
            self.enter(screen, from, window, cx);
            if let Screen::Tab(tab) = screen
                && from_sheet
                && window.focused(cx).is_none()
            {
                window.focus(&self.tab_focus[tab.index()], cx);
            }
            cx.notify();
        }
    }

    /// Chaque écran s'ouvre en haut ; Jeux s'ouvre aussi sans recherche, sauf
    /// au retour de la fiche d'un jeu : la recherche et la place dans la
    /// liste survivent à l'aller-retour (design-system.md, « Champ de
    /// recherche »).
    fn enter(&self, screen: Screen, from: Screen, window: &mut Window, cx: &mut Context<Self>) {
        match screen {
            Screen::Tab(Tab::Home) => self.home.update(cx, |home, _| home.scroll_to_top()),
            Screen::Tab(Tab::History) => {
                self.history.update(cx, |history, cx| {
                    if matches!(from, Screen::Game(_, Tab::History)) {
                        history.come_back(window, cx);
                    } else {
                        history.enter();
                    }
                });
            }
            Screen::Tab(Tab::Games) => {
                if let Screen::Game(id, Tab::Games) = from {
                    self.games
                        .update(cx, |games, cx| games.come_back(id, window, cx));
                } else {
                    self.games.update(cx, |games, cx| games.enter(window, cx));
                }
            }
            Screen::Game(id, back) => {
                self.game.update(cx, |game, cx| {
                    game.show(id, back, cx);
                    window.focus(game.back_focus(), cx);
                });
            }
            Screen::Tab(Tab::Settings) => self.settings.update(cx, |settings, cx| {
                if from == Screen::Dismissed {
                    settings.come_back(window, cx);
                } else {
                    settings.enter(cx);
                }
            }),
            // Ouverts d'un lien, au clavier : le focus va au lien de retour,
            // et non sur le lien qui n'est plus dessiné.
            Screen::Unrecognized => self.unrecognized.update(cx, |screen, cx| {
                screen.enter(cx);
                window.focus(screen.back_focus(), cx);
            }),
            Screen::Dismissed => self.dismissed.update(cx, |screen, cx| {
                screen.enter(cx);
                window.focus(screen.back_focus(), cx);
            }),
        }
    }

    /// Le lien du démarrage automatique désactivé se montre jusqu'à ce que les
    /// Réglages aient été ouverts : qui l'a coupé exprès n'est pas relancé
    /// (FR-016).
    fn shows_autostart_link(&self, autostart_disabled: bool) -> bool {
        autostart_disabled && !self.settings_seen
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
            .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                shell.select(tab, window, cx);
            }))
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
        let on = self.screen.tab() == tab;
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
            .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                shell.select(tab, window, cx);
            }))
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
        let on = self.screen.tab() == Tab::Settings;
        let icon = if on {
            colors.text_primary
        } else {
            colors.text_secondary
        };
        let hover = colors.text_primary;
        let label = SharedString::from(label);
        let button = self
            .target(Tab::Settings, colors, cx)
            .group("settings")
            .role(Role::Button)
            .aria_label(label.clone())
            .size(size::CONTROL_HEIGHT)
            .when(on, |button| button.bg(colors.bg_raised))
            .hover(|style| style.bg(colors.bg_hover))
            .child(
                svg()
                    .data(SETTINGS_ICON)
                    .size(px(18.))
                    .text_color(icon)
                    .group_hover("settings", move |style| style.text_color(hover)),
            );
        // Collée à la marge de droite : l'infobulle s'y cale, à droite.
        with_tooltip(button, Anchor::end(), move |_, _| Some(label.clone()))
    }

    fn tab_bar(&self, now: &FeedNow, colors: &Colors, cx: &Context<Self>) -> Div {
        let i18n = cx.global::<I18n>();
        let tabs: Vec<_> = Tab::NAV
            .iter()
            .map(|tab| self.nav_tab(*tab, i18n.text(tab.msg()), colors, cx))
            .collect();
        let nav_label = SharedString::from(i18n.text(Text::NavLabel));
        let settings = self.settings_button(i18n.text(Tab::Settings.msg()), colors, cx);
        let mut right = Vec::new();
        let waiting = now.unrecognized();
        if waiting > 0 {
            right.push(banners::unrecognized_link(
                waiting,
                &self.unrecognized_focus,
                i18n,
                colors,
                cx.listener(|shell, _: &ClickEvent, window, cx| {
                    shell.open(Screen::Unrecognized, window, cx);
                }),
            ));
        }
        if let Some(live) = now.live()
            && let Some(version) = live.update_available.as_deref()
        {
            right.push(if live.update_ready {
                self.update_button(version, colors, cx)
            } else {
                banners::update_label(version, i18n, colors)
            });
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

    /// La version téléchargée : le bouton remplace « Version X disponible ».
    fn update_button(&self, version: &str, colors: &Colors, cx: &Context<Self>) -> AnyElement {
        let label = cx
            .global::<I18n>()
            .template(Template::UpdateInstall { version });
        let button = secondary_button("update-install", label, &self.update_focus, colors.bg_app);
        if self.installing {
            button
        } else {
            button.on_click(cx.listener(|shell, _: &ClickEvent, _, cx| shell.install_update(cx)))
        }
        .element(colors)
        .flex_none()
        .into_any_element()
    }

    /// L'agent lance l'installation et s'arrête ; la fenêtre se ferme, et la
    /// nouvelle version la rouvre.
    fn install_update(&mut self, cx: &mut Context<Self>) {
        self.installing = true;
        cx.notify();
        let sent = cx
            .global::<Commands>()
            .send(UiMessage::InstallUpdate { request_id: 1 }, cx);
        cx.spawn(async move |shell, cx| {
            let outcome = sent.await;
            let _ = shell.update(cx, |shell, cx| {
                log("mise à jour", &outcome);
                if matches!(outcome, Ok(Outcome::Done { .. })) {
                    cx.quit();
                    return;
                }
                shell.installing = false;
                let text = cx.global::<I18n>().text(Text::UpdateRefused);
                shell.message.update(cx, |message, cx| {
                    message.notice(&Notice::show(Subject::Update, text), cx);
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// Ce que le bandeau ajoute au repos : la mesure moins fine, puis le lien
    /// du démarrage automatique, en dernier (ils tiennent tous deux à 820 px).
    fn strip_signals(&self, now: &FeedNow, colors: &Colors, cx: &Context<Self>) -> Vec<AnyElement> {
        let i18n = cx.global::<I18n>();
        let Some(live) = now.live() else {
            return Vec::new();
        };
        let mut signals = Vec::new();
        if live.degraded {
            signals.push(banners::degraded_signal(i18n, colors));
        }
        if self.shows_autostart_link(live.autostart_disabled) {
            signals.push(banners::autostart_link(
                &self.autostart_focus,
                i18n,
                colors,
                cx.listener(|shell, _: &ClickEvent, window, cx| {
                    shell.open(Screen::Tab(Tab::Settings), window, cx);
                }),
            ));
        }
        signals
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let env = *cx.global::<Env>();
        let clock = cx.global::<Clock>();
        let now = self.feed.read(cx).now(Instant::now(), clock);
        let strip = live_strip(
            &now,
            self.strip_signals(&now, &colors, cx),
            clock,
            &env,
            cx.global::<I18n>(),
            &colors,
            cx.global::<Covers>(),
        );
        let screen = match self.screen {
            Screen::Tab(Tab::Home) => self.home.clone().into_any_element(),
            Screen::Tab(Tab::History) => self.history.clone().into_any_element(),
            Screen::Tab(Tab::Games) => self.games.clone().into_any_element(),
            Screen::Tab(Tab::Settings) => self.settings.clone().into_any_element(),
            Screen::Unrecognized => self.unrecognized.clone().into_any_element(),
            Screen::Dismissed => self.dismissed.clone().into_any_element(),
            Screen::Game(..) => self.game.clone().into_any_element(),
        };
        div()
            .id("shell")
            .track_focus(&self.root_focus)
            .relative()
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
            .on_action(cx.listener(|shell, _: &Undo, _, cx| {
                shell.message.update(cx, |message, cx| message.undo(cx));
            }))
            .on_action(cx.listener(|shell, _: &FocusSearch, window, cx| {
                if shell.screen == Screen::Tab(Tab::Games) {
                    shell
                        .games
                        .update(cx, |games, cx| games.focus_search(window, cx));
                }
            }))
            .child(self.tab_bar(&now, &colors, cx))
            .child(strip)
            .child(screen)
            .child(self.message.clone())
    }
}

#[cfg(test)]
mod tests;
