//! Menu flottant (design-system.md, « Corriger en un geste » ; maquettes,
//! `menuItem`) : fond `bg_raised`, contour `border_strong`, rayon lg, ombre
//! de ce qui flotte ; des entrées de 32 px, icône de 16 px et texte de
//! 13 px en 500, `danger` pour ce qui supprime ; l'entrée survolée ou
//! atteinte au clavier prend le fond `bg_hover`. Il apparaît et disparaît
//! d'un coup (design-system.md, section 6 : les menus ne bougent pas).
//!
//! Au clavier, les flèches, Début et Fin passent d'une entrée à l'autre
//! sans sortir du menu ; Entrée et Espace choisissent (GPUI) ; Échap, Tab,
//! Maj+Tab ou un clic hors du menu le ferment. L'écran qui l'ouvre rend
//! alors le focus au bouton qui l'a ouvert. Le second appui d'un double clic ne le ferme
//! pas : le premier l'a ouvert, et lui seul décide.

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Div, ElementId, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseDownEvent, ParentElement as _, Pixels,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, anchored,
    deferred, div, point, px, size,
};

use crate::icon::Icon;
use crate::name::{NameStyle, menu_label};
use crate::shell::{FocusNext, FocusPrevious};
use crate::theme::{Colors, radius, space, type_size};
use crate::tooltip::{Anchor, BoundsCell, measure, with_tooltip};

/// Largeur d'un menu ; il s'élargit pour un nom long, jusqu'à
/// [`MAX_WIDTH`].
pub const WIDTH: Pixels = px(216.);
/// « Le menu ne dépasse pas 320 px » : au-delà, le nom est coupé par la fin.
pub const MAX_WIDTH: Pixels = px(320.);
/// Écart entre le bouton et le menu qu'il ouvre.
const GAP: Pixels = px(4.);

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Une entrée du menu.
pub struct Item {
    pub id: ElementId,
    pub icon: Icon,
    pub label: String,
    /// En `danger` : ce qui supprime.
    pub danger: bool,
    /// Ce que l'entrée explique en infobulle (« Ce n'est pas un jeu »,
    /// « Supprimer le jeu ») ; sans elle, l'infobulle donne le nom entier
    /// quand le libellé est coupé, et seulement alors.
    pub tip: Option<String>,
    /// Le nom que l'infobulle donne quand le libellé est coupé : le jeu seul
    /// de « Séparer Prototype Lumen ». Le libellé entier, sans lui.
    pub name: Option<String>,
    pub focus: FocusHandle,
    pub on_click: OnClick,
}

impl Item {
    pub fn new(
        id: impl Into<ElementId>,
        icon: Icon,
        label: String,
        focus: &FocusHandle,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Item {
        Item {
            id: id.into(),
            icon,
            label,
            danger: false,
            tip: None,
            name: None,
            focus: focus.clone(),
            on_click: Box::new(on_click),
        }
    }

    pub fn danger(mut self) -> Item {
        self.danger = true;
        self
    }

    pub fn tip(mut self, tip: String) -> Item {
        self.tip = Some(tip);
        self
    }

    pub fn name(mut self, name: String) -> Item {
        self.name = Some(name);
        self
    }
}

pub enum Entry {
    Item(Item),
    /// Filet de 1 px `border_subtle` avant « Supprimer… ».
    Separator,
    /// Le titre d'une liste ouverte depuis le menu : « Jeux fusionnés avec
    /// Astérie ».
    Title(String),
}

/// Le menu, lu `label`. `on_close` le ferme : Échap, ou un clic ailleurs.
pub fn menu(
    id: &'static str,
    label: String,
    entries: Vec<Entry>,
    colors: &Colors,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let focus: Vec<FocusHandle> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Item(item) => Some(item.focus.clone()),
            Entry::Separator | Entry::Title(_) => None,
        })
        .collect();
    let on_close = std::rc::Rc::new(on_close);
    // Les infobulles des entrées se posent à côté du menu.
    let bounds = BoundsCell::default();
    let children: Vec<AnyElement> = entries
        .into_iter()
        .map(|entry| match entry {
            Entry::Item(item) => item_element(item, colors, &bounds).into_any_element(),
            Entry::Separator => div()
                .my(space::S1)
                .h(px(1.))
                .bg(colors.border_subtle)
                .into_any_element(),
            Entry::Title(title) => div()
                .px(space::S2)
                .pt(space::S1)
                .pb(space::S1)
                .text_size(type_size::CAPTION)
                .text_color(colors.text_secondary)
                .child(SharedString::from(title))
                .into_any_element(),
        })
        .collect();
    let keys = focus.clone();
    let (escape, outside) = (on_close.clone(), on_close.clone());
    let (next, previous) = (on_close.clone(), on_close);
    panel(colors)
        .id(id)
        .debug_selector(move || id.to_owned())
        .role(Role::Menu)
        .aria_label(SharedString::from(label))
        .min_w(WIDTH)
        .max_w(MAX_WIDTH)
        .p(space::S1)
        .flex()
        .flex_col()
        .relative()
        .child(measure(&bounds))
        // Tab ne se promène pas dans un menu : il le quitte, le focus rendu
        // au bouton qui l'a ouvert.
        .capture_action(move |_: &FocusNext, window, cx| {
            next(window, cx);
            cx.stop_propagation();
        })
        .capture_action(move |_: &FocusPrevious, window, cx| {
            previous(window, cx);
            cx.stop_propagation();
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            match event.keystroke.key.as_str() {
                "down" => step(&keys, 1, window, cx),
                "up" => step(&keys, -1, window, cx),
                "home" => go(&keys, 0, window, cx),
                "end" => go(&keys, keys.len().saturating_sub(1), window, cx),
                "escape" => escape(window, cx),
                _ => return,
            }
            cx.stop_propagation();
        })
        .on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
            if event.click_count == 1 {
                outside(window, cx);
            }
        })
        .children(children)
}

/// Le fond, le contour et l'ombre de ce qui flotte : un menu, « Fusionner
/// avec… ».
pub fn panel(colors: &Colors) -> Div {
    div()
        .occlude()
        .bg(colors.bg_raised)
        .border_1()
        .border_color(colors.border_strong)
        .rounded(radius::LG)
        .shadow(vec![BoxShadow {
            color: colors.shadow.into(),
            offset: point(px(0.), px(8.)),
            blur_radius: px(24.),
            spread_radius: px(0.),
            inset: false,
        }])
}

/// Pose `menu` sous le bouton carré de côté `trigger` qui l'ouvre, bord
/// droit sur son bord droit ; au-dessus s'il manque de place dessous. À
/// ajouter au parent `relative` du bouton : il suit le défilement.
pub fn under_button(trigger: Pixels, menu: impl IntoElement) -> impl IntoElement {
    // Hors du flux, au coin du parent : les coordonnées locales partent du
    // coin du bouton, pas de la place qui suit le bouton.
    div().absolute().top_0().left_0().child(
        deferred(
            anchored()
                .position_mode(gpui::AnchoredPositionMode::Local)
                .anchor(gpui::Anchor::TopRight)
                .attach(
                    gpui::Bounds::new(point(px(0.), px(0.)), size(trigger, trigger)),
                    gpui::Anchor::BottomRight,
                )
                .offset(point(px(0.), GAP))
                .child(menu),
        )
        .with_priority(1),
    )
}

fn step(focus: &[FocusHandle], by: isize, window: &mut Window, cx: &mut App) {
    if focus.is_empty() {
        return;
    }
    let len = focus.len() as isize;
    let next = match focus.iter().position(|handle| handle.is_focused(window)) {
        Some(at) => (at as isize + by).rem_euclid(len),
        None if by > 0 => 0,
        None => len - 1,
    };
    go(focus, next as usize, window, cx);
}

fn go(focus: &[FocusHandle], at: usize, window: &mut Window, cx: &mut App) {
    if let Some(handle) = focus.get(at) {
        window.focus(handle, cx);
    }
}

fn item_element(item: Item, colors: &Colors, menu: &BoundsCell) -> Stateful<Div> {
    let color = if item.danger {
        colors.danger
    } else {
        colors.text_primary
    };
    let hover = colors.bg_hover;
    let on_click = item.on_click;
    let selector = item.id.to_string();
    let label = SharedString::from(item.label.clone());
    let text = menu_label(
        (item.id.clone(), "label"),
        &item.label,
        item.name.as_deref().unwrap_or(&item.label),
        NameStyle {
            size: type_size::SMALL,
            weight: FontWeight::MEDIUM,
            color,
            line_height: 1.,
        },
        menu,
    );
    let row = div()
        .id(item.id)
        .debug_selector(move || selector.clone())
        .track_focus(&item.focus)
        .role(Role::MenuItem)
        .aria_label(label)
        .h(px(32.))
        .px(space::S3)
        .flex()
        .items_center()
        .gap(space::S3)
        .rounded(radius::MD)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .focus_visible(move |style| style.bg(hover))
        // Le menu se ferme au premier clic : le second d'un double clic
        // tomberait sur ce qu'il cachait, et n'y décide rien.
        .on_click(move |event, window, cx| {
            if event.click_count() == 1 {
                on_click(event, window, cx);
            }
        })
        .child(item.icon.element(px(16.), color))
        .child(text);
    match item.tip {
        Some(tip) => {
            let tip = SharedString::from(tip);
            with_tooltip(row, Anchor::beside(menu), move |_, _| Some(tip.clone()))
        }
        None => row,
    }
}
