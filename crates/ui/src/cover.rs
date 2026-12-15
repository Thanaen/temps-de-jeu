//! Visuel d'un jeu : sa jaquette, posée sur ses initiales dans un pavé 2:3.
//! Sans jaquette (pas encore reçue, accès à Internet coupé, boutique qui ne
//! la connaît pas, fichier illisible), les initiales restent : c'est le
//! visuel de remplacement (US 3, scénario 5). Une jaquette apparaît par un
//! fondu de 200 ms, une seule fois par lancement de l'app, mouvement réduit
//! compris (design-system.md, section 5).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, BorrowAppContext as _, Div, Entity, FontWeight, Global, ImgResourceLoader, IntoElement,
    ObjectFit, ParentElement as _, RenderOnce, Resource, SharedString, Styled as _,
    StyledImage as _, Window, div, img, px,
};
use tdj_core::tint::CoverTint;
use tdj_store::GameId;

use crate::data::Database;
use crate::feed::Feed;
use crate::icon::Icon;
use crate::theme::{Colors, font, motion, radius};

/// Global GPUI : la jaquette de chaque jeu, relue quand la base change.
pub struct Covers {
    /// Le dossier des jaquettes, à côté de la base ; `None` sans base.
    dir: Option<PathBuf>,
    files: HashMap<GameId, Arc<Path>>,
    /// La teinte des jaquettes colorées (#115), pour les barres de l'accueil.
    tints: HashMap<GameId, CoverTint>,
    /// La version des données lue en dernier ; `None` tant que la base n'a
    /// pas pu être lue.
    version: Option<u64>,
    fades: Fades,
}

impl Global for Covers {}

impl Covers {
    /// Pose le global et le fait suivre les données : relu à chaque
    /// changement du flux, avant que les écrans ne se redessinent.
    pub fn install(database: Option<&Path>, feed: &Entity<Feed>, cx: &mut App) {
        cx.set_global(Covers {
            dir: database.map(tdj_store::covers_dir),
            files: HashMap::new(),
            tints: HashMap::new(),
            version: None,
            fades: Fades::default(),
        });
        let refresh = |feed: Entity<Feed>, cx: &mut App| {
            let version = feed.read(cx).data_version();
            cx.update_global::<Covers, _>(|covers, cx| {
                covers.refresh(version, cx.global::<Database>());
            });
        };
        refresh(feed.clone(), cx);
        cx.observe(feed, refresh).detach();
    }

    /// Relit les jaquettes si les données ont changé depuis la dernière
    /// lecture (`version` : [`Feed::data_version`]).
    fn refresh(&mut self, version: u64, database: &Database) {
        if self.version == Some(version) {
            return;
        }
        let Some(dir) = &self.dir else {
            return;
        };
        // Une base que l'agent n'a pas encore migrée n'a pas de teintes : les
        // jaquettes s'affichent quand même, les barres restent grises.
        if let Some((covers, tints)) =
            database.read(|store| Ok((store.covers()?, store.cover_tints().unwrap_or_default())))
        {
            self.files = covers
                .into_iter()
                .map(|(game, file)| (game, Arc::from(dir.join(file))))
                .collect();
            self.tints = tints.into_iter().collect();
            self.version = Some(version);
        }
    }

    /// La teinte de la jaquette de chaque jeu qui en a une colorée.
    pub fn tints(&self) -> &HashMap<GameId, CoverTint> {
        &self.tints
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
        match self.files.get(&game) {
            Some(path) => tile.relative().child(CoverImage {
                path: Arc::clone(path),
                fades: self.fades.clone(),
            }),
            None => tile,
        }
    }
}

/// Quand chaque jaquette a été dessinée pour la première fois, image
/// décodée : son fondu part de là. Partagé par tous les visuels, que les
/// écrans recréent à chaque rendu.
#[derive(Clone, Default)]
struct Fades(Rc<RefCell<HashMap<Arc<Path>, Instant>>>);

/// La jaquette, dans le contour du pavé, qui reste autour de l'image comme
/// dans la maquette.
#[derive(IntoElement)]
struct CoverImage {
    path: Arc<Path>,
    fades: Fades,
}

impl RenderOnce for CoverImage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Le même chargement que celui de l'image, partagé par le cache de
        // GPUI : tant qu'il n'a pas fini, rien n'est dessiné et le fondu
        // n'a pas commencé. Un fichier illisible ne dessine jamais rien :
        // les initiales restent visibles dessous.
        let resource = Resource::from(Arc::clone(&self.path));
        let loaded = matches!(
            window.use_asset::<ImgResourceLoader>(&resource, cx),
            Some(Ok(_))
        );
        // Calculé ici plutôt que confié à `with_animation`, que GPUI saute en
        // mouvement réduit : ce fondu-là reste.
        let opacity = loaded.then(|| {
            let now = Instant::now();
            let since = *self
                .fades
                .0
                .borrow_mut()
                .entry(self.path.clone())
                .or_insert(now);
            let t = (now.duration_since(since).as_secs_f32() / motion::BASE.as_secs_f32()).min(1.);
            if t < 1. {
                window.request_animation_frame();
            }
            motion::ease_out(t)
        });
        img(self.path)
            .absolute()
            .inset_0()
            .size_full()
            .rounded(radius::COVER - px(1.))
            .object_fit(ObjectFit::Cover)
            .opacity(opacity.unwrap_or(0.))
            .with_fallback(|| div().into_any_element())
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
