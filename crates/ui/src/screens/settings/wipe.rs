//! « Effacer toutes les données » (FR-026, T073, design-system.md,
//! « Fenêtre de confirmation ») : « Tout effacer… » ouvre la seule fenêtre
//! de confirmation de l'app, posée sur le reste de l'app voilé. Le focus
//! arrive sur « Annuler » et Tab tourne entre ses deux boutons ; Échap et un
//! clic sur le voile annulent. « Tout effacer » demande l'effacement à
//! l'agent, et un message dit le résultat. Rien à effacer, le bouton est
//! désactivé.

use gpui::{
    AnyElement, ClickEvent, Context, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, point, px,
    relative,
};
use tdj_core::protocol::{Confirmed, Outcome, UiMessage};

use super::{CONTROL_OVERHANG, Settings};
use crate::button::secondary_button;
use crate::commands::{Commands, log};
use crate::data::Database;
use crate::i18n::{I18n, Text};
use crate::menu::panel;
use crate::message::{Notice, Subject};
use crate::shell::{FocusNext, FocusPrevious, FocusSearch, Undo};
use crate::theme::{Colors, space, type_size};

const DIALOG_MAX_WIDTH: f32 = 420.;

pub struct Wiper {
    /// Un jeu ou un programme en base, à la dernière lecture réussie.
    available: bool,
    open: bool,
    /// La demande est partie, sans réponse encore : le bouton est
    /// désactivé.
    busy: bool,
    /// « Tout effacer… », qui reprend le focus après « Annuler ».
    button: FocusHandle,
    /// « Annuler » et « Tout effacer », dans l'ordre de Tab.
    dialog: [FocusHandle; 2],
}

impl Wiper {
    pub fn new(cx: &mut Context<Settings>) -> Wiper {
        let mut wiper = Wiper {
            available: false,
            open: false,
            busy: false,
            button: cx.focus_handle(),
            dialog: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
        };
        wiper.refresh(cx);
        wiper
    }

    /// Une base absente ou illisible laisse l'état d'avant.
    pub fn refresh(&mut self, cx: &mut Context<Settings>) {
        if let Some(available) = cx.global::<Database>().read(|store| store.has_data())
            && available != self.available
        {
            self.available = available;
            cx.notify();
        }
    }

    /// Revenu aux Réglages par un autre chemin, l'écran n'a pas de fenêtre
    /// ouverte.
    pub fn close(&mut self) {
        self.open = false;
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    #[cfg(test)]
    pub fn button_focus(&self) -> &FocusHandle {
        &self.button
    }

    /// « Annuler », puis « Tout effacer ».
    #[cfg(test)]
    pub fn dialog_focus(&self) -> &[FocusHandle; 2] {
        &self.dialog
    }

    pub fn description(&self, i18n: &I18n) -> Vec<String> {
        if self.available {
            vec![
                i18n.text(Text::SettingsWipeWhat),
                i18n.text(Text::SettingsWipeKept),
            ]
        } else {
            vec![i18n.text(Text::SettingsWipeNothing)]
        }
    }

    /// « Tout effacer… ».
    pub fn control(&self, colors: &Colors, cx: &mut Context<Settings>) -> AnyElement {
        let label = cx.global::<I18n>().text(Text::SettingsWipeButton);
        let button = secondary_button("settings-wipe", label, &self.button, colors.bg_app).danger();
        if self.available && !self.busy {
            button.on_click(cx.listener(|settings, _: &ClickEvent, window, cx| {
                settings.wipe.open = true;
                window.focus(&settings.wipe.dialog[0], cx);
                cx.notify();
            }))
        } else {
            button
        }
        .element(colors)
        .mr(CONTROL_OVERHANG)
        .into_any_element()
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Settings>) {
        self.open = false;
        window.focus(&self.button, cx);
        cx.notify();
    }

    /// Envoie la demande ; la réponse dit le message.
    fn confirm(&mut self, cx: &mut Context<Settings>) {
        self.open = false;
        self.busy = true;
        cx.notify();
        let sent = cx.global::<Commands>().send(
            UiMessage::WipeAll {
                request_id: 1,
                confirmed: Confirmed,
            },
            cx,
        );
        cx.spawn(async move |settings, cx| {
            let outcome = sent.await;
            let _ = settings.update(cx, |settings, cx| settings.wipe.answered(outcome, cx));
        })
        .detach();
    }

    /// Effacé, le message remplace tout autre : ce qu'il disait ou
    /// défaisait n'existe plus.
    fn answered(&mut self, outcome: Result<Outcome, String>, cx: &mut Context<Settings>) {
        self.busy = false;
        self.refresh(cx);
        cx.notify();
        log("tout effacer", &outcome);
        let i18n = cx.global::<I18n>();
        let notice = if matches!(outcome, Ok(Outcome::Done { .. })) {
            Notice::Supersede {
                subject: Subject::Wipe,
                text: i18n.text(Text::WipeDone).into(),
            }
        } else {
            Notice::show(Subject::Wipe, i18n.text(Text::WipeRefused))
        };
        cx.emit(notice);
    }

    /// La fenêtre de confirmation sur le voile, si elle est ouverte. Le
    /// voile couvre toute la fenêtre de l'app et retient ses clics.
    pub fn dialog(
        &self,
        colors: &Colors,
        window: &Window,
        cx: &mut Context<Settings>,
    ) -> Option<AnyElement> {
        if !self.open {
            return None;
        }
        let i18n = cx.global::<I18n>();
        let title = i18n.text(Text::WipeTitle);
        let body = [i18n.text(Text::WipeWhat), i18n.text(Text::WipeKept)];
        let last = i18n.text(Text::WipeFinal);
        let description = format!("{} {} {last}", body[0], body[1]);
        let [cancel_focus, confirm_focus] = &self.dialog;
        let cancel = secondary_button(
            "wipe-cancel",
            i18n.text(Text::WipeCancel),
            cancel_focus,
            colors.bg_raised,
        )
        .on_click(cx.listener(|settings, _: &ClickEvent, window, cx| {
            settings.wipe.cancel(window, cx);
        }))
        .element(colors);
        let confirm = secondary_button(
            "wipe-confirm",
            i18n.text(Text::WipeConfirm),
            confirm_focus,
            colors.bg_raised,
        )
        .danger()
        .on_click(cx.listener(|settings, _: &ClickEvent, window, cx| {
            settings.wipe.confirm(cx);
            // L'écran reste sur Réglages, focus au titre, sans anneau.
            window.focus(&settings.title_focus, cx);
        }))
        .element(colors);
        let paragraph = |text: String, color| {
            div()
                .text_size(type_size::SMALL)
                .line_height(relative(1.5))
                .text_color(color)
                .child(SharedString::from(text))
        };
        let panel = panel(colors)
            .id("wipe-dialog")
            .debug_selector(|| "wipe-dialog".to_owned())
            .role(Role::AlertDialog)
            .aria_label(SharedString::from(title.clone()))
            .aria_description(SharedString::from(description))
            .w_full()
            .max_w(px(DIALOG_MAX_WIDTH))
            .p(space::S6)
            .flex()
            .flex_col()
            .gap(space::S5)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S2)
                    .child(
                        div()
                            .mt(px(-4.))
                            .text_size(type_size::LEAD)
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(relative(1.3))
                            .text_color(colors.text_primary)
                            .child(SharedString::from(title)),
                    )
                    .children(body.map(|text| paragraph(text, colors.text_secondary)))
                    .child(paragraph(last, colors.text_primary).font_weight(FontWeight::MEDIUM)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(space::S2)
                    .child(cancel)
                    .child(confirm),
            );
        let viewport = window.viewport_size();
        let veil = div()
            .id("wipe-veil")
            .occlude()
            .w(viewport.width)
            .h(viewport.height)
            .p(space::S6)
            .flex()
            .items_center()
            .justify_center()
            .bg(colors.veil)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|settings, _: &MouseDownEvent, window, cx| {
                    settings.wipe.cancel(window, cx);
                }),
            )
            // Tab tourne entre les deux boutons sans sortir de la fenêtre.
            .capture_action(cx.listener(|settings, _: &FocusNext, window, cx| {
                settings.wipe.step(window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|settings, _: &FocusPrevious, window, cx| {
                settings.wipe.step(window, cx);
                cx.stop_propagation();
            }))
            // Rien d'autre ne se déclenche derrière elle.
            .capture_action(|_: &Undo, _, cx| cx.stop_propagation())
            .capture_action(|_: &FocusSearch, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|settings, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    settings.wipe.cancel(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(panel);
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(
                    deferred(anchored().position(point(px(0.), px(0.))).child(veil))
                        .with_priority(2),
                )
                .into_any_element(),
        )
    }

    /// Deux boutons : Tab et Maj+Tab passent à l'autre.
    fn step(&self, window: &mut Window, cx: &mut Context<Settings>) {
        let next = if self.dialog[0].is_focused(window) {
            &self.dialog[1]
        } else {
            &self.dialog[0]
        };
        window.focus(next, cx);
    }
}

