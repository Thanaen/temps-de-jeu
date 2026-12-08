//! La base, lue en lecture seule : son chemin, posé une fois au lancement, et
//! son ouverture à la première lecture. L'agent crée et migre la base ; tant
//! qu'elle n'existe pas, il n'y a rien à lire et la lecture rend `None`, qui
//! se réessaie.

use std::cell::RefCell;
use std::path::PathBuf;

use gpui::Global;
use tdj_store::ReadStore;

/// Global GPUI : chaque écran qui lit la base passe par lui.
pub struct Database {
    path: Option<PathBuf>,
    inner: RefCell<Inner>,
}

#[derive(Default)]
struct Inner {
    store: Option<ReadStore>,
    /// Le dernier échec journalisé : une erreur qui dure n'est écrite qu'une
    /// fois, pas à chaque seconde.
    reported: Option<String>,
}

impl Global for Database {}

impl Database {
    pub fn new(path: Option<PathBuf>) -> Database {
        Database {
            path,
            inner: RefCell::default(),
        }
    }

    /// Fait la requête sur la base ; `None` si la base n'est pas là ou si la
    /// lecture échoue (l'échec est journalisé une fois).
    pub fn read<T>(&self, query: impl FnOnce(&ReadStore) -> tdj_store::Result<T>) -> Option<T> {
        let mut inner = self.inner.borrow_mut();
        let outcome = self
            .open(&mut inner)
            .and_then(|store| query(store).map_err(Some));
        match outcome {
            Ok(value) => {
                inner.reported = None;
                Some(value)
            }
            Err(None) => None,
            Err(Some(error)) => {
                let message = error.to_string();
                if inner.reported.as_deref() != Some(&message) {
                    eprintln!("temps-de-jeu : lecture de la base : {message}");
                    inner.reported = Some(message);
                }
                None
            }
        }
    }

    /// `Err(None)` : la base n'existe pas encore.
    fn open<'a>(&self, inner: &'a mut Inner) -> Result<&'a ReadStore, Option<tdj_store::Error>> {
        if inner.store.is_none() {
            let path = self.path.as_ref().filter(|path| path.exists());
            let path = path.ok_or(None)?;
            inner.store = Some(ReadStore::open(path).map_err(Some)?);
        }
        Ok(inner.store.as_ref().expect("ouverte à l'instant"))
    }
}
