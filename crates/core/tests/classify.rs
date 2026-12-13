//! Classement des programmes (T020) : chaque règle de research.md R8 dans
//! l'ordre, puis le panel de SC-001 et le corpus de faux positifs de SC-002.

mod support;

use std::path::PathBuf;
use std::time::Duration;

use support::{Game, Os, Source, games, programs};
use tdj_core::classify::{Candidate, Correction, FULLSCREEN_HINT, Hint, Lists, Verdict, classify};
use tdj_core::identity::{Title, normalize_name};
use tdj_core::launcher::InstalledGame;
use tdj_core::model::{Detection, Launcher, ProgramState, SourceKind};
use tdj_core::platform::ProcessInfo;
use tdj_core::testing::process;

struct Case {
    process: ProcessInfo,
    correction: Option<Correction>,
    siblings: Vec<String>,
    fullscreen_for: Duration,
    installed: Vec<InstalledGame>,
}

impl Case {
    fn new(path: &str) -> Case {
        Case {
            process: process(1, path),
            correction: None,
            siblings: Vec::new(),
            fullscreen_for: Duration::ZERO,
            installed: Vec::new(),
        }
    }

    fn correction(mut self, correction: Correction) -> Case {
        self.correction = Some(correction);
        self
    }

    fn sibling(mut self, name: &str) -> Case {
        self.siblings.push(name.to_owned());
        self
    }

    fn fullscreen(mut self, d: Duration) -> Case {
        self.fullscreen_for = d;
        self
    }

    fn steam_app_id(mut self, id: u32) -> Case {
        self.process.steam_app_id = Some(id);
        self
    }

    fn wine(mut self) -> Case {
        self.process.runs_under_wine = true;
        self
    }

    fn installed(mut self, game: InstalledGame) -> Case {
        self.installed.push(game);
        self
    }

    fn verdict(&self) -> Verdict {
        let candidate = Candidate {
            process: &self.process,
            correction: self.correction,
            siblings: &self.siblings,
            fullscreen_for: self.fullscreen_for,
        };
        classify(&candidate, &self.installed, Lists::embedded())
    }
}

fn installed(launcher: Launcher, id: &str, name: &str, dir: &str) -> InstalledGame {
    InstalledGame {
        launcher,
        external_id: id.to_owned(),
        name: name.to_owned(),
        install_dirs: vec![PathBuf::from(dir)],
        executables: Vec::new(),
    }
}

fn game(name: &str, source: SourceKind, id: &str) -> Verdict {
    Verdict::Game(Title {
        name: name.to_owned(),
        source,
        external_id: id.to_owned(),
    })
}

/// Règle de détection d'un verdict « jeu ».
fn detection(verdict: &Verdict) -> Option<Detection> {
    match verdict {
        Verdict::Game(title) => Some(title.detection()),
        _ => None,
    }
}

fn elden_ring_on_steam() -> InstalledGame {
    installed(
        Launcher::Steam,
        "1245620",
        "ELDEN RING",
        "C:/Program Files (x86)/Steam/steamapps/common/ELDEN RING",
    )
}

// ------------------------------------------------------------ Règle 1

#[test]
fn rule_1_user_game_beats_the_exclusion_list() {
    let case = Case::new("C:/Program Files/Google/Chrome/Application/chrome.exe")
        .correction(Correction::Game);
    assert_eq!(case.verdict(), Verdict::UserGame);
}

#[test]
fn rule_1_user_not_game_beats_a_launcher() {
    let case =
        Case::new("C:/Program Files (x86)/Steam/steamapps/common/ELDEN RING/Game/eldenring.exe")
            .installed(elden_ring_on_steam())
            .correction(Correction::NotGame);
    assert_eq!(case.verdict(), Verdict::UserNotGame);
}

// ------------------------------------------------------------ Règle 2

#[test]
fn rule_2_executable_under_a_launcher_install_dir() {
    // Casse différente : les chemins Windows ne la distinguent pas.
    let case = Case::new(
        r"c:\program files (x86)\steam\steamapps\common\elden ring\Game\start_protected_game.exe",
    )
    .installed(elden_ring_on_steam());
    assert_eq!(
        case.verdict(),
        game(
            "ELDEN RING",
            SourceKind::Launcher(Launcher::Steam),
            "1245620"
        )
    );
}

#[test]
fn rule_2_executable_listed_by_the_launcher() {
    let mut epic = installed(Launcher::Epic, "Fortnite", "Fortnite", "D:/Epic/Fortnite");
    epic.executables = vec![PathBuf::from(
        "E:/Elsewhere/FortniteClient-Win64-Shipping.exe",
    )];
    let case = Case::new("E:/Elsewhere/FortniteClient-Win64-Shipping.exe").installed(epic);
    assert_eq!(
        detection(&case.verdict()),
        Some(Detection::Launcher(Launcher::Epic))
    );
}

#[test]
fn rule_2_linux_paths_keep_their_case() {
    let lutris = installed(
        Launcher::Lutris,
        "wow",
        "World of Warcraft",
        "/home/a/Games/wow",
    );
    let case = Case::new("/home/a/Games/WOW/Wow.exe").installed(lutris);
    // Hors du dossier (casse différente sous Linux) : le catalogue le prend.
    assert_eq!(detection(&case.verdict()), Some(Detection::Catalog));
}

#[test]
fn rule_2_steam_app_id_names_a_proton_game() {
    let case = Case::new("/mnt/jeux/elsewhere/eldenring.exe")
        .steam_app_id(1_245_620)
        .wine()
        .installed(elden_ring_on_steam());
    assert_eq!(
        detection(&case.verdict()),
        Some(Detection::Launcher(Launcher::Steam))
    );
}

#[test]
fn rule_2_steam_and_proton_tools_carrying_the_app_id_stay_excluded() {
    for tool in [
        "/home/a/.steam/steam/ubuntu12_32/reaper",
        "/home/a/.steam/steam/steamapps/common/SteamLinuxRuntime_sniper/pressure-vessel/bin/pressure-vessel-wrap",
        "/home/a/.steam/steam/steamapps/compatdata/1245620/pfx/drive_c/windows/system32/steam.exe",
        // Aides de Wine lancées dans le préfixe du jeu (installation d'un
        // redistribuable, configuration).
        "/home/a/.steam/steam/steamapps/compatdata/1245620/pfx/drive_c/windows/system32/msiexec.exe",
        "/home/a/.steam/steam/steamapps/compatdata/1245620/pfx/drive_c/windows/system32/winecfg.exe",
        "/home/a/.steam/steam/steamapps/compatdata/1245620/pfx/drive_c/windows/regedit.exe",
    ] {
        let case = Case::new(tool)
            .steam_app_id(1_245_620)
            .wine()
            .installed(elden_ring_on_steam());
        assert_eq!(case.verdict(), Verdict::Excluded, "{tool}");
    }
}

#[test]
fn rule_5_applies_under_a_launcher_dir_too() {
    // OBS installé par Steam reste un non-jeu (FR-004).
    let obs =
        Case::new("D:/Steam/steamapps/common/OBS Studio/bin/64bit/obs64.exe").installed(installed(
            Launcher::Steam,
            "1905180",
            "OBS Studio",
            "D:/Steam/steamapps/common/OBS Studio",
        ));
    assert_eq!(obs.verdict(), Verdict::Excluded);

    // Lutris installe World of Warcraft avec Battle.net dans le même préfixe.
    let battle_net =
        Case::new("/home/a/Games/wow/drive_c/Program Files (x86)/Battle.net/Battle.net.exe")
            .wine()
            .installed(installed(
                Launcher::Lutris,
                "wow",
                "World of Warcraft",
                "/home/a/Games/wow",
            ));
    assert_eq!(battle_net.verdict(), Verdict::Excluded);

    // Les outils de Proton ne prennent ni le nom du jeu ni celui de Proton.
    let common = "/home/a/.steam/steam/steamapps/common";
    let proton = installed(
        Launcher::Steam,
        "1493710",
        "Proton Experimental",
        &format!("{common}/Proton - Experimental"),
    );
    for tool in ["wineserver", "wine64-preloader", "wine64"] {
        let case = Case::new(&format!("{common}/Proton - Experimental/files/bin/{tool}"))
            .steam_app_id(1_245_620)
            .installed(proton.clone())
            .installed(elden_ring_on_steam());
        assert_eq!(case.verdict(), Verdict::Excluded, "{tool}");
    }
}

#[test]
fn rule_2_claims_a_java_runtime_inside_a_game_only() {
    let common = "/home/a/.steam/steam/steamapps/common";
    let game_java = Case::new(&format!("{common}/SlayTheSpire/jre/bin/java")).installed(installed(
        Launcher::Steam,
        "646570",
        "Slay the Spire",
        &format!("{common}/SlayTheSpire"),
    ));
    assert_eq!(
        game_java.verdict(),
        game(
            "Slay the Spire",
            SourceKind::Launcher(Launcher::Steam),
            "646570"
        )
    );
    // Le même Java ailleurs, même en plein écran : un outil (IntelliJ).
    let tool_java = Case::new("/opt/idea/jbr/bin/java").fullscreen(Duration::from_secs(600));
    assert_eq!(tool_java.verdict(), Verdict::Excluded);
}

#[test]
fn rule_2_the_most_specific_install_dir_wins() {
    let prefix = installed(
        Launcher::Lutris,
        "bnet",
        "Battle.net",
        "/home/a/Games/blizzard",
    );
    let overwatch = installed(
        Launcher::Lutris,
        "ow",
        "Overwatch 2",
        "/home/a/Games/blizzard/drive_c/Program Files (x86)/Overwatch",
    );
    let exe = "/home/a/Games/blizzard/drive_c/Program Files (x86)/Overwatch/_retail_/Overwatch.exe";
    for order in [
        vec![prefix.clone(), overwatch.clone()],
        vec![overwatch.clone(), prefix.clone()],
    ] {
        let mut case = Case::new(exe);
        case.installed = order;
        assert_eq!(
            case.verdict(),
            game("Overwatch 2", SourceKind::Launcher(Launcher::Lutris), "ow")
        );
    }
}

#[test]
fn rule_2_the_first_launcher_keeps_a_shared_install_dir() {
    // Ubisoft Connect inscrit aussi, dans le dossier de Steam, les jeux
    // Ubisoft achetés sur Steam ; Steam vient avant lui.
    let steam = installed(
        Launcher::Steam,
        "812140",
        "Assassin's Creed Odyssey",
        r"C:\Program Files (x86)\Steam\steamapps\common\Assassin's Creed Odyssey",
    );
    let ubisoft = installed(
        Launcher::Ubisoft,
        "5059",
        "Assassin's Creed Odyssey",
        "c:/program files (x86)/steam/steamapps/common/Assassin's Creed Odyssey",
    );
    let mut case = Case::new(
        r"C:\Program Files (x86)\Steam\steamapps\common\Assassin's Creed Odyssey\ACOdyssey.exe",
    );
    case.installed = vec![steam, ubisoft];
    assert_eq!(
        case.verdict(),
        game(
            "Assassin's Creed Odyssey",
            SourceKind::Launcher(Launcher::Steam),
            "812140"
        )
    );
}

#[test]
fn steam_tools_that_run_all_day_are_not_games() {
    for exe in ["wallpaper64.exe", "LosslessScaling.exe", "vrserver.exe"] {
        let case =
            Case::new(&format!("D:/Steam/steamapps/common/Tool/{exe}")).installed(installed(
                Launcher::Steam,
                "1",
                "Tool",
                "D:/Steam/steamapps/common/Tool",
            ));
        assert_eq!(case.verdict(), Verdict::Excluded, "{exe}");
    }
}

#[test]
fn rule_2_a_drive_root_owns_nothing() {
    let case = Case::new("D:/Tools/notes.exe").installed(installed(
        Launcher::Gog,
        "1",
        "Everything",
        "D:/",
    ));
    assert_eq!(case.verdict(), Verdict::Unknown);
}

#[test]
fn rule_2_unknown_steam_app_id_falls_through() {
    let case = Case::new("/opt/tool/tool").steam_app_id(431_960);
    assert_eq!(case.verdict(), Verdict::Unknown);
}

#[test]
fn rule_2_comes_before_the_catalog() {
    let case = Case::new("D:/Steam/steamapps/common/Hades/x64/Hades.exe").installed(installed(
        Launcher::Steam,
        "1145360",
        "Hades",
        "D:/Steam/steamapps/common/Hades",
    ));
    assert_eq!(
        detection(&case.verdict()),
        Some(Detection::Launcher(Launcher::Steam))
    );
}

// ------------------------------------------------------------ Règle 3

#[test]
fn rule_3_embedded_catalog() {
    assert_eq!(
        Case::new("E:/Copies/Hades/Hades.exe").verdict(),
        game("Hades", SourceKind::Catalog, "hades")
    );
    assert_eq!(
        Case::new("/Applications/Hades.app/Contents/MacOS/Hades").verdict(),
        game("Hades", SourceKind::Catalog, "hades")
    );
}

#[test]
fn rule_3_generic_executables_are_not_in_the_catalog() {
    for exe in [
        "javaw.exe",
        "start_protected_game.exe",
        "REDprelauncher.exe",
    ] {
        let verdict = Case::new(&format!("C:/Somewhere/{exe}")).verdict();
        assert!(!matches!(verdict, Verdict::Game(_)), "{exe} : {verdict:?}");
    }
}

// ------------------------------------------------------------ Règle 4

#[test]
fn rule_4_emulator_counts_under_its_own_name() {
    assert_eq!(
        Case::new("/usr/bin/retroarch").verdict(),
        game("RetroArch", SourceKind::Emulator, "retroarch")
    );
    assert_eq!(
        detection(&Case::new("/Applications/OpenEmu.app/Contents/MacOS/OpenEmu").verdict()),
        Some(Detection::Emulator)
    );
}

// ------------------------------------------------------------ Règle 5

#[test]
fn rule_5_excluded_even_fullscreen_and_among_engine_files() {
    let vlc =
        Case::new("C:/Program Files/VideoLAN/VLC/vlc.exe").fullscreen(Duration::from_secs(3600));
    assert_eq!(vlc.verdict(), Verdict::Excluded);

    let editor = Case::new("C:/Program Files/Unity/Hub/Editor/6000.0/Editor/Unity.exe")
        .sibling("UnityPlayer.dll")
        .sibling("Data");
    assert_eq!(editor.verdict(), Verdict::Excluded);

    let unreal = Case::new("C:/Epic/UE_5.4/Engine/Binaries/Win64/UnrealEditor.exe");
    assert_eq!(unreal.verdict(), Verdict::Excluded);

    // Une application macOS d'aide, dans le paquet du navigateur.
    let helper = Case::new(
        "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper (GPU).app/Contents/MacOS/Google Chrome Helper (GPU)",
    )
    .fullscreen(Duration::from_secs(600));
    assert_eq!(helper.verdict(), Verdict::Excluded);
}

#[test]
fn rule_5_screen_locks_and_windows_system_programs_are_never_proposed() {
    for path in [
        // L'écran de verrouillage de Windows, en plein écran à chaque verrou.
        r"C:\Windows\SystemApps\Microsoft.LockApp_cw5n1h2txyewy\LockApp.exe",
        r"\\?\C:\WINDOWS\System32\LogonUI.exe",
        "c:/windows/systemapps/microsoftwindows.client.cbs_cw5n1h2txyewy/textinputhost.exe",
        "/home/a/.wine/drive_c/windows/system32/conhost.exe",
        "/System/Library/CoreServices/ScreenSaverEngine.app/Contents/MacOS/ScreenSaverEngine",
        "/System/Library/CoreServices/loginwindow.app/Contents/MacOS/loginwindow",
        "/usr/bin/swaylock",
        "/usr/libexec/kscreenlocker_greet",
    ] {
        let case = Case::new(path)
            .fullscreen(Duration::from_secs(3600))
            .sibling("UnityPlayer.dll");
        assert_eq!(case.verdict(), Verdict::Excluded, "{path}");
        assert!(Lists::embedded().excludes(path), "{path}");
    }

    // Un dossier qui s'appelle seulement « Windows » ailleurs ne compte pas.
    for path in [
        "D:/Jeux/Windows/Trap/trap.exe",
        "C:/Program Files/WindowsApps/Game/game.exe",
    ] {
        let case = Case::new(path).fullscreen(Duration::from_secs(3600));
        assert!(
            matches!(case.verdict(), Verdict::Unrecognized { .. }),
            "{path}"
        );
        assert!(!Lists::embedded().excludes(path), "{path}");
    }
}

// ------------------------------------------------------------ Règle 6

#[test]
fn rule_6_game_hints_make_a_program_unrecognized() {
    let cases = [
        (
            Case::new("D:/Indie/Lumen/Lumen.exe").sibling("UnityPlayer.dll"),
            Hint::Unity,
        ),
        (
            Case::new("/home/a/Games/lumen/Lumen.x86_64").sibling("Lumen_Data"),
            Hint::Unity,
        ),
        (
            Case::new("D:/Indie/Lumen/Lumen/Binaries/Win64/Lumen.exe"),
            Hint::Unreal,
        ),
        (
            Case::new("D:/Indie/Lumen/Lumen-Win64-Shipping.exe"),
            Hint::Unreal,
        ),
        (
            Case::new("/home/a/Games/lumen/lumen.x86_64").sibling("lumen.pck"),
            Hint::Godot,
        ),
        (
            Case::new("D:/Indie/Lumen/Lumen.exe").sibling("steam_api64.dll"),
            Hint::SteamApi,
        ),
        (
            Case::new("/home/a/.wine/drive_c/Lumen/Lumen.exe").wine(),
            Hint::Wine,
        ),
        (
            Case::new("D:/Indie/Lumen/Lumen.exe").fullscreen(FULLSCREEN_HINT),
            Hint::Fullscreen,
        ),
    ];
    for (case, hint) in cases {
        assert_eq!(
            case.verdict(),
            Verdict::Unrecognized { hint },
            "{:?}",
            case.process.exe_path
        );
    }
}

#[test]
fn rule_6_fullscreen_needs_two_minutes() {
    let case =
        Case::new("D:/Indie/Lumen/Lumen.exe").fullscreen(FULLSCREEN_HINT - Duration::from_secs(1));
    assert_eq!(case.verdict(), Verdict::Unknown);
}

// ------------------------------------------------------------ Règle 7

#[test]
fn rule_7_anything_else_is_ignored() {
    let verdict = Case::new("C:/Tools/notes/notes.exe").verdict();
    assert_eq!(verdict, Verdict::Unknown);
    assert_eq!(Case::new("").verdict(), Verdict::Unknown);
}

#[test]
fn only_games_and_unrecognized_programs_are_tracked_and_stored() {
    let cases = [
        (Verdict::UserGame, Some(ProgramState::Game), true),
        (
            game("Hades", SourceKind::Catalog, "hades"),
            Some(ProgramState::Game),
            true,
        ),
        (
            Verdict::Unrecognized { hint: Hint::Wine },
            Some(ProgramState::Unrecognized),
            true,
        ),
        // FR-042 : d'un programme écarté par l'utilisateur, on garde le nom.
        (Verdict::UserNotGame, Some(ProgramState::Dismissed), false),
        (Verdict::Excluded, None, false),
        (Verdict::Unknown, None, false),
    ];
    for (verdict, state, tracked) in cases {
        assert_eq!(verdict.program_state(), state, "{verdict:?}");
        assert_eq!(verdict.is_tracked(), tracked, "{verdict:?}");
    }
}

// ------------------------------------------------------------ Listes

#[test]
fn whole_non_game_corpus_is_excluded() {
    let lists = Lists::embedded();
    for program in programs() {
        for exe in &program.executables {
            assert!(
                lists.is_excluded(exe) || lists.is_runtime(exe),
                "{} : {exe}",
                program.name
            );
        }
    }
}

// ------------------------------------------------------------ SC-001, SC-002

/// Ce que l'agent verrait pour un jeu du panel, installé normalement.
fn panel_case(game: &Game, exe: &str) -> Case {
    let dir = match game.os {
        Os::Windows => format!("C:/Games/{}", game.name),
        Os::Linux => format!("/home/a/Games/{}", game.name),
        Os::Macos => "/Applications".to_owned(),
    };
    let path = match game.os {
        Os::Macos => {
            let stem = exe.trim_end_matches(".app");
            format!("{dir}/{exe}/Contents/MacOS/{stem}")
        }
        _ => format!("{dir}/bin/{exe}"),
    };
    let mut case = Case::new(&path);
    let launcher = game.source.launcher();
    if let Some(launcher) = launcher {
        let install = match game.os {
            Os::Macos => format!("{dir}/{exe}"),
            _ => dir.clone(),
        };
        let id = game
            .steam_app_id
            .map_or_else(|| game.id.clone(), |id| id.to_string());
        case = case.installed(installed(launcher, &id, &game.name, &install));
    }
    if let Some(id) = game.steam_app_id {
        case = case.steam_app_id(id);
    }
    if matches!(game.source, Source::Proton | Source::Wine) {
        case = case.wine();
    }
    case
}

#[test]
fn panel_games_are_detected_and_named() {
    let mut failures = Vec::new();
    let games = games();
    for game in &games {
        let ok = game
            .executables
            .iter()
            .all(|exe| match panel_case(game, exe).verdict() {
                Verdict::Game(title) => normalize_name(&title.name) == normalize_name(&game.name),
                _ => false,
            });
        if !ok {
            failures.push(game.id.as_str());
        }
    }
    // SC-001 tolère 2 échecs sur 50. Minecraft (javaw.exe) est l'échec
    // assumé (tests/panel/README.md) ; tout autre échec est une régression.
    assert_eq!(failures, ["windows-direct-minecraft"]);
}

#[test]
fn no_non_game_is_ever_classified_as_a_game() {
    // Le pire cas : plein écran pendant une heure, fichiers d'un moteur à
    // côté, Wine, l'identifiant Steam d'un jeu installé, et un launcher qui
    // déclare un jeu dans le dossier même du programme (sauf pour Java, qui
    // n'est un non-jeu que hors du dossier d'un jeu).
    for program in programs() {
        for exe in &program.executables {
            let path = match program.os {
                Os::Windows => format!("C:/Program Files/{}/{exe}", program.name),
                Os::Linux if exe.ends_with(".exe") => {
                    format!("/home/a/.wine/drive_c/windows/system32/{exe}")
                }
                Os::Linux => format!("/usr/bin/{exe}"),
                Os::Macos if exe.ends_with(".app") => {
                    format!("/Applications/{exe}/Contents/MacOS/main")
                }
                Os::Macos => format!("/Applications/Steam.app/Contents/MacOS/{exe}"),
            };
            let mut case = Case::new(&path)
                .fullscreen(Duration::from_secs(3600))
                .sibling("UnityPlayer.dll")
                .sibling("steam_api64.dll")
                .wine()
                .installed(elden_ring_on_steam());
            if Lists::embedded().is_runtime(exe) {
                // Sans identifiant Steam non plus : Java le prendrait pour le jeu.
            } else {
                let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
                case = case.steam_app_id(1_245_620).installed(installed(
                    Launcher::Lutris,
                    "trap",
                    "Trap",
                    dir,
                ));
            }
            assert_eq!(
                case.verdict(),
                Verdict::Excluded,
                "{} : {exe}",
                program.name
            );
        }
    }
}
