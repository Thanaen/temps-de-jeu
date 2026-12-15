//! Icônes au trait des maquettes (24 × 24, style Lucide, licence ISC),
//! teintées par la couleur du texte.

use gpui::{Pixels, Rgba, Styled as _, Svg, svg};

#[derive(Debug, Clone, Copy)]
pub enum Icon {
    Back,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Play,
    Clock,
    Lock,
    Help,
    Gamepad,
    Search,
    Close,
    Pencil,
    More,
    Merge,
    Split,
    Ban,
    Trash,
    Download,
}

impl Icon {
    fn data(self) -> &'static [u8] {
        match self {
            Icon::Back => include_bytes!("../assets/icons/arrow-left.svg"),
            Icon::ChevronLeft => include_bytes!("../assets/icons/chevron-left.svg"),
            Icon::ChevronRight => include_bytes!("../assets/icons/chevron-right.svg"),
            Icon::ChevronDown => include_bytes!("../assets/icons/chevron-down.svg"),
            Icon::ChevronUp => include_bytes!("../assets/icons/chevron-up.svg"),
            Icon::Play => include_bytes!("../assets/icons/play.svg"),
            Icon::Clock => include_bytes!("../assets/icons/clock.svg"),
            Icon::Lock => include_bytes!("../assets/icons/lock.svg"),
            Icon::Help => include_bytes!("../assets/icons/help.svg"),
            Icon::Gamepad => include_bytes!("../assets/icons/gamepad.svg"),
            Icon::Search => include_bytes!("../assets/icons/search.svg"),
            Icon::Close => include_bytes!("../assets/icons/x.svg"),
            Icon::Pencil => include_bytes!("../assets/icons/pencil.svg"),
            Icon::More => include_bytes!("../assets/icons/more.svg"),
            Icon::Merge => include_bytes!("../assets/icons/merge.svg"),
            Icon::Split => include_bytes!("../assets/icons/split.svg"),
            Icon::Ban => include_bytes!("../assets/icons/ban.svg"),
            Icon::Trash => include_bytes!("../assets/icons/trash.svg"),
            Icon::Download => include_bytes!("../assets/icons/download.svg"),
        }
    }

    /// L'icône, de côté `size` et de la couleur `color` : GPUI ne reprend pas
    /// celle du texte qui l'entoure. Décorative : elle ne porte aucun nom, le
    /// texte à côté dit tout (DESIGN.md, règle 21).
    pub fn element(self, size: Pixels, color: Rgba) -> Svg {
        svg()
            .data(self.data())
            .size(size)
            .flex_none()
            .text_color(color)
    }
}
