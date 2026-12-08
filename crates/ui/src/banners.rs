//! Signaux discrets dans la fenêtre (T046) : ils informent sans interrompre et
//! n'envoient jamais de notification.
//!
//! - programmes non reconnus en attente (FR-009), lien dans la barre d'onglets ;
//! - démarrage automatique désactivé depuis l'OS (FR-016), lien dans le
//!   bandeau au repos, qui disparaît une fois les Réglages ouverts ;
//! - « Mesure moins fine sur ce système » (FR-056), dans le bandeau au repos ;
//! - nouvelle version (FR-038), à côté de l'icône des Réglages : le pied des
//!   Réglages des maquettes viendra avec cet écran.
//!
//! Chaque lien reçoit son écouteur de la coquille (`cx.listener`).

use gpui::{
    AnyElement, App, ClickEvent, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};

use crate::i18n::{Counted, I18n, Template, Text};
use crate::icon::Icon;
use crate::link::text_link;
use crate::theme::{Colors, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

/// « 2 programmes non reconnus » : dans la barre d'onglets, à gauche des Réglages.
pub fn unrecognized_link(
    count: u32,
    focus: &FocusHandle,
    i18n: &I18n,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    text_link(
        "signal-unrecognized",
        i18n.count(Counted::UnrecognizedPrograms, u64::from(count)),
        Icon::ChevronRight,
        focus,
        colors.bg_app,
        colors,
        on_click,
    )
    .flex_none()
    .into_any_element()
}

/// « Version 0.2.0 disponible » : un texte, jamais une notification (FR-038).
pub fn update_label(version: &str, i18n: &I18n, colors: &Colors) -> AnyElement {
    let text = SharedString::from(i18n.template(Template::UpdateAvailable { version }));
    div()
        .id("signal-update")
        .role(Role::Label)
        .aria_label(text.clone())
        .flex_none()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::NORMAL)
        .text_color(colors.text_secondary)
        .child(text)
        .into_any_element()
}

/// « Mesure moins fine sur ce système », avec l'infobulle qui dit pourquoi.
pub fn degraded_signal(i18n: &I18n, colors: &Colors) -> AnyElement {
    let text = SharedString::from(i18n.text(Text::SignalDegraded));
    let tip = SharedString::from(i18n.text(Text::SignalDegradedTip));
    let signal = div()
        .id("signal-degraded")
        .role(Role::Label)
        .aria_label(text.clone())
        .aria_description(tip.clone())
        .flex_none()
        .flex()
        .items_center()
        .gap(space::S1)
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .text_color(colors.text_secondary)
        .child(Icon::Help.element(px(14.), colors.text_secondary))
        .child(text);
    with_tooltip(signal, Anchor::start(), move |_, _| Some(tip.clone())).into_any_element()
}

/// « Lancement au démarrage désactivé » : mène aux Réglages.
pub fn autostart_link(
    focus: &FocusHandle,
    i18n: &I18n,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    text_link(
        "signal-autostart",
        i18n.text(Text::SignalAutostart),
        Icon::ChevronRight,
        focus,
        colors.bg_surface,
        colors,
        on_click,
    )
    .flex_none()
    .into_any_element()
}
