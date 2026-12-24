//! Règles des adaptateurs Linux qui ne dépendent pas du système : elles se
//! testent sur les trois OS.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use tdj_core::clock::Timestamp;
use tdj_core::platform::{AutostartState, HourCycle, Weekday};

/// Type de session graphique, d'après l'environnement de l'agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Session {
    X11,
    Wayland,
    /// Ni l'un ni l'autre : session texte, ou agent lancé hors session.
    Unknown,
}

/// `XDG_SESSION_TYPE` d'abord ; à défaut, la présence d'un affichage.
/// `DISPLAY` existe aussi sous Wayland (XWayland) : Wayland l'emporte.
pub(crate) fn session(
    session_type: Option<&str>,
    wayland_display: Option<&str>,
    display: Option<&str>,
) -> Session {
    let set = |value: Option<&str>| value.is_some_and(|v| !v.is_empty());
    match session_type {
        Some("wayland") => Session::Wayland,
        Some("x11") => Session::X11,
        _ if set(wayland_display) => Session::Wayland,
        _ if set(display) => Session::X11,
        _ => Session::Unknown,
    }
}

/// L'exécutable d'un processus Wine ou Proton est le chargeur de Wine ; le
/// jeu est dans sa ligne de commande.
pub(crate) fn is_wine_loader(exe: &Path) -> bool {
    matches!(
        exe.file_name().and_then(|name| name.to_str()),
        Some("wine" | "wine64" | "wine-preloader" | "wine64-preloader")
    )
}

/// `reaper`, le processus par lequel Steam lance chaque jeu.
pub(crate) fn is_steam_reaper(exe: &Path) -> bool {
    exe.file_name().and_then(|name| name.to_str()) == Some("reaper")
}

/// Programme d'un processus Wine, d'après sa ligne de commande, où Wine
/// ne laisse que celle du programme (le chargeur retiré, parfois pas) :
/// - un chemin Windows (`Z:\…\Jeu.exe -arg`) pour un programme lancé par
///   Wine lui-même, Proton compris ;
/// - le chemin de l'hôte pour `wine /chemin/jeu.exe`, la façon de Lutris.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WineProgram {
    Windows(String),
    Host(PathBuf),
}

pub(crate) fn wine_program(argv: &[String]) -> Option<WineProgram> {
    let arg = argv
        .iter()
        .map(|arg| arg.trim().trim_matches('"'))
        .find(|arg| !is_wine_loader(Path::new(arg)))?;
    // Une ligne de commande entière dans un seul argument : on coupe après
    // `.exe`.
    let lower = arg.to_ascii_lowercase();
    let end = lower
        .match_indices(".exe")
        .map(|(at, _)| at + 4)
        .find(|end| matches!(lower.as_bytes().get(*end), None | Some(b' ')))
        .unwrap_or(arg.len());
    let program = &arg[..end];
    let bytes = program.as_bytes();
    if bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
    {
        Some(WineProgram::Windows(program.to_owned()))
    } else if program.starts_with('/') && lower[..end].ends_with(".exe") {
        Some(WineProgram::Host(PathBuf::from(program)))
    } else {
        None
    }
}

/// Où chercher sur le système hôte le fichier d'un chemin Windows, dans le
/// préfixe Wine donné : d'abord par le lien `dosdevices/x:` du préfixe, que
/// l'appelant résout ; sinon par les correspondances habituelles (`C:` vers
/// `drive_c`, `Z:` vers la racine).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct WinePath {
    pub via_device: PathBuf,
    pub usual: PathBuf,
}

pub(crate) fn wine_path(windows: &str, prefix: &Path) -> Option<WinePath> {
    let drive = windows.chars().next()?.to_ascii_lowercase();
    let rest: Vec<&str> = windows
        .get(3..)?
        .split(['\\', '/'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let device = unix_join(prefix.as_os_str(), &["dosdevices", &format!("{drive}:")]);
    let usual = match drive {
        'c' => unix_join(prefix.as_os_str(), &["drive_c"]),
        'z' => OsString::from("/"),
        _ => device.clone(),
    };
    Some(WinePath {
        via_device: unix_join(&device, &rest).into(),
        usual: unix_join(&usual, &rest).into(),
    })
}

/// Chemin Unix, joint par `/` sur tout hôte : `Path::join` lirait `c:` comme
/// un lecteur sous Windows, où ces règles sont aussi testées.
fn unix_join(base: &OsStr, parts: &[&str]) -> OsString {
    let mut path = base.to_os_string();
    for part in parts {
        if path.as_encoded_bytes().last() != Some(&b'/') {
            path.push("/");
        }
        path.push(part);
    }
    path
}

/// Langue de l'interface, en BCP 47, d'après les variables de locale :
/// `LANGUAGE` (liste GNU), `LC_ALL`, `LC_MESSAGES`, `LANG`. `fr_FR.UTF-8`
/// devient `fr-FR` ; la locale `C` ne dit rien.
pub(crate) fn language(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| var(name))
        .flat_map(|value| {
            value
                .split(':')
                .map(|item| locale_name(item).replace('_', "-"))
                .collect::<Vec<_>>()
        })
        .find(|tag| !tag.is_empty() && !is_c_locale(tag))
}

/// `fr_FR.UTF-8@euro` → `fr_FR`.
fn locale_name(value: &str) -> &str {
    &value[..value.find(['.', '@']).unwrap_or(value.len())]
}

fn is_c_locale(name: &str) -> bool {
    matches!(locale_name(name), "C" | "POSIX")
}

/// Bureau qui suit les réglages `org.gnome.desktop.interface` : GNOME
/// (« GNOME », « ubuntu:GNOME », « Budgie:GNOME »…) et Pantheon. Ailleurs,
/// le portail peut encore répondre pour `org.gnome.*`, mais avec la valeur
/// par défaut du schéma, que personne n'a choisie.
pub(crate) fn is_gnome(current_desktop: Option<&str>) -> bool {
    current_desktop.is_some_and(|desktop| {
        desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("gnome") || name == "Pantheon")
    })
}

/// Locale des dates choisie par la personne (`LC_ALL`, puis `LC_TIME`, puis
/// `LANG`) ; `None` pour aucune, ou pour la locale `C`, qui dirait dimanche
/// sans que personne l'ait choisi.
pub(crate) fn time_locale(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .find_map(|name| var(name).filter(|value| !value.is_empty()))
        .filter(|value| !is_c_locale(value))
}

/// Format des heures d'après le format d'heure de la locale glibc
/// (`T_FMT`) : `%r`, `%I` ou `%l` pour 12 heures, `%H`, `%k`, `%R` ou `%T`
/// pour 24. `None` sans heure.
pub(crate) fn hour_cycle(t_fmt: &str) -> Option<HourCycle> {
    let mut chars = t_fmt.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            continue;
        }
        // Les modificateurs de glibc (`%-I`, `%_H`, `%EH`, `%OI`) précèdent la
        // conversion.
        let conversion = chars.find(|c| !matches!(c, '-' | '_' | '0' | '^' | '#' | 'E' | 'O'));
        match conversion {
            Some('r' | 'I' | 'l') => return Some(HourCycle::H12),
            Some('H' | 'k' | 'R' | 'T') => return Some(HourCycle::H24),
            _ => {}
        }
    }
    None
}

/// Premier jour de la semaine d'après la locale glibc :
/// `_NL_TIME_WEEK_1STDAY` est une date (`19971130`, un dimanche, ou
/// `19971201`, un lundi) et `_NL_TIME_FIRST_WEEKDAY` le rang du premier jour
/// à partir d'elle (1 pour cette date même). Lundi pour une valeur absurde.
pub(crate) fn first_weekday(week_1stday: u32, first_weekday: u8) -> Weekday {
    const DAYS: [Weekday; 7] = [
        Weekday::Sunday,
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
    ];
    let (year, month, day) = (
        week_1stday / 10_000,
        week_1stday / 100 % 100,
        week_1stday % 100,
    );
    if !(1..=7).contains(&first_weekday) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Weekday::Monday;
    }
    // Jour de la semaine d'une date grégorienne (Sakamoto), 0 pour dimanche.
    const OFFSETS: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let base = (y + y / 4 - y / 100 + y / 400 + OFFSETS[month as usize - 1] + day) % 7;
    DAYS[(base as usize + usize::from(first_weekday) - 1) % 7]
}

/// État du démarrage automatique d'après le fichier `.desktop` de
/// `~/.config/autostart` : absent, désactivé (`Hidden=true`, ou
/// `X-GNOME-Autostart-enabled=false` des réglages de GNOME, et de même pour
/// MATE), ou actif.
pub(crate) fn autostart_state(entry: Option<&str>) -> AutostartState {
    let Some(entry) = entry else {
        return AutostartState::NotRegistered;
    };
    let disabled = desktop_entry(entry).any(|(key, value)| {
        let yes = matches!(value, "true" | "1");
        let no = matches!(value, "false" | "0");
        // `X-GNOME-Autostart-enabled`, `X-MATE-Autostart-enabled`…
        let enabled_key = key.starts_with("X-") && key.ends_with("-Autostart-enabled");
        (key == "Hidden" && yes) || (enabled_key && no)
    });
    if disabled {
        AutostartState::DisabledByUser
    } else {
        AutostartState::Enabled
    }
}

/// Ce que lance le fichier (`Exec`) : seule clé que l'app remet à jour, les
/// autres (un délai ajouté par le bureau) restent celles de la personne.
pub(crate) fn desktop_exec(entry: &str) -> Option<&str> {
    desktop_entry(entry).find_map(|(key, value)| (key == "Exec").then_some(value))
}

/// Les clés de la section `[Desktop Entry]`.
fn desktop_entry(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut in_entry = false;
    text.lines().map(str::trim).filter_map(move |line| {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            return None;
        }
        let (key, value) = line.split_once('=')?;
        in_entry.then(|| (key.trim(), value.trim()))
    })
}

/// Fichier `.desktop` qui lance l'agent à l'ouverture de session.
pub(crate) fn autostart_entry(name: &str, exe: &Path, args: &[&str]) -> String {
    let exe = exe.to_string_lossy();
    let exec: Vec<String> = std::iter::once(exe.as_ref())
        .chain(args.iter().copied())
        .map(exec_arg)
        .collect();
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec={}\nTryExec={}\nNoDisplay=true\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exec.join(" "),
        desktop_string(&exe),
    )
}

/// Fichier `.desktop` de l'AppImage dans le menu des applications. Son nom et
/// celui de l'icône sont l'`app_id` des fenêtres : le bureau les y rattache.
pub(crate) fn menu_entry(name: &str, id: &str, exe: &Path) -> String {
    let exe = exe.to_string_lossy();
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec={}\nTryExec={}\nIcon={id}\nTerminal=false\nCategories=Game;Utility;\nStartupWMClass={id}\n",
        exec_arg(&exe),
        desktop_string(&exe),
    )
}

/// Une valeur de type chaîne : `TryExec`, sans quoi le bureau montrerait ou
/// lancerait une app supprimée.
fn desktop_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\n', "\\n")
}

/// Un argument de la clé `Exec` (spécification Desktop Entry) : entre
/// guillemets s'il contient un caractère réservé, avec `"`, `` ` ``, `$` et
/// `\` échappés ; puis `\` doublé (échappement des chaînes du fichier) et
/// `%` doublé (codes de champ).
fn exec_arg(arg: &str) -> String {
    const RESERVED: &str = " \t\n\"'\\><~|&;$*?#()`";
    let quoted = if arg.is_empty() || arg.contains(|c| RESERVED.contains(c)) {
        let mut out = String::from("\"");
        for c in arg.chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    } else {
        arg.to_owned()
    };
    quoted
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('%', "%%")
}

/// Nom du fichier `.desktop` : `Temps de Jeu` → `temps-de-jeu.desktop`.
pub(crate) fn desktop_file_name(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    format!("{stem}.desktop")
}

/// `AnimationDurationFactor` de la section `[KDE]` de `kdeglobals` : `0`
/// coupe les animations.
pub(crate) fn kde_animations_off(kdeglobals: &str) -> Option<bool> {
    let mut in_kde = false;
    for line in kdeglobals.lines().map(str::trim) {
        if line.starts_with('[') {
            in_kde = line == "[KDE]";
        } else if in_kde && let Some(factor) = line.strip_prefix("AnimationDurationFactor=") {
            return factor
                .trim()
                .parse::<f64>()
                .ok()
                .map(|factor| factor == 0.0);
        }
    }
    None
}

/// Inactivité par `ext-idle-notify-v1` : le compositeur dit seulement « plus
/// d'action depuis `timeout` » puis « de nouveau une action ». Tant que la
/// personne agit, la dernière action est maintenant ; après l'annonce, elle
/// date d'un `timeout` avant, et ne bouge plus jusqu'à la reprise.
#[derive(Debug)]
pub(crate) struct IdleNotice {
    timeout_ms: i64,
    idle_since: Option<Timestamp>,
}

impl IdleNotice {
    pub(crate) fn new(timeout_ms: u32) -> IdleNotice {
        IdleNotice {
            timeout_ms: i64::from(timeout_ms),
            idle_since: None,
        }
    }

    pub(crate) fn idled(&mut self, now: Timestamp) {
        if self.idle_since.is_none() {
            self.idle_since = Some(Timestamp(now.0 - self.timeout_ms));
        }
    }

    pub(crate) fn resumed(&mut self) {
        self.idle_since = None;
    }

    pub(crate) fn last_input(&self, now: Timestamp) -> Timestamp {
        self.idle_since.unwrap_or(now)
    }
}

/// La ligne de commande (`/proc/<pid>/cmdline`) d'un serveur XWayland qui
/// sert `display` (`:0`, `:0.0`, `unix:0`). Celle d'un zombie est vide.
pub(crate) fn xwayland_serves(cmdline: &[u8], display: &str) -> bool {
    let Some(number) = display
        .rsplit_once(':')
        .map(|(_, screen)| screen.split('.').next().unwrap_or(screen))
    else {
        return false;
    };
    let mut args = cmdline.split(|b| *b == 0);
    let is_xwayland = args
        .next()
        .is_some_and(|program| program.rsplit(|b| *b == b'/').next() == Some(b"Xwayland"));
    is_xwayland
        && args.any(|arg| arg.strip_prefix(b":") == Some(number.as_bytes()) && !number.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xwayland_server() {
        let mutter = b"/usr/bin/Xwayland\0:0\0-rootless\0-noreset\0-listenfd\0-initfd\0";
        assert!(xwayland_serves(mutter, ":0"));
        assert!(xwayland_serves(mutter, ":0.0"));
        assert!(xwayland_serves(mutter, "unix:0"));
        // Le XWayland de gamescope sert un autre écran.
        assert!(!xwayland_serves(b"Xwayland\0:2\0-rootless\0", ":0"));
        assert!(!xwayland_serves(b"Xwayland\0:10\0", ":1"));
        // Un zombie n'a plus de ligne de commande.
        assert!(!xwayland_serves(b"", ":0"));
        assert!(!xwayland_serves(b"/usr/bin/Xorg\0:0\0", ":0"));
        assert!(!xwayland_serves(mutter, ""));
    }

    #[test]
    fn gnome_settings_are_read_on_gnome_only() {
        assert!(is_gnome(Some("GNOME")));
        assert!(is_gnome(Some("ubuntu:GNOME")));
        assert!(is_gnome(Some("Budgie:GNOME")));
        assert!(!is_gnome(Some("KDE")));
        assert!(!is_gnome(Some("XFCE")));
        assert!(is_gnome(Some("GNOME-Flashback:GNOME")));
        assert!(is_gnome(Some("Pantheon")));
        assert!(!is_gnome(Some("X-Cinnamon")));
        assert!(!is_gnome(None));
    }

    #[test]
    fn hour_cycle_of_the_locale() {
        // en_US, fr_FR, de_DE, ja_JP de glibc.
        assert_eq!(hour_cycle("%r"), Some(HourCycle::H12));
        assert_eq!(hour_cycle("%T"), Some(HourCycle::H24));
        assert_eq!(hour_cycle("%H:%M:%S"), Some(HourCycle::H24));
        assert_eq!(hour_cycle("%H時%M分%S秒"), Some(HourCycle::H24));
        assert_eq!(hour_cycle("%l:%M:%S %p"), Some(HourCycle::H12));
        assert_eq!(hour_cycle("%-I:%M %p"), Some(HourCycle::H12));
        assert_eq!(hour_cycle("100%% %M"), None);
        assert_eq!(hour_cycle(""), None);
    }

    #[test]
    fn session_type() {
        assert_eq!(session(Some("wayland"), None, Some(":0")), Session::Wayland);
        assert_eq!(session(Some("x11"), None, Some(":0")), Session::X11);
        assert_eq!(
            session(Some("tty"), Some("wayland-0"), Some(":0")),
            Session::Wayland
        );
        assert_eq!(session(None, Some(""), Some(":1")), Session::X11);
        assert_eq!(session(None, None, None), Session::Unknown);
    }

    #[test]
    fn wine_and_steam_processes() {
        assert!(is_wine_loader(Path::new(
            "/home/a/.steam/steam/steamapps/common/Proton 9.0 (Beta)/files/bin/wine64-preloader"
        )));
        assert!(is_wine_loader(Path::new("/usr/bin/wine")));
        assert!(!is_wine_loader(Path::new("/usr/bin/wineserver")));
        assert!(is_steam_reaper(Path::new(
            "/home/a/.local/share/Steam/ubuntu12_32/reaper"
        )));
    }

    #[test]
    fn program_in_a_wine_command_line() {
        let argv = |args: &[&str]| args.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let windows = |path: &str| Some(WineProgram::Windows(path.into()));
        assert_eq!(
            wine_program(&argv(&[
                r"Z:\home\a\.steam\steam\steamapps\common\Elden Ring\Game\eldenring.exe",
                "-eac-nop-loaded"
            ])),
            windows(r"Z:\home\a\.steam\steam\steamapps\common\Elden Ring\Game\eldenring.exe")
        );
        assert_eq!(
            wine_program(&argv(&[
                "/opt/wine/bin/wine64-preloader",
                "/opt/wine/bin/wine64",
                r"C:\Program Files\Jeu\Jeu.EXE -windowed"
            ])),
            windows(r"C:\Program Files\Jeu\Jeu.EXE")
        );
        assert_eq!(
            wine_program(&argv(&[r"c:/windows/system32/services.exe"])),
            windows("c:/windows/system32/services.exe")
        );
        // Lutris : `wine /chemin/jeu.exe`.
        assert_eq!(
            wine_program(&argv(&[
                "/usr/lib/wine/wine64-preloader",
                "/home/a/Games/jeu/Jeu.exe",
                "-arg"
            ])),
            Some(WineProgram::Host("/home/a/Games/jeu/Jeu.exe".into()))
        );
        assert_eq!(wine_program(&argv(&["jeu.exe"])), None);
        assert_eq!(wine_program(&argv(&["/usr/bin/wineserver"])), None);
        assert_eq!(wine_program(&argv(&[])), None);
    }

    #[test]
    fn windows_path_on_the_host() {
        let prefix = Path::new("/home/a/.wine");
        assert_eq!(
            wine_path(r"C:\Program Files\Jeu\Jeu.exe", prefix),
            Some(WinePath {
                via_device: "/home/a/.wine/dosdevices/c:/Program Files/Jeu/Jeu.exe".into(),
                usual: "/home/a/.wine/drive_c/Program Files/Jeu/Jeu.exe".into(),
            })
        );
        assert_eq!(
            wine_path(r"Z:\home\a\Jeux\Jeu.exe", prefix).unwrap().usual,
            PathBuf::from("/home/a/Jeux/Jeu.exe")
        );
        assert_eq!(
            wine_path(r"D:\Jeu.exe", prefix).unwrap().usual,
            PathBuf::from("/home/a/.wine/dosdevices/d:/Jeu.exe")
        );
        assert_eq!(wine_path("C:", prefix), None);
    }

    #[test]
    fn language_from_the_locale() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            }
        };
        assert_eq!(
            language(env(&[("LANG", "fr_FR.UTF-8")])),
            Some("fr-FR".into())
        );
        assert_eq!(
            language(env(&[("LANGUAGE", "de_CH:de"), ("LANG", "fr_FR.UTF-8")])),
            Some("de-CH".into())
        );
        assert_eq!(
            language(env(&[("LC_ALL", "C.UTF-8"), ("LANG", "pt_BR@latin")])),
            Some("pt-BR".into())
        );
        assert_eq!(language(env(&[("LANG", "C")])), None);
        assert_eq!(language(env(&[])), None);

        assert_eq!(
            time_locale(env(&[("LC_TIME", "fr_FR.UTF-8"), ("LANG", "en_US.UTF-8")])),
            Some("fr_FR.UTF-8".into())
        );
        assert_eq!(
            time_locale(env(&[("LC_ALL", ""), ("LANG", "de_DE.UTF-8")])),
            Some("de_DE.UTF-8".into())
        );
        assert_eq!(time_locale(env(&[("LANG", "C.UTF-8")])), None);
        assert_eq!(time_locale(env(&[("LC_ALL", "POSIX")])), None);
        assert_eq!(time_locale(env(&[])), None);
    }

    #[test]
    fn first_day_of_the_week() {
        // en_US, fr_FR (1997-11-30 est un dimanche), et les locales qui
        // partent d'un lundi.
        assert_eq!(first_weekday(19_971_130, 1), Weekday::Sunday);
        assert_eq!(first_weekday(19_971_130, 2), Weekday::Monday);
        assert_eq!(first_weekday(19_971_201, 1), Weekday::Monday);
        assert_eq!(first_weekday(19_971_130, 7), Weekday::Saturday);
        assert_eq!(first_weekday(0, 1), Weekday::Monday);
        assert_eq!(first_weekday(19_971_130, 0), Weekday::Monday);
    }

    #[test]
    fn autostart_file() {
        assert_eq!(autostart_state(None), AutostartState::NotRegistered);
        let entry = autostart_entry(
            "Temps de Jeu",
            Path::new("/opt/Temps de Jeu/temps-de-jeu"),
            &["--agent"],
        );
        assert!(entry.contains("\nExec=\"/opt/Temps de Jeu/temps-de-jeu\" --agent\n"));
        assert!(entry.contains("\nTryExec=/opt/Temps de Jeu/temps-de-jeu\n"));
        assert_eq!(autostart_state(Some(&entry)), AutostartState::Enabled);
        let gnome = entry.replace(
            "X-GNOME-Autostart-enabled=true",
            "X-GNOME-Autostart-enabled=false",
        );
        assert_eq!(
            autostart_state(Some(&gnome)),
            AutostartState::DisabledByUser
        );
        let hidden = format!("{entry}Hidden=true\n");
        assert_eq!(
            autostart_state(Some(&hidden)),
            AutostartState::DisabledByUser
        );
        let mate = format!("{entry}X-MATE-Autostart-enabled=false\n");
        assert_eq!(autostart_state(Some(&mate)), AutostartState::DisabledByUser);
        assert_eq!(
            autostart_state(Some(&format!("{entry}Hidden=1\n"))),
            AutostartState::DisabledByUser
        );
        // Une clé d'une autre section ne compte pas.
        let other = format!("{entry}[Desktop Action x]\nHidden=true\n");
        assert_eq!(autostart_state(Some(&other)), AutostartState::Enabled);
        assert_eq!(
            desktop_exec(&format!("{entry}[Desktop Action x]\nExec=autre\n")),
            Some("\"/opt/Temps de Jeu/temps-de-jeu\" --agent")
        );
        assert_eq!(desktop_exec("[Desktop Entry]\nName=x\n"), None);
    }

    #[test]
    fn menu_entry_names_the_image_and_its_icon() {
        let entry = menu_entry(
            "Temps de Jeu",
            "temps-de-jeu",
            Path::new("/home/a/Mes apps/TempsDeJeu.AppImage"),
        );
        assert!(entry.contains("\nExec=\"/home/a/Mes apps/TempsDeJeu.AppImage\"\n"));
        assert!(entry.contains("\nTryExec=/home/a/Mes apps/TempsDeJeu.AppImage\n"));
        assert!(entry.contains("\nIcon=temps-de-jeu\n"));
    }

    #[test]
    fn exec_arguments() {
        assert_eq!(exec_arg("--agent"), "--agent");
        assert_eq!(exec_arg("/a b/c"), "\"/a b/c\"");
        assert_eq!(exec_arg(r#"/a"b$"#), r#""/a\\"b\\$""#);
        assert_eq!(exec_arg("/100%"), "/100%%");
        assert_eq!(exec_arg(""), "\"\"");
        assert_eq!(exec_arg("a\nb"), "\"a\\nb\"");
        assert_eq!(desktop_file_name("Temps de Jeu"), "temps-de-jeu.desktop");
    }

    #[test]
    fn kde_animation_factor() {
        assert_eq!(
            kde_animations_off(
                "[General]\nAnimationDurationFactor=1\n[KDE]\nAnimationDurationFactor=0\n"
            ),
            Some(true)
        );
        assert_eq!(
            kde_animations_off("[KDE]\nAnimationDurationFactor=0.5\n"),
            Some(false)
        );
        assert_eq!(
            kde_animations_off("[General]\nAnimationDurationFactor=0\n"),
            None
        );
    }

    #[test]
    fn idle_notice() {
        let mut notice = IdleNotice::new(10_000);
        assert_eq!(notice.last_input(Timestamp(50_000)), Timestamp(50_000));
        notice.idled(Timestamp(60_000));
        assert_eq!(notice.last_input(Timestamp(65_000)), Timestamp(50_000));
        // L'annonce ne se répète pas ; une répétition ne la décale pas.
        notice.idled(Timestamp(70_000));
        assert_eq!(notice.last_input(Timestamp(400_000)), Timestamp(50_000));
        notice.resumed();
        assert_eq!(notice.last_input(Timestamp(401_000)), Timestamp(401_000));
    }
}
