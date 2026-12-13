//! Identité des programmes et des titres (T023, FR-003).
//!
//! Un même titre peut arriver par plusieurs sources : Steam et le catalogue
//! embarqué, GOG et Heroic, deux exécutables du même jeu. Il est regroupé
//! sous un seul jeu par l'identifiant de la source quand il est connu
//! (`game_source`), sinon par son nom normalisé.

use crate::model::{Detection, GameId, SourceKind};
use crate::path::ExePath;
use crate::platform::ProcessInfo;

/// Le titre auquel rattacher un jeu reconnu, et la source qui l'a reconnu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    pub name: String,
    pub source: SourceKind,
    /// Identifiant chez la source (`game_source.external_id`).
    pub external_id: String,
}

impl Title {
    /// Règle de détection qui correspond à la source (`session.detection`).
    pub fn detection(&self) -> Detection {
        match self.source {
            SourceKind::Launcher(launcher) => Detection::Launcher(launcher),
            SourceKind::Catalog => Detection::Catalog,
            SourceKind::Emulator => Detection::Emulator,
            SourceKind::Manual => Detection::User,
        }
    }
}

/// Nom réduit pour comparer deux titres : minuscules, sans ™ ® © ni
/// apostrophes, la ponctuation remplacée par des espaces, les espaces
/// resserrés. « ELDEN RING™ » et « Elden Ring » donnent tous deux
/// `elden ring`.
pub fn normalize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut pending_space = false;
    for c in name.chars() {
        if matches!(c, '™' | '®' | '©' | '\'' | '’') {
            continue;
        }
        if c.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.extend(c.to_lowercase());
        } else {
            pending_space = true;
        }
    }
    out
}

/// Clé de reconnaissance d'un programme (`program.identity`).
///
/// `steam:<appid>` quand Steam le donne : tous les processus d'un jeu Steam
/// (Proton compris) sont alors un seul programme. Les outils de Steam et de
/// Wine qui portent le même identifiant (`excluded`, la règle 5 appliquée au
/// chemin) gardent leur chemin, pour ne jamais hériter de l'état du jeu. Sinon, le
/// chemin de l'exécutable (le paquet `.app` sous macOS), séparateurs en `/`,
/// en minuscules quand le système ignore la casse.
pub fn program_identity(process: &ProcessInfo, excluded: impl Fn(&str) -> bool) -> String {
    let path = process.exe_path.to_string_lossy();
    let exe = ExePath::parse(&path);
    match process.steam_app_id {
        Some(app_id) if !excluded(&path) => format!("steam:{app_id}"),
        _ => exe.identity(),
    }
}

/// Un jeu déjà en base, avec ses sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownGame {
    pub id: GameId,
    pub name: String,
    pub sources: Vec<(SourceKind, String)>,
}

/// Le jeu existant auquel rattacher `title`, s'il y en a un : même source et
/// même identifiant d'abord, sinon même nom normalisé. Le nom ne réunit pas
/// deux titres qu'une même source distingue (Prey de 2006 et de 2017 sur
/// Steam), ni un nom vide une fois normalisé.
pub fn find_game(title: &Title, known: &[KnownGame]) -> Option<GameId> {
    if let Some(game) = known.iter().find(|game| {
        game.sources
            .iter()
            .any(|(source, id)| *source == title.source && *id == title.external_id)
    }) {
        return Some(game.id);
    }
    let name = normalize_name(&title.name);
    if name.is_empty() {
        return None;
    }
    known
        .iter()
        .filter(|game| {
            !game
                .sources
                .iter()
                .any(|(source, _)| *source == title.source)
        })
        .find(|game| normalize_name(&game.name) == name)
        .map(|game| game.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Launcher;
    use crate::testing::process;

    #[test]
    fn names_compare_without_case_marks_or_punctuation() {
        assert_eq!(normalize_name("ELDEN RING™"), "elden ring");
        assert_eq!(normalize_name("Elden Ring"), "elden ring");
        assert_eq!(
            normalize_name("The Witcher® 3: Wild Hunt"),
            "the witcher 3 wild hunt"
        );
        assert_eq!(normalize_name("Baldur's Gate 3"), "baldurs gate 3");
        assert_eq!(normalize_name("  osu!  "), "osu");
        assert_eq!(normalize_name("Pokémon"), "pokémon");
        assert_eq!(normalize_name("™ !!!"), "");
    }

    #[test]
    fn identity_prefers_the_steam_id_except_for_excluded_tools() {
        let excluded = |path: &str| path.ends_with("/reaper");
        let mut game = process(1, "/home/a/.steam/steamapps/common/Hades/Hades.exe");
        game.steam_app_id = Some(1145360);
        assert_eq!(program_identity(&game, excluded), "steam:1145360");

        let mut reaper = process(2, "/home/a/.steam/steam/ubuntu12_32/reaper");
        reaper.steam_app_id = Some(1145360);
        assert_eq!(
            program_identity(&reaper, excluded),
            "/home/a/.steam/steam/ubuntu12_32/reaper"
        );
    }

    #[test]
    fn identity_normalizes_paths_per_os() {
        let none = |_: &str| false;
        assert_eq!(
            program_identity(&process(1, r"C:\Games\Hades\Hades.exe"), none),
            "c:/games/hades/hades.exe"
        );
        assert_eq!(
            program_identity(
                &process(1, "/Applications/Hades.app/Contents/MacOS/Hades"),
                none
            ),
            "/applications/hades.app"
        );
        assert_eq!(
            program_identity(&process(1, "/home/a/Games/Factorio/bin/x64/factorio"), none),
            "/home/a/Games/Factorio/bin/x64/factorio"
        );
    }

    fn title(name: &str, source: SourceKind, id: &str) -> Title {
        Title {
            name: name.into(),
            source,
            external_id: id.into(),
        }
    }

    #[test]
    fn same_title_by_source_id_then_by_name() {
        let steam = SourceKind::Launcher(Launcher::Steam);
        let known = vec![
            KnownGame {
                id: GameId(1),
                name: "ELDEN RING".into(),
                sources: vec![(steam, "1245620".into())],
            },
            KnownGame {
                id: GameId(2),
                name: "Hades".into(),
                sources: vec![(SourceKind::Catalog, "hades".into())],
            },
        ];
        let renamed = title("Elden Ring (renamed)", steam, "1245620");
        assert_eq!(find_game(&renamed, &known), Some(GameId(1)));

        let catalog = title("Elden Ring", SourceKind::Catalog, "elden-ring");
        assert_eq!(find_game(&catalog, &known), Some(GameId(1)));

        let epic = title("Hades", SourceKind::Launcher(Launcher::Epic), "Min");
        assert_eq!(find_game(&epic, &known), Some(GameId(2)));

        let sequel = title("Hades II", steam, "1145350");
        assert_eq!(find_game(&sequel, &known), None);
    }

    #[test]
    fn a_source_keeps_its_homonyms_apart() {
        let steam = SourceKind::Launcher(Launcher::Steam);
        let known = vec![KnownGame {
            id: GameId(1),
            name: "Prey".into(),
            sources: vec![(steam, "480490".into())],
        }];
        assert_eq!(find_game(&title("Prey", steam, "3970"), &known), None);
        assert_eq!(
            find_game(&title("™", SourceKind::Catalog, "x"), &known),
            None
        );
    }

    #[test]
    fn detection_follows_the_source() {
        let t = title("Hades", SourceKind::Launcher(Launcher::Epic), "Min");
        assert_eq!(t.detection(), Detection::Launcher(Launcher::Epic));
        assert_eq!(
            title("RetroArch", SourceKind::Emulator, "retroarch").detection(),
            Detection::Emulator
        );
    }
}
