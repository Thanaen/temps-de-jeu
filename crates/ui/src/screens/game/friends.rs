//! Le bloc « Amis » de la fiche d'un jeu (specs/002-amis-de-jeu) : avec qui
//! on y a joué, et combien de temps. Absent tant qu'aucun ami n'a été vu :
//! la plupart des jeux se jouent seul, ou ne disent rien.

use gpui::{
    App, ClickEvent, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};
use tdj_store::GameFriend;

use super::title_row;
use crate::duration::{DurationStyle, duration};
use crate::i18n::{Counted, I18n, Template, Text};
use crate::link::expander;
use crate::name::{NameStyle, name_label};
use crate::text::label;
use crate::theme::{Colors, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

/// Amis montrés avant de déplier la liste, comme les sessions.
const SHOWN: usize = 5;

/// `open` : la liste est dépliée. `on_toggle` la déplie et la replie.
pub(super) fn block(
    friends: &[GameFriend],
    open: bool,
    expander_focus: &FocusHandle,
    i18n: &I18n,
    colors: &Colors,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<Div> {
    if friends.is_empty() {
        return None;
    }
    let shown = if open {
        friends.len()
    } else {
        friends.len().min(SHOWN)
    };
    let button = (friends.len() > SHOWN).then(|| {
        let text = if open {
            i18n.text(Text::HomeCollapse)
        } else {
            i18n.count(Counted::GameAllFriends, friends.len() as u64)
        };
        expander(
            "game-friends-expander",
            text,
            open,
            expander_focus,
            colors,
            on_toggle,
        )
    });
    let title = i18n.text(Text::GameFriends);
    let list = div()
        .id("game-friends")
        .debug_selector(|| "game-friends".to_owned())
        .role(Role::List)
        .aria_label(SharedString::from(title.clone()))
        .flex()
        .flex_col()
        .children(
            friends[..shown]
                .iter()
                .enumerate()
                .map(|(index, friend)| row(index, friend, i18n, colors)),
        );
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::S4)
            .child(title_row(
                label("game-friends-title", title, colors).into_any_element(),
                None,
            ))
            // Sans bouton dessous, l'infobulle de la dernière ligne garde
            // sa place : au-dessus, elle cacherait le nom.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .when(button.is_none(), |list| list.pb(space::S2))
                    .child(list)
                    .children(button),
            ),
    )
}

/// Un ami : son nom, les sessions jouées ensemble en dessous, puis le temps.
/// Quand rien ne dit qu'ils étaient ensemble, la ligne le dit et son temps
/// s'efface.
fn row(index: usize, friend: &GameFriend, i18n: &I18n, colors: &Colors) -> Stateful<Div> {
    let sure = friend.sessions > 0;
    let (detail, time) = if sure {
        let sessions = i18n.count(Counted::FriendSessions, u64::from(friend.sessions));
        (sessions, friend.together)
    } else {
        (i18n.text(Text::FriendPossible), friend.possible)
    };
    let aria = i18n.template(Template::FriendAria {
        name: &friend.name,
        detail: &detail,
        duration: &i18n.duration_spoken(time),
    });
    let under = label(("game-friend-detail", index), detail, colors)
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::NORMAL);
    let under = if sure {
        under
    } else {
        let tip = SharedString::from(i18n.text(Text::FriendPossibleTip));
        with_tooltip(under, Anchor::start(), move |_, _| Some(tip.clone()))
    };
    let name = NameStyle {
        size: type_size::BODY,
        weight: FontWeight::NORMAL,
        color: colors.text_primary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    };
    let lead = DurationStyle::lead(colors, FontWeight::NORMAL);
    let style = DurationStyle {
        size: type_size::BODY,
        color: if sure {
            lead.color
        } else {
            colors.text_secondary
        },
        ..lead
    };
    div()
        .id(("game-friend", index))
        .role(Role::ListItem)
        .aria_label(SharedString::from(aria))
        .h(size::ROW_SESSION_SHEET)
        .flex()
        .items_center()
        .gap(space::S4)
        .when(index > 0, |row| {
            row.border_t_1().border_color(colors.border_subtle)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(name_label(
                    ("game-friend-name", index),
                    &friend.name,
                    name,
                    None,
                ))
                // L'infobulle suit le texte, pas toute la largeur.
                .child(div().flex().child(under)),
        )
        .child(duration(("game-friend-time", index), time, &style, i18n))
}
