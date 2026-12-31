//! Zone qui défile d'un écran, avec sa barre.
//!
//! GPUI fait défiler mais ne dessine pas de barre : on prend celle de
//! `gpui-component` (research.md R1) et on lui donne le dessin du design
//! system (section 4, « Défilement ») : pouce de 8 px arrondi, `data_bar`,
//! `text_secondary` au survol et pendant qu'on le tire, zone cliquable de
//! 16 px au bord droit, toujours visible, sans animation.
//!
//! Chaque écran garde son [`ScrollArea`] dans un champ et l'appelle autour de
//! ce qui défile : la coquille ne défile pas, ce qui laisse à un écran un
//! en-tête fixe au-dessus de ses lignes (DESIGN.md, règle 31).

use std::cell::Cell;

use gpui::{
    Div, ElementId, EntityId, InteractiveElement as _, IntoElement, ParentElement as _, Rgba, Role,
    ScrollHandle, ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, UniformList, UniformListScrollHandle, canvas, div, point, px,
};
use gpui_component::scroll::{
    Scrollbar, ScrollbarHandle, ScrollbarMode, ScrollbarThumbStyle, ScrollbarTrackStyle,
};

use crate::theme::{Colors, size};

/// Hauteur minimale du pouce : il reste attrapable avec un très long contenu.
const MIN_THUMB: gpui::Pixels = px(32.);

/// Piste invisible, sans bordure, dans tous les états.
fn track_style(track: ScrollbarTrackStyle) -> ScrollbarTrackStyle {
    track
        .width(size::SCROLLBAR_HIT)
        .bg(gpui::transparent_black())
        .border_color(gpui::transparent_black())
}

#[derive(Clone)]
pub struct ScrollArea {
    id: ElementId,
    handle: ScrollHandle,
    /// La clé de la ligne qui avait le focus au dernier dessin de
    /// [`ScrollArea::render_rows`] : la zone ne la montre qu'à son arrivée,
    /// la molette reste libre ensuite.
    followed: Cell<Option<u64>>,
}

impl ScrollArea {
    /// `id` distingue la barre de cette zone de celles des autres écrans.
    pub fn new(id: impl Into<ElementId>) -> ScrollArea {
        ScrollArea {
            id: id.into(),
            handle: ScrollHandle::new(),
            followed: Cell::new(None),
        }
    }

    pub fn scroll_to_top(&self) {
        self.handle.set_offset(point(px(0.), px(0.)));
    }

    #[cfg(test)]
    pub fn scroll_to(&self, y: gpui::Pixels) {
        self.handle.set_offset(point(px(0.), y));
    }

    #[cfg(test)]
    pub fn offset_y(&self) -> gpui::Pixels {
        self.handle.offset().y
    }

    /// `edge`, le filet du bord haut, tant que le contenu a défilé (quelque
    /// chose passe sous ce bord). Le rendu lit le décalage de l'image
    /// précédente, borné par la hauteur qu'elle laissait défiler : quand la
    /// fenêtre grandit, GPUI ne le ramène dans les nouvelles bornes qu'en
    /// plaçant la zone, après le rendu. Un témoin relit donc le décalage au
    /// dessin, une fois toutes les zones placées, et redessine `view` si le
    /// filet ne devait plus être là, ou devait y être. Le témoin se pose
    /// dans `edge`, ou à sa place s'il n'est pas dessiné : un parent de plus
    /// changerait le bloc contre lequel `edge` se positionne.
    pub fn top_edge(&self, view: EntityId, edge: Div) -> Div {
        let handle = &self.handle;
        let drawn = handle.offset().y.max(-handle.max_offset().y) < px(0.);
        let handle = handle.clone();
        let check = canvas(
            |_, _, _| {},
            move |_, _, _, cx| {
                if (handle.offset().y < px(0.)) != drawn {
                    cx.defer(move |cx| cx.notify(view));
                }
            },
        )
        .absolute();
        if drawn {
            edge.child(check)
        } else {
            div().absolute().child(check)
        }
    }

    /// La zone prend la place qu'on lui laisse (`flex_1`) ; `content` prend
    /// sa largeur.
    pub fn render(&self, colors: &Colors, content: impl IntoElement) -> Div {
        self.framed(self.scrolled().child(content), colors)
    }

    /// Comme [`ScrollArea::render`], chaque ligne en enfant direct de la
    /// zone ; `bottom` est la marge sous la dernière. La zone suit le
    /// focus : `focused`, la ligne qui l'a (son rang et une clé qui la
    /// suit), défile juste assez pour se montrer quand il y arrive. Tab ne
    /// mène ainsi jamais à un bouton caché sous le bord.
    pub fn render_rows(
        &self,
        colors: &Colors,
        rows: impl IntoIterator<Item = impl IntoElement>,
        bottom: gpui::Pixels,
        focused: Option<(usize, u64)>,
    ) -> Div {
        if let Some((index, key)) = focused
            && self.followed.get() != Some(key)
        {
            self.handle.scroll_to_item(index);
        }
        self.followed.set(focused.map(|(_, key)| key));
        self.framed(self.scrolled().pb(bottom).children(rows), colors)
    }

    /// Ce qui défile, sans son contenu.
    fn scrolled(&self) -> Stateful<Div> {
        let selector = self.id.to_string();
        div()
            .id(self.id.clone())
            .debug_selector(move || selector)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.handle)
    }

    fn framed(&self, scrolled: Stateful<Div>, colors: &Colors) -> Div {
        framed(
            scrolled,
            bar((self.id.clone(), "bar"), &self.handle, colors),
        )
    }
}

/// Une liste dont seules les lignes visibles sont dessinées (`uniform_list`),
/// avec la même barre.
#[derive(Clone)]
pub struct ListArea {
    id: ElementId,
    handle: UniformListScrollHandle,
}

impl ListArea {
    pub fn new(id: impl Into<ElementId>) -> ListArea {
        ListArea {
            id: id.into(),
            handle: UniformListScrollHandle::new(),
        }
    }

    pub fn scroll_to_top(&self) {
        self.handle.scroll_to_item(0, ScrollStrategy::Top);
    }

    /// Fait défiler juste assez pour montrer la ligne `index`.
    pub fn reveal(&self, index: usize) {
        self.handle.scroll_to_item(index, ScrollStrategy::Nearest);
    }

    #[cfg(test)]
    pub fn scroll_to_item(&self, index: usize) {
        self.handle.scroll_to_item(index, ScrollStrategy::Top);
    }

    #[cfg(test)]
    pub fn offset_y(&self) -> gpui::Pixels {
        self.handle.0.borrow().base_handle.offset().y
    }

    /// La liste qui défile, annoncée comme une liste nommée `label`.
    pub fn render(&self, label: SharedString, colors: &Colors, list: UniformList) -> Stateful<Div> {
        framed(
            list.track_scroll(&self.handle).size_full(),
            bar((self.id.clone(), "bar"), &self.handle, colors),
        )
        .id((self.id.clone(), "list"))
        .role(Role::List)
        .aria_label(label)
    }
}

/// La zone qui défile et sa barre posée par-dessus, au bord droit.
fn framed(scrolled: impl IntoElement, bar: Scrollbar) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .child(scrolled)
        .child(div().absolute().inset_0().child(bar))
}

fn bar(
    id: impl Into<ElementId>,
    handle: &(impl ScrollbarHandle + Clone),
    colors: &Colors,
) -> Scrollbar {
    let (normal, active) = (colors.data_bar, colors.text_secondary);
    let thumb = move |style: ScrollbarThumbStyle, color: Rgba| {
        style
            .bg(color)
            .width(size::SCROLLBAR_THUMB)
            .inset((size::SCROLLBAR_HIT - size::SCROLLBAR_THUMB) / 2.)
            .radius(size::SCROLLBAR_THUMB / 2.)
            .min_length(MIN_THUMB)
    };
    Scrollbar::vertical(handle)
        .id(id)
        .mode(ScrollbarMode::Always)
        .styles(|styles| {
            styles
                // Piste posée explicitement : le dessin ne doit pas dépendre
                // du thème de gpui-component.
                .track(track_style)
                .track_hover(track_style)
                .track_active(track_style)
                .thumb(|style| thumb(style, normal))
                .thumb_hover(|style| thumb(style, active))
                .thumb_active(|style| thumb(style, active))
        })
}

#[cfg(test)]
mod tests;
