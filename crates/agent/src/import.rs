//! Import du temps antérieur (T069, FR-032) : au premier lancement, le temps
//! que les launchers connaissent devient le temps « avant Temps de Jeu » de
//! chaque jeu, une seule fois, même après « Tout effacer ».

use std::collections::HashMap;

use tdj_core::launcher::PriorPlaytime;
use tdj_core::model::Launcher;
use tdj_launchers::LauncherCatalog;
use tdj_store::Store;

/// Importe le temps des launchers si ce n'est pas déjà fait. Un launcher
/// absent ou illisible est ignoré sans message (US 6, scénario 3). Seuls les
/// jeux installés sont repris : leur nom vient du catalogue, et le temps
/// d'une appli qui n'est pas un jeu (Wallpaper Engine chez Steam) reste
/// dehors.
pub fn prior_time_once(
    store: &mut Store,
    catalogs: &[Box<dyn LauncherCatalog>],
    now_ms: i64,
) -> tdj_store::Result<()> {
    if store.prior_time_imported()? {
        return Ok(());
    }
    let mut times: Vec<(String, PriorPlaytime)> = Vec::new();
    for catalog in catalogs {
        let (Ok(installed), Ok(played)) = (catalog.installed_games(), catalog.prior_playtime())
        else {
            continue;
        };
        let names: HashMap<(Launcher, &str), &str> = installed
            .iter()
            .map(|game| {
                (
                    (game.launcher, game.external_id.as_str()),
                    game.name.as_str(),
                )
            })
            .collect();
        times.extend(played.into_iter().filter_map(|time| {
            let name = names.get(&(time.launcher, time.external_id.as_str()))?;
            Some(((*name).to_owned(), time))
        }));
    }
    store.import_prior_time(&times, now_ms)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tdj_core::launcher::InstalledGame;
    use tdj_launchers::CatalogError;

    use super::*;

    /// Un launcher et ce qu'il dit, ou `None` s'il est illisible.
    struct Fake {
        launcher: Launcher,
        games: Option<Vec<(&'static str, &'static str)>>,
        played: Option<Vec<(&'static str, u64)>>,
    }

    impl LauncherCatalog for Fake {
        fn launcher(&self) -> Launcher {
            self.launcher
        }

        fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
            let games = self.games.as_ref().ok_or(CatalogError::NotInstalled)?;
            Ok(games
                .iter()
                .map(|(id, name)| InstalledGame {
                    launcher: self.launcher,
                    external_id: (*id).into(),
                    name: (*name).into(),
                    install_dirs: Vec::new(),
                    executables: Vec::new(),
                })
                .collect())
        }

        fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
            let played = self.played.as_ref().ok_or(CatalogError::NotInstalled)?;
            Ok(played
                .iter()
                .map(|(id, minutes)| PriorPlaytime {
                    launcher: self.launcher,
                    external_id: (*id).into(),
                    total: Duration::from_secs(minutes * 60),
                })
                .collect())
        }
    }

    fn imported(store: &Store) -> Vec<(String, String, i64)> {
        store
            .connection()
            .prepare(
                "SELECT g.detected_name, p.launcher, p.total_ms FROM prior_time p
                 JOIN game g ON g.id = p.game_id ORDER BY 1, 2",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn catalogs(hades_minutes: u64) -> Vec<Box<dyn LauncherCatalog>> {
        vec![
            Box::new(Fake {
                launcher: Launcher::Steam,
                games: Some(vec![("1145360", "Hades"), ("504230", "Celeste")]),
                // Wallpaper Engine n'est pas installé comme jeu : il reste
                // dehors.
                played: Some(vec![("1145360", hades_minutes), ("431960", 900)]),
            }),
            // Temps illisible : ignoré sans erreur.
            Box::new(Fake {
                launcher: Launcher::Lutris,
                games: Some(vec![("celeste", "Celeste")]),
                played: None,
            }),
            // Launcher absent.
            Box::new(Fake {
                launcher: Launcher::Heroic,
                games: None,
                played: Some(vec![("Fortnite", 60)]),
            }),
            Box::new(Fake {
                launcher: Launcher::Gog,
                games: Some(vec![("1207664663", "Celeste")]),
                played: Some(vec![("1207664663", 30)]),
            }),
        ]
    }

    #[test]
    fn launcher_time_is_imported_once_for_installed_games() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("t.db")).unwrap();
        prior_time_once(&mut store, &catalogs(120), 1).unwrap();
        let expected = vec![
            ("Celeste".to_owned(), "gog".to_owned(), 1_800_000),
            ("Hades".to_owned(), "steam".to_owned(), 7_200_000),
        ];
        assert_eq!(imported(&store), expected);

        // Steam a compté des heures depuis : rien n'est réimporté (FR-032).
        prior_time_once(&mut store, &catalogs(500), 2).unwrap();
        assert_eq!(imported(&store), expected);
    }
}
