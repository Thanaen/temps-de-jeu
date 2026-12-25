//! Import du temps antérieur (T069, FR-032) : au premier lancement, le temps
//! que les launchers connaissent devient le temps « avant Temps de Jeu » de
//! chaque jeu, une seule fois, même après « Tout effacer ».

use std::collections::HashMap;

use tdj_core::launcher::PriorPlaytime;
use tdj_core::model::Launcher;
use tdj_launchers::{CatalogError, LauncherCatalog};
use tdj_store::Store;

/// Importe le temps des launchers si ce n'est pas déjà fait. Un launcher
/// absent est ignoré sans message (US 6, scénario 3). Un launcher installé
/// mais illisible (sa base verrouillée pendant qu'il tourne, par exemple)
/// est relu aux démarrages suivants, seul, jusqu'à ce qu'il soit lu ; un
/// fichier abîmé pour de bon l'est donc à chaque démarrage, ce qui coûte
/// peu. Seuls les jeux installés sont repris : leur nom vient du catalogue,
/// et le temps d'une appli qui n'est pas un jeu (Wallpaper Engine chez
/// Steam) reste dehors.
pub fn prior_time_once(
    store: &mut Store,
    catalogs: &[Box<dyn LauncherCatalog>],
    now_ms: i64,
) -> tdj_store::Result<()> {
    let Some(to_read) = store.prior_time_to_read()? else {
        return Ok(());
    };
    let mut times: Vec<(String, PriorPlaytime)> = Vec::new();
    let mut pending = Vec::new();
    for catalog in catalogs {
        let launcher = catalog.launcher();
        if !to_read.contains(&launcher) {
            continue;
        }
        // Le temps d'abord : c'est lui qui signale une installation de Lutris
        // illisible à côté d'une autre. Lu après les jeux, il manquerait celle
        // qui se libère entre les deux, et le temps de ses jeux sans nom.
        let (played, installed) = match (catalog.prior_playtime(), catalog.installed_games()) {
            (Ok(played), Ok(installed)) => (played, installed),
            (Err(CatalogError::NotInstalled), _) | (_, Err(CatalogError::NotInstalled)) => {
                continue;
            }
            _ => {
                pending.push(launcher);
                continue;
            }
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
    store.import_prior_time(&times, &pending, now_ms)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tdj_core::launcher::InstalledGame;

    use super::*;

    /// Un launcher et ce qu'il dit, ou `None` s'il est absent.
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

    /// Un launcher installé dont la base est verrouillée pendant qu'il
    /// tourne.
    struct Locked(Launcher);

    impl LauncherCatalog for Locked {
        fn launcher(&self) -> Launcher {
            self.0
        }

        fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
            Err(locked())
        }

        fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
            Err(locked())
        }
    }

    fn locked() -> CatalogError {
        CatalogError::Format {
            path: "launcher.db".into(),
            message: "database is locked".into(),
        }
    }

    /// Un launcher aux deux installations, dont une seule se lit : ses jeux,
    /// mais pas tout son temps.
    struct HalfRead(Fake);

    impl LauncherCatalog for HalfRead {
        fn launcher(&self) -> Launcher {
            self.0.launcher
        }

        fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
            self.0.installed_games()
        }

        fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
            Err(locked())
        }
    }

    /// Les catalogues de [`catalogs`], Steam verrouillé.
    fn steam_locked() -> Vec<Box<dyn LauncherCatalog>> {
        let mut catalogs = catalogs(120);
        catalogs[0] = Box::new(Locked(Launcher::Steam));
        catalogs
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
            // Pas de temps connu : ignoré sans erreur.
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

    #[test]
    fn a_locked_launcher_is_read_again_at_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("t.db")).unwrap();
        prior_time_once(&mut store, &steam_locked(), 1).unwrap();
        let gog = ("Celeste".to_owned(), "gog".to_owned(), 1_800_000);
        assert_eq!(imported(&store), vec![gog.clone()]);
        assert!(!store.prior_time_imported().unwrap());

        // Steam est lisible au démarrage suivant : son temps arrive, celui
        // de GOG n'est pas compté deux fois.
        prior_time_once(&mut store, &catalogs(120), 2).unwrap();
        let hades = ("Hades".to_owned(), "steam".to_owned(), 7_200_000);
        assert_eq!(imported(&store), vec![gog.clone(), hades.clone()]);
        assert!(store.prior_time_imported().unwrap());

        prior_time_once(&mut store, &catalogs(500), 3).unwrap();
        assert_eq!(imported(&store), vec![gog, hades]);
    }

    #[test]
    fn a_launcher_read_in_part_is_imported_once_whole() {
        let lutris = || Fake {
            launcher: Launcher::Lutris,
            games: Some(vec![("hades", "Hades"), ("celeste", "Celeste")]),
            played: Some(vec![("hades", 60), ("celeste", 30)]),
        };
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("t.db")).unwrap();
        prior_time_once(&mut store, &[Box::new(HalfRead(lutris()))], 1).unwrap();
        assert_eq!(imported(&store), Vec::new());
        assert!(!store.prior_time_imported().unwrap());

        for start in 2..4 {
            prior_time_once(&mut store, &[Box::new(lutris())], start).unwrap();
            assert_eq!(
                imported(&store),
                [
                    ("Celeste".to_owned(), "lutris".to_owned(), 1_800_000),
                    ("Hades".to_owned(), "lutris".to_owned(), 3_600_000),
                ]
            );
        }
    }

    #[test]
    fn a_launcher_still_locked_is_not_read_after_erasing_everything() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("t.db")).unwrap();
        prior_time_once(&mut store, &steam_locked(), 1).unwrap();
        store.wipe_all().unwrap();

        prior_time_once(&mut store, &catalogs(120), 2).unwrap();
        assert_eq!(imported(&store), Vec::new());
        assert!(store.prior_time_imported().unwrap());
    }
}
