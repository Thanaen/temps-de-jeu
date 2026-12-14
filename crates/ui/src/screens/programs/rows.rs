//! Les lignes d'un écran de programmes : ce que dit la base, le focus de
//! chaque ligne, et les demandes envoyées, dont la ligne est déjà partie.

use std::collections::HashMap;

use tdj_core::model::ProgramId;
use tdj_store::{DismissedProgram, UnrecognizedProgram};

use crate::name::middle_cut;

/// Un programme d'une liste.
pub(super) trait Listed {
    fn id(&self) -> ProgramId;
    /// Le nom de l'exécutable, tel que l'agent l'affiche.
    fn name(&self) -> &str;
}

impl Listed for UnrecognizedProgram {
    fn id(&self) -> ProgramId {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

impl Listed for DismissedProgram {
    fn id(&self) -> ProgramId {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// Un programme tel que les messages le nomment : coupé au milieu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Named {
    pub(super) id: ProgramId,
    pub(super) name: String,
}

impl Named {
    fn of(program: &impl Listed) -> Named {
        Named {
            id: program.id(),
            name: middle_cut(program.name()),
        }
    }
}

/// Une ligne retirée au clic.
pub(super) struct Taken {
    pub(super) program: Named,
    /// La ligne qui prend le focus : la suivante, ou la précédente si
    /// c'était la dernière ; `None` la liste vidée.
    pub(super) next: Option<ProgramId>,
}

/// Les lignes d'un écran, et les boutons `B` de chacune.
pub(super) struct Rows<P, B> {
    /// Ce que dit la base, à la dernière lecture réussie.
    programs: Vec<P>,
    /// Gardés d'une lecture à l'autre, par programme : le focus reste sur
    /// sa ligne.
    buttons: HashMap<ProgramId, B>,
    /// Demandes envoyées, sans réponse encore : leur ligne est déjà partie.
    asked: Vec<ProgramId>,
}

impl<P: Listed, B> Rows<P, B> {
    pub(super) fn new() -> Rows<P, B> {
        Rows {
            programs: Vec::new(),
            buttons: HashMap::new(),
            asked: Vec::new(),
        }
    }

    /// Les lignes affichées, dans l'ordre.
    pub(super) fn visible(&self) -> impl Iterator<Item = &P> {
        self.programs
            .iter()
            .filter(|program| !self.asked.contains(&program.id()))
    }

    pub(super) fn listed(&self, program: ProgramId) -> bool {
        self.programs.iter().any(|listed| listed.id() == program)
    }

    /// Dans la liste ou non : `None` tant qu'une demande sur le programme
    /// attend sa réponse.
    pub(super) fn listing(&self, program: ProgramId) -> Option<bool> {
        (!self.asked.contains(&program)).then(|| self.listed(program))
    }

    pub(super) fn buttons(&self, program: ProgramId) -> Option<&B> {
        self.buttons.get(&program)
    }

    /// Les boutons de toutes les lignes, affichées ou non.
    pub(super) fn all_buttons(&self) -> impl Iterator<Item = &B> {
        self.buttons.values()
    }

    /// La liste que la base vient de dire. Une ligne déjà là garde ses
    /// boutons ; une nouvelle en reçoit de `new`.
    pub(super) fn set(&mut self, programs: Vec<P>, mut new: impl FnMut() -> B) {
        let mut previous = std::mem::take(&mut self.buttons);
        self.buttons = programs
            .iter()
            .map(|program| {
                let buttons = previous.remove(&program.id()).unwrap_or_else(&mut new);
                (program.id(), buttons)
            })
            .collect();
        self.programs = programs;
    }

    /// Retire la ligne de `program` en attendant la réponse à sa demande ;
    /// `None` si elle n'est plus affichée : un second clic ne renvoie rien.
    pub(super) fn take(&mut self, program: ProgramId) -> Option<Taken> {
        let shown: Vec<&P> = self.visible().collect();
        let index = shown.iter().position(|p| p.id() == program)?;
        let named = Named::of(shown[index]);
        let next = shown
            .get(index + 1)
            .or_else(|| index.checked_sub(1).and_then(|before| shown.get(before)))
            .map(|next| next.id());
        self.asked.push(program);
        Some(Taken {
            program: named,
            next,
        })
    }

    /// La réponse à la demande sur `program` est arrivée.
    pub(super) fn answered(&mut self, program: ProgramId) {
        self.asked.retain(|id| *id != program);
    }
}
