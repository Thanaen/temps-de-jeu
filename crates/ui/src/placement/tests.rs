use gpui::{Bounds, point, px, size};

use super::*;

fn screen() -> Bounds<Pixels> {
    // 1920 × 1080 moins une barre des tâches de 48 px en bas.
    Bounds {
        origin: point(px(0.), px(0.)),
        size: size(px(1920.), px(1032.)),
    }
}

fn icon(x: f32, y: f32) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(x), px(y)),
        size: size(px(24.), px(24.)),
    }
}

const POPOVER: Size<Pixels> = Size {
    width: px(312.),
    height: px(222.),
};

#[test]
fn taskbar_at_the_bottom_puts_the_popover_above_the_icon() {
    let at = place(icon(1500., 1044.), POPOVER, screen());
    assert_eq!(at, point(px(1356.), px(1032. - 8. - 222.)));
}

#[test]
fn menu_bar_at_the_top_puts_the_popover_under_the_icon() {
    let visible = Bounds {
        origin: point(px(0.), px(25.)),
        size: size(px(1440.), px(875.)),
    };
    let at = place(icon(1200., 0.), POPOVER, visible);
    assert_eq!(at, point(px(1056.), px(25. + 8.)));
}

#[test]
fn an_icon_in_the_corner_keeps_the_popover_on_screen() {
    let at = place(icon(1900., 1044.), POPOVER, screen());
    assert_eq!(at.x, px(1920. - 8. - 312.));
}

#[test]
fn a_second_screen_on_the_left_has_negative_coordinates() {
    let visible = Bounds {
        origin: point(px(-1280.), px(0.)),
        size: size(px(1280.), px(984.)),
    };
    let at = place(icon(-100., 990.), POPOVER, visible);
    assert_eq!(at, point(px(-8. - 312.), px(984. - 8. - 222.)));
}

#[test]
fn a_screen_smaller_than_the_popover_shows_its_top_left() {
    let tiny = Bounds {
        origin: point(px(0.), px(0.)),
        size: size(px(200.), px(100.)),
    };
    assert_eq!(place(icon(100., 90.), POPOVER, tiny), point(px(8.), px(8.)));
}

#[test]
fn without_an_icon_the_popover_goes_to_the_tray_corner() {
    let at = place(corner(screen()), POPOVER, screen());
    if cfg!(target_os = "macos") {
        assert_eq!(at, point(px(1600.), px(8.)));
    } else {
        assert_eq!(at, point(px(1600.), px(1032. - 8. - 222.)));
    }
}

#[test]
fn the_agent_anchor_reads_back() {
    assert_eq!(
        parse_anchor("1500,1044.5,24,24"),
        Some(Bounds {
            origin: point(px(1500.), px(1044.5)),
            size: size(px(24.), px(24.)),
        })
    );
    assert_eq!(
        parse_anchor("-1290, 990, 24, 24").map(|b| b.origin.x),
        Some(px(-1290.))
    );
}

#[test]
fn an_unreadable_anchor_is_none() {
    for text in [
        "",
        "1,2,3",
        "1,2,3,4,5",
        "a,b,c,d",
        "1,2,-3,4",
        "NaN,0,1,1",
        "inf,0,1,1",
    ] {
        assert_eq!(parse_anchor(text), None, "{text:?}");
    }
}
