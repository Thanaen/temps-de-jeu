//! Point d'entrée de Temps de Jeu.
//!
//! Un seul exécutable, deux processus (plan, research.md R2) : sans argument,
//! l'interface ; avec `--agent`, le suivi en arrière-plan (lot L12).

fn main() {
    if std::env::args().skip(1).any(|arg| arg == "--agent") {
        eprintln!("temps-de-jeu : l'agent de suivi n'existe pas encore (lot L12).");
        return;
    }
    tdj_ui::run();
}
