//! Les amis d'une session (specs/002-amis-de-jeu), écrits après ses heures :
//! « 21:14 – 22:55 · avec Ada et Noé », ou « avec 5 amis » s'ils sont plus
//! de trois. Quand le jeu ne dit pas s'ils étaient ensemble, « aussi sur le
//! jeu : Ada et Noé ». Les heures restent entières, les noms cèdent la place ;
//! tous se lisent alors en infobulle.

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement as _, ParentElement as _, Styled as _, div, px,
};

use tdj_core::friends::Tie;
use tdj_store::SessionFriends;

use crate::i18n::{Counted, I18n, Template};
use crate::name::{NameStyle, short_label};
use crate::theme::{Colors, type_size};

/// Amis nommés sur la ligne ; au-delà, ils sont comptés.
const NAMED: usize = 3;

/// « avec Ada et Noé », ou « aussi en jeu : Ada et Noé ».
fn with_friends(friends: &SessionFriends, i18n: &I18n) -> String {
    let names = &i18n.list(&friends.names);
    i18n.template(match friends.tie {
        Tie::Together => Template::SessionWith { names },
        Tie::Possible => Template::SessionAlsoPlaying { names },
    })
}

/// Ce que la ligne écrit : `with`, ou « avec 5 amis ».
fn on_the_line(with: &str, friends: &SessionFriends, i18n: &I18n) -> String {
    if friends.names.len() <= NAMED {
        return with.to_owned();
    }
    let counted = match friends.tie {
        Tie::Together => Counted::SessionWithFriends,
        Tie::Possible => Counted::SessionAlsoPlayingFriends,
    };
    i18n.count(counted, friends.names.len() as u64)
}

/// La ligne des heures `hours`, suivie des amis de la session.
pub fn hours_with_friends(
    id: impl Into<ElementId>,
    hours: Div,
    friends: Option<&SessionFriends>,
    i18n: &I18n,
    colors: &Colors,
) -> Div {
    let Some(friends) = friends else {
        return hours;
    };
    let with = with_friends(friends, i18n);
    let style = NameStyle {
        size: type_size::SMALL,
        weight: FontWeight::NORMAL,
        color: colors.text_secondary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    };
    let dot = div()
        .flex_none()
        .mx(px(6.))
        .text_size(type_size::SMALL)
        .text_color(colors.text_secondary)
        .child("·");
    let shown = on_the_line(&with, friends, i18n);
    let names = short_label(id, shown, with, style).debug_selector(|| "session-with".into());
    div()
        .min_w_0()
        .flex()
        .items_baseline()
        .child(hours.flex_none())
        .child(dot)
        .child(div().flex_1().min_w_0().child(names))
}

/// La session `spoken` telle qu'elle se lit, amis compris.
pub fn spoken_with_friends(
    spoken: String,
    friends: Option<&SessionFriends>,
    i18n: &I18n,
) -> String {
    match friends {
        Some(friends) => i18n.template(Template::SessionWithAria {
            session: &spoken,
            with: &with_friends(friends, i18n),
        }),
        None => spoken,
    }
}

#[cfg(test)]
mod tests {
    use tdj_core::format::Lang;

    use super::*;

    fn friends(tie: Tie, names: &[&str]) -> SessionFriends {
        let names = names.iter().map(|n| (*n).to_owned()).collect();
        SessionFriends { tie, names }
    }

    #[test]
    fn past_three_friends_the_line_counts_them() {
        let names = ["Ada", "Noé", "Zoé", "Ilan"];
        let line = |tie, count: usize, lang| {
            on_the_line("avec…", &friends(tie, &names[..count]), &I18n::new(lang))
        };
        assert_eq!(line(Tie::Together, 3, Lang::Fr), "avec…");
        assert_eq!(line(Tie::Together, 4, Lang::Fr), "avec 4\u{a0}amis");
        assert_eq!(line(Tie::Together, 4, Lang::En), "with 4 friends");
        assert_eq!(
            line(Tie::Possible, 4, Lang::Fr),
            "aussi en jeu\u{a0}: 4\u{a0}amis"
        );
        assert_eq!(line(Tie::Possible, 4, Lang::En), "also playing: 4 friends");
    }

    #[test]
    fn a_session_is_read_with_the_friends_it_names() {
        let spoken = |tie, names: &[&str], lang| {
            let friends = friends(tie, names);
            spoken_with_friends("hier".to_owned(), Some(&friends), &I18n::new(lang))
        };
        assert_eq!(
            spoken_with_friends("hier".to_owned(), None, &I18n::new(Lang::Fr)),
            "hier"
        );
        assert_eq!(spoken(Tie::Together, &["Ada"], Lang::Fr), "hier, avec Ada");
        assert_eq!(
            spoken(Tie::Together, &["Ada", "Noé", "Zoé"], Lang::Fr),
            "hier, avec Ada, Noé et Zoé"
        );
        assert_eq!(
            spoken(Tie::Together, &["Ada", "Noé"], Lang::En),
            "hier, with Ada and Noé"
        );
        // Le jeu n'a pas dit s'ils étaient ensemble : la ligne non plus.
        assert_eq!(
            spoken(Tie::Possible, &["Ada", "Noé"], Lang::Fr),
            "hier, aussi en jeu\u{a0}: Ada et Noé"
        );
        assert_eq!(
            spoken(Tie::Possible, &["Ada"], Lang::En),
            "hier, also playing: Ada"
        );
    }
}
