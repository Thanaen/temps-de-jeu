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

use gpui::{
    App, ClickEvent, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, px, relative,
};

use crate::button::secondary_button;
use crate::icon::Icon;
use crate::name::{NameStyle, program_label};
use crate::text::{dots, exposed, page_title};
use crate::theme::{Colors, radius, size, space, type_size};

/// Le titre et son paragraphe : environ 100 signes par ligne.
const INTRO_MAX_WIDTH: f32 = 680.;
/// Le pavé « ? » d'un programme.
const ICON_BOX: f32 = 40.;

/// Une ligne sans détails : le pavé, 12 px de part et d'autre, et son
/// filet de 1 px. Avec ses détails, elle prend `size::ROW_PROGRAM`.
const ROW_NAME_ONLY: Pixels = px(ICON_BOX + 2. * 12. + 1.);

/// La marge sous la dernière ligne, qui la laisse au-dessus du message.
fn bottom() -> Pixels {
    space::S16 + space::S8
}

/// Un écran de programmes qui défile d'un bloc (les non reconnus) :
/// l'en-tête, qui reste quand la liste se vide (rien ne saute après la
/// dernière décision), puis les lignes ou la phrase qui en tient lieu.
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
        .pb(bottom())
        .child(header(back, title, intro, colors))
        .child(list)
}

/// La largeur du contenu, centrée, entre les marges de la page.
fn content_width() -> Div {
    div()
        .w_full()
        .max_w(size::CONTENT_MAX_WIDTH)
        .mx_auto()
        .px(size::PAGE_MARGIN)
}

/// La colonne du contenu, avec l'écart entre ses blocs.
fn column() -> Div {
    content_width().flex().flex_col().gap(space::S5)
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
/// s'il y en a une, puis les boutons. L'écran trace son filet, en haut ou
/// en bas. `key` distingue ses éléments de ceux des autres lignes.
fn program_row(
    key: u64,
    name: &str,
    details: Option<Vec<String>>,
    actions: impl IntoIterator<Item = impl IntoElement>,
    colors: &Colors,
) -> Div {
    let height = match details {
        Some(_) => size::ROW_PROGRAM,
        None => ROW_NAME_ONLY,
    };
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
        .h(height)
        .flex()
        .items_center()
        .gap(space::S4)
        .border_color(colors.border_subtle)
        .child(program_icon(colors))
        .child(text)
        .child(div().flex_none().flex().gap(space::S4).children(actions))
}

/// Un bouton de ligne, `name` sur la ligne `key`, lu `aria`. Sa décision ne
/// se défait pas toujours : la ligne part au premier clic et la suivante
/// glisse sous le pointeur, où le second clic d'un double clic la
/// déciderait sans qu'on l'ait visée. Ce second clic est ignoré.
fn row_button(
    (name, key): (&'static str, u64),
    label: String,
    aria: String,
    focus: &FocusHandle,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    secondary_button(
        (name, key),
        label,
        focus,
        colors.bg_app,
        colors,
        move |event, window, cx| {
            if event.click_count() == 1 {
                on_click(event, window, cx);
            }
        },
    )
    .aria_label(SharedString::from(aria))
    .debug_selector(move || format!("{name}-{key}"))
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
