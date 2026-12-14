//! Les écrans de programmes (T064, FR-021, FR-024, design-system.md,
//! planches « Programmes non reconnus » et « Programmes écartés ») : les
//! programmes non reconnus, sous Jeux ([`unrecognized`]), puis les
//! programmes écartés, sous Réglages ([`dismissed`]). Ils partagent
//! l'en-tête (lien de retour, titre et paragraphe) et la ligne d'un
//! programme.

pub mod dismissed;
mod rows;
mod teller;
#[cfg(test)]
mod testing;
pub mod unrecognized;

use gpui::prelude::FluentBuilder as _;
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

/// La marge sous la dernière ligne (S16 + S8), qui la laisse au-dessus du
/// message.
const BOTTOM: gpui::Pixels = px(96.);

/// Un écran de programmes : l'en-tête, qui reste quand la liste se vide
/// (rien ne saute après la dernière décision), puis les lignes ou la phrase
/// qui en tient lieu.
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
    column()
        .pb(BOTTOM)
        .child(header(back, title, intro, colors))
        .child(list)
}

/// La colonne du contenu, centrée, avec l'écart entre ses blocs.
fn column() -> Div {
    div()
        .w_full()
        .max_w(size::CONTENT_MAX_WIDTH)
        .mx_auto()
        .px(size::PAGE_MARGIN)
        .flex()
        .flex_col()
        .gap(space::S5)
}

/// Le lien de retour, puis le titre et son paragraphe.
fn header(back: Stateful<Div>, title: String, intro: String, colors: &Colors) -> Div {
    div()
        .pt(space::S5)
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
}

/// Une ligne : le pavé « ? », le nom coupé au milieu, la ligne de détails
/// s'il y en a une, puis les boutons. 72 px avec ses détails ; sans eux, le
/// pavé et 12 px de part et d'autre. `key` distingue ses éléments de ceux
/// des autres lignes.
fn program_row(
    key: u64,
    name: &str,
    details: Option<Vec<String>>,
    actions: impl IntoIterator<Item = impl IntoElement>,
    colors: &Colors,
) -> Div {
    let has_details = details.is_some();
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
        .map(|row| {
            if has_details {
                row.h(size::ROW_PROGRAM)
            } else {
                row.py(space::S3)
            }
        })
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
