//! Signaux discrets dans la fenêtre (T046) : ils informent sans interrompre et
//! n'envoient jamais de notification.
//!
//! - programmes non reconnus en attente (FR-009), lien dans la barre d'onglets ;
//! - démarrage automatique désactivé depuis l'OS (FR-016), lien dans le
//!   bandeau au repos, qui disparaît une fois les Réglages ouverts ;
//! - « Mesure moins fine sur ce système » (FR-056), dans le bandeau au repos ;
//! - nouvelle version (FR-038), à côté de l'icône des Réglages : le pied des
//!   Réglages des maquettes viendra avec cet écran.

use gpui::{
    AnyElement, App, ClickEvent, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Rgba, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

use crate::feed::LiveNow;
use crate::focus::focus_ring;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::icon::Icon;
use crate::theme::{Colors, motion, radius, size, space, type_size};
use crate::tooltip::tooltip;

/// Où un signal ou un lien de l'accueil conduit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    Settings,
    /// L'écran des programmes non reconnus.
    Unrecognized,
}

/// Ce que l'état en direct demande de signaler.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Signals {
    pub unrecognized: u32,
    pub degraded: bool,
    /// Le démarrage automatique est coupé et l'utilisateur ne l'a pas encore
    /// vu dans les Réglages.
    pub autostart: bool,
    pub update: Option<String>,
}

impl Signals {
    pub fn of(live: Option<&LiveNow>, settings_seen: bool) -> Signals {
        let Some(live) = live else {
            return Signals::default();
        };
        Signals {
            unrecognized: live.unrecognized_pending,
            degraded: live.degraded,
            // Qui l'a coupé exprès n'est pas relancé : le lien s'arrête dès
            // qu'il a vu les Réglages, où la description reste.
            autostart: live.autostart_disabled && !settings_seen,
            update: live.update_available.clone(),
        }
    }
}

/// Clic sur un signal : le même appel pour tous, la coquille décide.
pub type Go = std::rc::Rc<dyn Fn(Destination, &mut Window, &mut App)>;

/// Lien du bandeau ou de la barre : texte de 13 px en 500 et chevron, cible de
/// 32 px de haut, anneau de focus de 2 px collé au lien. `background` est le
/// fond sur lequel il pose, pour la marge de l'anneau.
fn link(
    id: &'static str,
    label: String,
    focus: &FocusHandle,
    background: Rgba,
    colors: &Colors,
    go: &Go,
    to: Destination,
) -> AnyElement {
    let (rest, hover) = (colors.text_secondary, colors.text_primary);
    let ring = focus_ring(colors, background);
    let label = SharedString::from(label);
    let go = std::rc::Rc::clone(go);
    div()
        .id(id)
        .group(id)
        .track_focus(focus)
        .role(Role::Link)
        .aria_label(label.clone())
        .flex_none()
        .flex()
        .items_center()
        .gap(space::S1)
        .h(size::CONTROL_HEIGHT)
        .rounded(radius::MD)
        .cursor_pointer()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(rest)
        .hover(move |style| style.text_color(hover))
        .focus_visible(move |style| style.shadow(ring))
        .on_click(move |_: &ClickEvent, window, cx| go(to, window, cx))
        .child(label)
        .child(
            Icon::ChevronRight
                .element(px(14.), rest)
                .group_hover(id, move |style| style.text_color(hover)),
        )
        .into_any_element()
}

/// « 2 programmes non reconnus » : dans la barre d'onglets, à gauche des Réglages.
pub fn unrecognized_link(
    count: u32,
    focus: &FocusHandle,
    i18n: &I18n,
    colors: &Colors,
    go: &Go,
) -> AnyElement {
    let label = i18n.count(Counted::UnrecognizedPrograms, u64::from(count));
    link(
        "signal-unrecognized",
        label,
        focus,
        colors.bg_app,
        colors,
        go,
        Destination::Unrecognized,
    )
}

/// « Version 0.2.0 disponible » : un texte, jamais une notification (FR-038).
pub fn update_label(version: &str, i18n: &I18n, colors: &Colors) -> AnyElement {
    let text =
        SharedString::from(i18n.template(Template::UpdateAvailable, &[("version", version)]));
    div()
        .id("signal-update")
        .role(Role::Label)
        .aria_label(text.clone())
        .flex_none()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.text_secondary)
        .child(text)
        .into_any_element()
}

/// Ce que le bandeau au repos ajoute : la mesure moins fine, puis le lien du
/// démarrage automatique, en dernier (ils tiennent tous deux à 820 px).
pub fn strip_signals(
    signals: &Signals,
    autostart_focus: &FocusHandle,
    i18n: &I18n,
    colors: &Colors,
    go: &Go,
) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if signals.degraded {
        let text = SharedString::from(i18n.text(Text::SignalDegraded));
        out.push(
            div()
                .id("signal-degraded")
                .role(Role::Label)
                .aria_label(text.clone())
                .aria_description(SharedString::from(i18n.text(Text::SignalDegradedTip)))
                .flex_none()
                .flex()
                .items_center()
                .gap(space::S1)
                .whitespace_nowrap()
                .text_size(type_size::SMALL)
                .text_color(colors.text_secondary)
                .tooltip_show_delay(motion::TOOLTIP_DELAY)
                .tooltip(tooltip(SharedString::from(
                    i18n.text(Text::SignalDegradedTip),
                )))
                .child(Icon::Help.element(px(14.), colors.text_secondary))
                .child(text)
                .into_any_element(),
        );
    }
    if signals.autostart {
        out.push(link(
            "signal-autostart",
            i18n.text(Text::SignalAutostart),
            autostart_focus,
            colors.bg_surface,
            colors,
            go,
            Destination::Settings,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use tdj_core::protocol::CurrentSession;

    use super::*;

    fn live(autostart_disabled: bool) -> LiveNow {
        LiveNow {
            current: None::<CurrentSession>,
            today_active_ms: 0,
            unrecognized_pending: 3,
            degraded: true,
            autostart_disabled,
            update_available: Some("0.2.0".into()),
        }
    }

    #[test]
    fn nothing_is_signalled_before_the_agent_speaks() {
        assert_eq!(Signals::of(None, false), Signals::default());
    }

    #[test]
    fn every_signal_follows_the_live_state() {
        let signals = Signals::of(Some(&live(true)), false);
        assert_eq!(signals.unrecognized, 3);
        assert!(signals.degraded && signals.autostart);
        assert_eq!(signals.update.as_deref(), Some("0.2.0"));
    }

    #[test]
    fn the_autostart_link_stops_once_the_settings_were_seen() {
        assert!(!Signals::of(Some(&live(true)), true).autostart);
        assert!(!Signals::of(Some(&live(false)), false).autostart);
    }
}
