//! Point d'entrée de Temps de Jeu.
//!
//! Un seul exécutable, deux processus (plan, research.md R2) : sans argument,
//! l'interface ; avec `--agent`, le suivi en arrière-plan, qui ne charge
//! jamais GPUI.

use std::process::ExitCode;

use tdj_platform::spawn::{AGENT_ARG, ANCHOR_ARG, PLAYING_ARG, POPOVER_ARG};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == AGENT_ARG) {
        return tdj_agent::run(env!("CARGO_PKG_VERSION"));
    }
    // Le popover de la zone de notification, lancé par l'agent au clic sur
    // l'icône : `--anchor x,y,largeur,hauteur` situe l'icône.
    if args.iter().any(|arg| arg == POPOVER_ARG) {
        let anchor = args
            .iter()
            .skip_while(|arg| *arg != ANCHOR_ARG)
            .nth(1)
            .and_then(|text| tdj_ui::parse_anchor(text));
        let playing = args.iter().any(|arg| arg == PLAYING_ARG);
        tdj_ui::run_popover(anchor, playing, open_app);
        return ExitCode::SUCCESS;
    }
    // L'interface lance l'agent s'il ne répond pas, depuis ce même exécutable.
    tdj_ui::run(|| {
        let exe = std::env::current_exe()?;
        tdj_platform::spawn::spawn_detached(&exe, [AGENT_ARG])
    });
    ExitCode::SUCCESS
}

/// La fenêtre de l'app, depuis le popover : un processus à part, qui survit
/// au popover.
fn open_app() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    tdj_platform::spawn::spawn_detached(&exe, std::iter::empty::<&str>())
}
