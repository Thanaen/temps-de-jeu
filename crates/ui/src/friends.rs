//! Les amis d'une session (specs/002-amis-de-jeu), écrits après ses heures :
//! « 21:14 – 22:55 · avec Ada et Noé », ou « avec 5 amis » s'ils sont plus
//! de trois. Les heures restent entières, les noms cèdent la place ; tous se
//! lisent alors en infobulle.

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement as _, ParentElement as _, Styled as _, div, px,
};

use crate::i18n::{Counted, I18n, Template};
use crate::name::{NameStyle, short_label};
use crate::theme::{Colors, type_size};

/// Amis nommés sur la ligne ; au-delà, ils sont comptés.
const NAMED: usize = 3;

/// « avec Ada et Noé », ou `None` sans ami.
fn with_friends(friends: &[String], i18n: &I18n) -> Option<String> {
    (!friends.is_empty()).then(|| {
        i18n.template(Template::SessionWith {
            names: &i18n.list(friends),
        })
    })
}

/// Ce que la ligne écrit : `with`, ou « avec 5 amis ».
fn on_the_line(with: &str, friends: &[String], i18n: &I18n) -> String {
    if friends.len() > NAMED {
        i18n.count(Counted::SessionWithFriends, friends.len() as u64)
    } else {
        with.to_owned()
    }
}

/// La ligne des heures `hours`, suivie des amis de la session.
pub fn hours_with_friends(
    id: impl Into<ElementId>,
    hours: Div,
    friends: &[String],
    i18n: &I18n,
    colors: &Colors,
) -> Div {
    let Some(with) = with_friends(friends, i18n) else {
        return hours;
    };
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
pub fn spoken_with_friends(spoken: String, friends: &[String], i18n: &I18n) -> String {
    match with_friends(friends, i18n) {
        Some(with) => i18n.template(Template::SessionWithAria {
            session: &spoken,
            with: &with,
        }),
        None => spoken,
    }
}

#[cfg(test)]
mod tests {
    use tdj_core::format::Lang;

    use super::*;

    #[test]
    fn past_three_friends_the_line_counts_them() {
        let names = ["Ada", "Noé", "Zoé", "Ilan"].map(str::to_owned);
        let line = |count: usize, lang| on_the_line("avec…", &names[..count], &I18n::new(lang));
        assert_eq!(line(3, Lang::Fr), "avec…");
        assert_eq!(line(4, Lang::Fr), "avec 4\u{a0}amis");
        assert_eq!(line(4, Lang::En), "with 4 friends");
    }

    #[test]
    fn a_session_is_read_with_the_friends_it_was_played_with() {
        let spoken = |friends: &[&str], lang| {
            let friends: Vec<String> = friends.iter().map(|f| (*f).to_owned()).collect();
            spoken_with_friends("hier".to_owned(), &friends, &I18n::new(lang))
        };
        assert_eq!(spoken(&[], Lang::Fr), "hier");
        assert_eq!(spoken(&["Ada"], Lang::Fr), "hier, avec Ada");
        assert_eq!(
            spoken(&["Ada", "Noé", "Zoé"], Lang::Fr),
            "hier, avec Ada, Noé et Zoé"
        );
        assert_eq!(spoken(&["Ada", "Noé"], Lang::En), "hier, with Ada and Noé");
    }
}
