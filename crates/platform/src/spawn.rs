//! Lancement d'un processus détaché (T016, research.md R2) : l'agent lancé
//! par l'interface doit lui survivre.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// Argument qui fait de l'exécutable de l'app l'agent en arrière-plan, au
/// lancement par l'interface comme au démarrage de l'ordinateur.
pub const AGENT_ARG: &str = "--agent";

/// Lance `exe` avec `args`, sans console ni entrées-sorties partagées, dans
/// son propre groupe de processus : fermer l'interface ou son terminal ne
/// l'arrête pas.
pub fn spawn_detached<I, S>(exe: &Path, args: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = Command::new(exe);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    // Le processus vit sa vie ; un fil l'attend seulement pour qu'il ne
    // reste pas en zombie une fois fini, l'agent lançant des interfaces.
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Ouvre la fenêtre de l'app : l'exécutable courant, sans argument, détaché.
pub fn open_app() -> io::Result<()> {
    spawn_detached(&std::env::current_exe()?, std::iter::empty::<&str>())
}

/// Lance `command`, que son parent garde : sans console sous Windows, où
/// l'enfant peut aussi prendre le premier plan, que le clic sur l'icône a
/// donné à l'agent et qu'il lui passe.
pub fn spawn_attached(command: &mut Command) -> io::Result<Child> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let child = command.spawn()?;
    #[cfg(windows)]
    crate::windows::allow_foreground(child.id());
    Ok(child)
}
