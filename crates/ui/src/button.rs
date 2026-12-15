//! Bouton secondaire (design-system.md, section 4) : 32 px de haut, fond
//! `bg_raised`, contour `border_strong`, texte de 13 px en 500, `bg_hover`
//! au survol. Entrée et Espace y deviennent un clic (GPUI). Un bouton
//! d'icône est carré, son nom en infobulle. Désactivé, un bouton passe à
//! 45 % d'opacité, ne se clique plus et sort de l'ordre de tabulation.

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, InteractiveElement as _,
    ParentElement as _, Rgba, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use crate::focus::focus_ring;
use crate::icon::Icon;
use crate::theme::{Colors, radius, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

/// Un bouton secondaire : son texte, une icône devant s'il en a une, un nom
/// lu plus précis s'il le faut. Sans [`SecondaryButton::on_click`], il est
/// désactivé. `background` est le fond sur lequel il pose, pour la marge de
/// l'anneau de focus.
pub struct SecondaryButton {
    id: ElementId,
    label: String,
    aria: Option<String>,
    icon: Option<Icon>,
    open: bool,
    danger: bool,
    focus: FocusHandle,
    background: Rgba,
    on_click: Option<OnClick>,
}

pub fn secondary_button(
    id: impl Into<ElementId>,
    label: String,
    focus: &FocusHandle,
    background: Rgba,
) -> SecondaryButton {
    SecondaryButton {
        id: id.into(),
        label,
        aria: None,
        icon: None,
        open: false,
        danger: false,
        focus: focus.clone(),
        background,
        on_click: None,
    }
}

impl SecondaryButton {
    /// L'icône de 16 px devant le texte, à 8 px.
    pub fn icon(mut self, icon: Icon) -> SecondaryButton {
        self.icon = Some(icon);
        self
    }

    /// Le nom lu, plus précis que le texte : « Exporter en CSV ».
    pub fn aria(mut self, aria: String) -> SecondaryButton {
        self.aria = Some(aria);
        self
    }

    /// Ce qu'il a ouvert est encore là (un sélecteur de fichiers) : il reste
    /// enfoncé, comme le bouton dont le menu est ouvert (design-system.md,
    /// section 4).
    pub fn open(mut self, open: bool) -> SecondaryButton {
        self.open = open;
        self
    }

    /// Ce qui supprime : texte `danger`, sans fond au repos. Désactivé, il
    /// prend le texte du bouton secondaire : le rouge à 45 % serait le texte
    /// le plus pâle de l'écran (design-system.md, section 4).
    pub fn danger(mut self) -> SecondaryButton {
        self.danger = true;
        self
    }

    pub fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> SecondaryButton {
        self.on_click = Some(Box::new(on_click));
        self
    }

    pub fn element(self, colors: &Colors) -> Stateful<Div> {
        let SecondaryButton {
            id,
            label,
            aria,
            icon,
            open,
            danger,
            focus,
            background,
            on_click,
        } = self;
        let fill = if open {
            colors.bg_hover
        } else if danger {
            gpui::transparent_black().into()
        } else {
            colors.bg_raised
        };
        let text = if danger && on_click.is_some() {
            colors.danger
        } else {
            colors.text_primary
        };
        let selector = id.to_string();
        let ring = focus_ring(colors, background);
        let label = SharedString::from(label);
        let aria = aria.map_or_else(|| label.clone(), SharedString::from);
        let focus = focus.tab_stop(on_click.is_some());
        let button = div()
            .id(id)
            .debug_selector(move || selector.clone())
            .track_focus(&focus)
            .role(Role::Button)
            .aria_label(aria)
            .flex_none()
            .h(size::CONTROL_HEIGHT)
            .px(space::S3)
            .flex()
            .items_center()
            .gap(space::S2)
            .rounded(radius::MD)
            .border_1()
            .border_color(colors.border_strong)
            .bg(fill)
            .focus_visible(move |style| style.shadow(ring))
            .whitespace_nowrap()
            .text_size(type_size::SMALL)
            .font_weight(FontWeight::MEDIUM)
            .text_color(text)
            .children(icon.map(|icon| icon.element(gpui::px(16.), text)))
            .child(label);
        clickable(button, on_click, colors)
    }
}

/// Le clic d'un bouton, ou, sans clic, son allure désactivée
/// (design-system.md, section 4) : 45 % d'opacité, sans survol.
fn clickable(button: Stateful<Div>, on_click: Option<OnClick>, colors: &Colors) -> Stateful<Div> {
    match on_click {
        Some(on_click) => button
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_hover))
            .on_click(on_click),
        None => button.opacity(0.45),
    }
}

/// L'allure d'un bouton d'icône (design-system.md, « Boutons à icône ») :
/// secondaire, ou ghost, sans fond ni contour au repos, comme le crayon de
/// la fiche d'un jeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Secondary,
    Ghost,
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Un bouton carré qui ne montre qu'une icône : « Mois précédent ». Son
/// `label` est son infobulle et son nom lu, sauf si [`IconButton::aria`] en
/// donne un plus précis (« Corriger Astérie », DESIGN.md, règle 21). Sans
/// [`IconButton::on_click`], il est désactivé.
pub struct IconButton {
    id: ElementId,
    look: Look,
    icon: Icon,
    label: String,
    aria: Option<String>,
    open: bool,
    focus: FocusHandle,
    on_click: Option<OnClick>,
}

pub fn icon_button(
    id: impl Into<ElementId>,
    look: Look,
    icon: Icon,
    label: String,
    focus: &FocusHandle,
) -> IconButton {
    IconButton {
        id: id.into(),
        look,
        icon,
        label,
        aria: None,
        open: false,
        focus: focus.clone(),
        on_click: None,
    }
}

impl IconButton {
    /// Le nom lu, plus précis que l'infobulle.
    pub fn aria(mut self, aria: String) -> IconButton {
        self.aria = Some(aria);
        self
    }

    /// Le menu qu'il ouvre est affiché : le bouton se montre enfoncé, et
    /// l'infobulle ne vient pas couvrir le menu.
    pub fn open(mut self, open: bool) -> IconButton {
        self.open = open;
        self
    }

    pub fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> IconButton {
        self.on_click = Some(Box::new(on_click));
        self
    }

    pub fn element(self, colors: &Colors) -> Stateful<Div> {
        let IconButton {
            id,
            look,
            icon,
            label,
            aria,
            open,
            focus,
            on_click,
        } = self;
        let selector = id.to_string();
        // Ouvert, le bouton change d'identité : l'infobulle attendue au moment
        // du clic part avec l'ancienne au lieu de couvrir le menu, et l'appui
        // qui ferme le menu en cliquant le bouton n'y fait pas de clic, qui le
        // rouvrirait.
        let id = if open {
            ElementId::NamedChild(std::sync::Arc::new(id), "open".into())
        } else {
            id
        };
        let ring = focus_ring(colors, colors.bg_app);
        let label = SharedString::from(label);
        let aria = aria.map_or_else(|| label.clone(), SharedString::from);
        let enabled = on_click.is_some();
        let focus = focus.clone().tab_stop(enabled);
        let button = div()
            .id(id)
            .debug_selector(move || selector.clone())
            .track_focus(&focus)
            .role(Role::Button)
            .aria_label(aria)
            .flex_none()
            .size(size::CONTROL_HEIGHT)
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius::MD)
            .focus_visible(move |style| style.shadow(ring))
            .child(icon.element(gpui::px(16.), colors.text_primary));
        let button = match look {
            Look::Secondary => button
                .border_1()
                .border_color(colors.border_strong)
                .bg(colors.bg_raised),
            Look::Ghost => button,
        };
        // Son menu ouvert, le bouton reste enfoncé (design-system.md, section 4).
        let button = if open {
            button
                .border_1()
                .border_color(colors.border_strong)
                .bg(colors.bg_hover)
        } else {
            button
        };
        let button = clickable(button, on_click, colors);
        with_tooltip(button, Anchor::start(), move |_, _| {
            (!open).then(|| label.clone())
        })
    }
}
