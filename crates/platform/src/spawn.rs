//! Lancement d'un processus détaché (T016, research.md R2) : l'agent lancé
//! par l'interface doit lui survivre.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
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

/// Le fichier qui lance l'app : l'exécutable courant, ou, dans une AppImage,
/// l'AppImage elle-même. L'exécutable y vit dans un montage qui disparaît
/// avec le processus : ni l'entrée de démarrage ni un processus qui survit à
/// celui-ci ne peuvent s'y fier.
pub fn app_executable() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    if cfg!(target_os = "linux")
        && let (Some(mount), Some(image)) =
            (std::env::var_os("APPDIR"), std::env::var_os("APPIMAGE"))
        && let Some(image) = appimage_of(&exe, Path::new(&mount), Path::new(&image))
    {
        return Ok(image.to_owned());
    }
    Ok(exe)
}

/// `image`, si `exe` vient de son montage. Sinon, les deux variables sont
/// celles d'une autre AppImage, qui a lancé l'app et les lui a laissées.
fn appimage_of<'a>(exe: &Path, mount: &Path, image: &'a Path) -> Option<&'a Path> {
    (mount.is_absolute() && image.is_absolute() && exe.starts_with(mount)).then_some(image)
}

/// Ouvre la fenêtre de l'app : son exécutable, sans argument, détaché.
pub fn open_app() -> io::Result<()> {
    spawn_detached(&app_executable()?, std::iter::empty::<&str>())
}

/// Lance `command`, que son parent garde : sans console sous Windows, où
/// l'enfant peut aussi prendre le premier plan, que le clic sur l'icône a
/// donné à l'agent et qu'il lui passe.
pub fn spawn_attached(command: &mut Command) -> io::Result<Child> {
    without_console(command);
    let child = command.spawn()?;
    #[cfg(windows)]
    crate::windows::allow_foreground(child.id());
    Ok(child)
}

/// Évite qu'une console s'ouvre avec `command` sous Windows. Sans effet
/// ailleurs.
pub fn without_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn only_the_appimage_that_holds_the_executable_launches_the_app() {
        let image = Path::new("/home/a/Apps/TempsDeJeu.AppImage");
        let mount = Path::new("/tmp/.mount_TempsDabc");
        let inside = mount.join("usr/bin/temps-de-jeu");
        assert_eq!(appimage_of(&inside, mount, image), Some(image));
        // Lancée par l'AppImage d'un autre programme.
        let outside = Path::new("/opt/tdj/temps-de-jeu");
        assert_eq!(appimage_of(outside, mount, image), None);
        assert_eq!(appimage_of(outside, Path::new(""), image), None);
    }
}
