//! Les lignes d'une liste d'écran ([`Rows`]) : ce que dit la base, les
//! boutons de chaque ligne, gardés d'une lecture à l'autre, et les demandes
//! envoyées, dont la ligne est déjà partie.

use std::collections::HashMap;
use std::hash::Hash;

/// Une ligne d'une liste, que sa clé suit d'une lecture à l'autre.
pub(crate) trait Row {
    type Key: Copy + Eq + Hash;

    fn key(&self) -> Self::Key;
}

/// Une ligne retirée au clic.
pub(crate) struct Taken<'a, R: Row> {
    pub(crate) row: &'a R,
    /// La ligne qui prend le focus : la suivante, ou la précédente si
    /// c'était la dernière ; `None` la liste vidée.
    pub(crate) next: Option<R::Key>,
}

/// Les lignes d'une liste, et les boutons `B` de chacune.
pub(crate) struct Rows<R: Row, B> {
    /// Ce que dit la base, à la dernière lecture réussie.
    rows: Vec<R>,
    /// Gardés d'une lecture à l'autre, par ligne : le focus reste sur elle.
    buttons: HashMap<R::Key, B>,
    /// Demandes envoyées, sans réponse encore : leur ligne est déjà partie.
    asked: Vec<R::Key>,
}

impl<R: Row, B> Rows<R, B> {
    pub(crate) fn new() -> Rows<R, B> {
        Rows {
            rows: Vec::new(),
            buttons: HashMap::new(),
            asked: Vec::new(),
        }
    }

    /// Les lignes affichées, dans l'ordre.
    pub(crate) fn visible(&self) -> impl Iterator<Item = &R> {
        self.rows
            .iter()
            .filter(|row| !self.asked.contains(&row.key()))
    }

    pub(crate) fn listed(&self, key: R::Key) -> bool {
        self.rows.iter().any(|row| row.key() == key)
    }

    /// Dans la liste ou non : `None` tant qu'une demande sur la ligne
    /// attend sa réponse.
    pub(crate) fn listing(&self, key: R::Key) -> Option<bool> {
        (!self.waiting(key)).then(|| self.listed(key))
    }

    /// Une demande sur la ligne attend sa réponse : elle est déjà partie.
    pub(crate) fn waiting(&self, key: R::Key) -> bool {
        self.asked.contains(&key)
    }

    pub(crate) fn buttons(&self, key: R::Key) -> Option<&B> {
        self.buttons.get(&key)
    }

    /// Les boutons de toutes les lignes, affichées ou non.
    pub(crate) fn all_buttons(&self) -> impl Iterator<Item = &B> {
        self.buttons.values()
    }

    /// La liste que la base vient de dire. Une ligne déjà là garde ses
    /// boutons ; une nouvelle en reçoit de `new`.
    pub(crate) fn set(&mut self, rows: Vec<R>, mut new: impl FnMut() -> B) {
        let mut previous = std::mem::take(&mut self.buttons);
        self.buttons = rows
            .iter()
            .map(|row| {
                let buttons = previous.remove(&row.key()).unwrap_or_else(&mut new);
                (row.key(), buttons)
            })
            .collect();
        self.rows = rows;
    }

    /// Retire la ligne `key` en attendant la réponse à sa demande ; `None`
    /// si elle n'est plus affichée : un second clic ne renvoie rien.
    pub(crate) fn take(&mut self, key: R::Key) -> Option<Taken<'_, R>> {
        let shown: Vec<usize> = (0..self.rows.len())
            .filter(|at| !self.asked.contains(&self.rows[*at].key()))
            .collect();
        let index = shown.iter().position(|at| self.rows[*at].key() == key)?;
        let next = shown
            .get(index + 1)
            .or_else(|| index.checked_sub(1).and_then(|before| shown.get(before)))
            .map(|at| self.rows[*at].key());
        self.asked.push(key);
        Some(Taken {
            row: &self.rows[shown[index]],
            next,
        })
    }

    /// La réponse à la demande sur `key` est arrivée.
    pub(crate) fn answered(&mut self, key: R::Key) {
        self.asked.retain(|asked| *asked != key);
    }
}
