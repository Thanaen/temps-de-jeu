//! La barre de `gpui-component` marche sans son `init` ni son `Root`, et ne
//! vole pas les clics d'un calque posé dessus.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext,
    Window, div, point, px,
};

use super::ScrollArea;
use crate::theme::Colors;

struct View {
    area: ScrollArea,
    veil: Option<Rc<Cell<u32>>>,
}

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut root = div().size_full().flex().flex_col().relative().child(
            self.area
                .render(&Colors::dark(), div().h(px(10_000.)).w_full()),
        );
        if let Some(hits) = self.veil.clone() {
            root = root.child(
                div()
                    .id("voile")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, move |_, _, _| hits.set(hits.get() + 1)),
            );
        }
        root
    }
}

fn open(
    cx: &mut TestAppContext,
    veil: Option<Rc<Cell<u32>>>,
) -> (Entity<View>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(move |_, _| View {
        area: ScrollArea::new("zone"),
        veil,
    });
    cx.run_until_parked();
    (view, cx)
}

fn offset(view: &Entity<View>, cx: &mut VisualTestContext) -> Pixels {
    view.read_with(cx, |v, _| v.area.offset_y())
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

/// Un point de la bande de 16 px au bord droit.
fn on_bar(cx: &mut VisualTestContext, y: Pixels) -> Point<Pixels> {
    let size = cx.update(|window, _| window.viewport_size());
    point(size.width - px(8.), y)
}

#[gpui::test]
fn a_click_on_the_track_scrolls_and_a_click_in_the_content_does_not(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, None);
    let height = cx.update(|window, _| window.viewport_size().height);

    click(cx, point(px(50.), px(300.)));
    assert_eq!(offset(&view, cx), px(0.));

    let at = on_bar(cx, height - px(20.));
    click(cx, at);
    assert!(offset(&view, cx) < px(-1000.), "{:?}", offset(&view, cx));
}

#[gpui::test]
fn dragging_the_thumb_scrolls(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, None);
    let (from, to) = (on_bar(cx, px(10.)), on_bar(cx, px(110.)));
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(offset(&view, cx) < px(-100.), "{:?}", offset(&view, cx));
}

/// Un voile de confirmation posé sur la barre garde le clic (design system,
/// section 4 : « un clic sur le voile annule »).
#[gpui::test]
fn a_veil_over_the_bar_keeps_the_click(cx: &mut TestAppContext) {
    let hits = Rc::new(Cell::new(0));
    let (view, cx) = open(cx, Some(hits.clone()));
    let height = cx.update(|window, _| window.viewport_size().height);
    let at = on_bar(cx, height - px(20.));
    click(cx, at);
    assert_eq!(offset(&view, cx), px(0.));
    assert_eq!(hits.get(), 1);
}
