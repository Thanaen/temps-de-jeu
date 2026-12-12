//! Visuel d'un jeu : sa jaquette, posée sur ses initiales dans un pavé 2:3.
//! Sans jaquette (pas encore reçue, accès à Internet coupé, boutique qui ne
//! la connaît pas, fichier illisible), les initiales restent : c'est le
//! visuel de remplacement (US 3, scénario 5). Une jaquette apparaît par un
//! fondu de 200 ms, une seule fois par lancement de l'app, mouvement réduit
//! compris (design-system.md, section 5).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Animation, AnimationExt as _, Div, ElementId, FontWeight, Global, IntoElement as _, ObjectFit,
    ParentElement as _, SharedString, Styled as _, StyledImage as _, div, img, px,
};
use tdj_store::GameId;

use crate::data::Database;
use crate::icon::Icon;
use crate::theme::{Colors, font, motion, radius};

/// Global GPUI : la jaquette de chaque jeu, relue quand la base change.
pub struct Covers {
    /// Le dossier des jaquettes, à côté de la base ; `None` sans base.
    dir: Option<PathBuf>,
    files: HashMap<GameId, Arc<Path>>,
    /// La version des données lue en dernier ; `None` tant que la base n'a
    /// pas pu être lue.
    version: Option<u64>,
    /// Les jaquettes dont le fondu est fini : elles s'affichent d'un coup.
    faded: Rc<RefCell<HashSet<Arc<Path>>>>,
}

impl Global for Covers {}

impl Covers {
    pub fn new(database: Option<&Path>) -> Covers {
        Covers {
            dir: database
                .and_then(Path::parent)
                .map(|dir| dir.join(tdj_store::COVERS_DIR)),
            files: HashMap::new(),
            version: None,
            faded: Rc::default(),
        }
    }

    /// Relit les jaquettes si les données ont changé depuis la dernière
    /// lecture (`version` : [`crate::feed::Feed::data_version`]).
    pub fn refresh(&mut self, version: u64, database: &Database) {
        if self.version == Some(version) {
            return;
        }
        let Some(dir) = &self.dir else {
            return;
        };
        if let Some(covers) = database.read(|store| store.covers()) {
            self.files = covers
                .into_iter()
                .map(|(game, file)| (game, Arc::from(dir.join(file))))
                .collect();
            self.version = Some(version);
        }
    }

    /// Le fichier de jaquette que le visuel de `game` affiche.
    #[cfg(test)]
    pub fn file(&self, game: GameId) -> Option<&Path> {
        self.files.get(&game).map(|path| &**path)
    }

    /// Le visuel du jeu `game`, de `width` px de large. Décoratif, comme les
    /// initiales : le nom du jeu à côté suffit à un lecteur d'écran.
    pub fn visual(&self, game: GameId, name: &str, width: f32, colors: &Colors) -> Div {
        let tile = monogram(name, width, colors);
        let Some(path) = self.files.get(&game) else {
            return tile;
        };
        // Dans le contour du pavé, qui reste autour de l'image comme dans
        // la maquette. Un fichier illisible ne dessine rien : les initiales
        // restent visibles dessous.
        let image = img(Arc::clone(path))
            .absolute()
            .inset_0()
            .size_full()
            .rounded(radius::COVER - px(1.))
            .object_fit(ObjectFit::Cover)
            .with_fallback(|| div().into_any_element());
        let tile = tile.relative();
        if self.faded.borrow().contains(path) {
            return tile.child(image);
        }
        let faded = Rc::clone(&self.faded);
        let done = Arc::clone(path);
        tile.child(image.with_animation(
            ElementId::Name(path.to_string_lossy().into_owned().into()),
            Animation::new(motion::BASE).with_easing(motion::ease_out),
            move |image, t| {
                if t >= 1. {
                    faded.borrow_mut().insert(Arc::clone(&done));
                }
                image.opacity(t)
            },
        ))
    }
}

/// Les initiales des deux premiers mots : « Rouille & Braise » donne « RB ».
fn initials(name: &str) -> String {
    name.split(|c: char| c.is_whitespace() || matches!(c, '.' | '-' | '_' | ':'))
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .take(2)
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .flat_map(char::to_uppercase)
        .collect()
}

/// Pavé de `width` px de large et `1,5 × width` de haut, aux initiales du jeu.
fn monogram(name: &str, width: f32, colors: &Colors) -> Div {
    let initials = initials(name);
    let tile = div()
        .flex_none()
        .w(px(width))
        .h(px((width * 1.5).round()))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::COVER)
        .border_1()
        .border_color(colors.border_subtle)
        .bg(colors.bg_raised)
        .text_color(colors.text_secondary);
    if initials.is_empty() {
        tile.child(
            Icon::Gamepad.element(px((width * 0.45).round().max(12.)), colors.text_secondary),
        )
    } else {
        tile.font_family(font::TEXT)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px((width * 0.34).round().max(11.)))
            .child(SharedString::from(initials))
    }
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn initials_come_from_the_first_two_words() {
        assert_eq!(initials("Astérie"), "A");
        assert_eq!(initials("Rouille & Braise"), "RB");
        assert_eq!(initials("Le Dernier Phare"), "LD");
        assert_eq!(initials("hades_ii.exe"), "HI");
        assert_eq!(initials("éclat"), "É");
        assert_eq!(initials("…"), "");
    }
}
