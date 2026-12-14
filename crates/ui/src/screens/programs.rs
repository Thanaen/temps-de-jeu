//! Les écrans de programmes (T064, FR-021, design-system.md, planche
//! « Programmes non reconnus ») : les programmes non reconnus, sous Jeux
//! ([`unrecognized`]), puis les programmes écartés, sous Réglages. Ils
//! partagent la page (lien de retour, titre et paragraphe, liste) et la
//! ligne d'un programme.

pub mod unrecognized;

use gpui::{
    Div, FontWeight, IntoElement, ParentElement as _, Stateful, Styled as _, div, px, relative,
};

use crate::icon::Icon;
use crate::name::{NameStyle, program_label};
use crate::text::{dots, exposed, page_title};
use crate::theme::{Colors, radius, size, space, type_size};

/// Le titre et son paragraphe : environ 100 signes par ligne.
const INTRO_MAX_WIDTH: f32 = 680.;
/// Le pavé « ? » d'un programme.
const ICON_BOX: f32 = 40.;

/// Un écran de programmes : le lien de retour, le titre et son paragraphe,
/// qui reste quand la liste se vide (rien ne saute après la dernière
/// décision), puis les lignes ou la phrase qui en tient lieu. La marge du
/// bas laisse la dernière ligne au-dessus du message.
fn page(
    back: Stateful<Div>,
    title: String,
    intro: String,
    rows: Vec<Div>,
    empty: Stateful<Div>,
    colors: &Colors,
) -> Div {
    let list = if rows.is_empty() {
        empty.into_any_element()
    } else {
        div()
            .border_b_1()
            .border_color(colors.border_subtle)
            .children(rows)
            .into_any_element()
    };
    div()
        .w_full()
        .max_w(size::CONTENT_MAX_WIDTH)
        .mx_auto()
        .px(size::PAGE_MARGIN)
        .pt(space::S5)
        .pb(space::S16 + space::S8)
        .flex()
        .flex_col()
        .gap(space::S5)
        .child(back)
        .child(
            div()
                .max_w(px(INTRO_MAX_WIDTH))
                .flex()
                .flex_col()
                .gap(space::S2)
                .child(page_title("programs-title", title, colors))
                .child(
                    exposed("programs-intro", intro)
                        .text_size(type_size::BODY)
                        .line_height(relative(1.5))
                        .text_color(colors.text_secondary),
                ),
        )
        .child(list)
}

/// Une ligne de 72 px : le pavé « ? », le nom coupé au milieu, la ligne de
/// détails s'il y en a une, puis les boutons. `key` distingue ses éléments
/// de ceux des autres lignes.
fn program_row(
    key: u64,
    name: &str,
    details: Option<Vec<String>>,
    actions: impl IntoIterator<Item = impl IntoElement>,
    colors: &Colors,
) -> Div {
    let text = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().flex().child(program_label(
            ("program-name", key),
            name,
            name_style(colors),
        )))
        .children(details.map(|details| dots(("program-details", key), details, colors)));
    div()
        .h(size::ROW_PROGRAM)
        .flex()
        .items_center()
        .gap(space::S4)
        .border_t_1()
        .border_color(colors.border_subtle)
        .child(program_icon(colors))
        .child(text)
        .child(div().flex_none().flex().gap(space::S4).children(actions))
}

/// Le pavé de 40 px qui tient lieu de jaquette : un programme n'en a pas.
fn program_icon(colors: &Colors) -> Div {
    div()
        .flex_none()
        .size(px(ICON_BOX))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::MD)
        .bg(colors.bg_raised)
        .border_1()
        .border_color(colors.border_subtle)
        .child(Icon::Help.element(px(18.), colors.text_secondary))
}

fn name_style(colors: &Colors) -> NameStyle {
    NameStyle {
        size: type_size::LEAD,
        weight: FontWeight::MEDIUM,
        color: colors.text_primary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    }
}
