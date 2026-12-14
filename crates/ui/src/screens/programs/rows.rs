//! Les programmes d'une liste : leur clé et leur nom, tel que les messages
//! le disent.

use tdj_core::model::ProgramId;
use tdj_store::{DismissedProgram, UnrecognizedProgram};

use crate::name::middle_cut;
use crate::screens::rows::Row;

/// Un programme d'une liste.
pub(super) trait Listed: Row<Key = ProgramId> {
    /// Le nom de l'exécutable, tel que l'agent l'affiche.
    fn name(&self) -> &str;
}

impl Row for UnrecognizedProgram {
    type Key = ProgramId;

    fn key(&self) -> ProgramId {
        self.id
    }
}

impl Listed for UnrecognizedProgram {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Row for DismissedProgram {
    type Key = ProgramId;

    fn key(&self) -> ProgramId {
        self.id
    }
}

impl Listed for DismissedProgram {
    fn name(&self) -> &str {
        &self.name
    }
}

/// Un programme tel que les messages le nomment : coupé au milieu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Named {
    pub(super) id: ProgramId,
    pub(super) name: String,
}

impl Named {
    pub(super) fn of(program: &impl Listed) -> Named {
        Named {
            id: program.key(),
            name: middle_cut(program.name()),
        }
    }
}
