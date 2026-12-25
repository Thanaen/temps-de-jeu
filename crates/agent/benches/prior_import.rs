//! Banc de l'import du temps antérieur (docs/perf/import-temps.md) : au
//! premier démarrage de l'agent, la lecture de Steam (jeux installés et
//! `localconfig.vdf`) puis l'écriture du temps de chaque jeu dans la base.
//!
//! `cargo bench -p tdj-agent --bench prior_import -- [exécutions] [applis] [installés] [Kio de bourre]`
//!
//! Le dossier de Steam est fabriqué à chaque lancement : `applis` entrées
//! dans `localconfig.vdf` (900 par défaut), dont `installés` ont un
//! manifeste (300) ; le fichier porte aussi d'autres sections que l'import
//! ne lit pas (amis, discussions), `Kio de bourre` en tout (2 048). Chaque
//! étape est chronométrée seule. Rend la médiane, le minimum et le maximum
//! en millisecondes.

use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use tdj_agent::prior_time_once;
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;
use tdj_launchers::steam::Steam;
use tdj_launchers::{CatalogError, LauncherCatalog};
use tdj_store::Store;

/// Le compte dont `localconfig.vdf` est lu : `76561197960265728 + 42`.
const ACCOUNT: u64 = 42;
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;
/// Premier identifiant d'appli, loin des outils de Steam.
const FIRST_APP: u32 = 2_000_000;

fn main() {
    // `cargo bench` passe `--bench` au programme.
    let mut numbers = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .filter_map(|a| a.parse::<u32>().ok());
    let runs = numbers.next().unwrap_or(9).max(1);
    let apps = numbers.next().unwrap_or(900);
    let installed = numbers.next().unwrap_or(300).min(apps);
    let filler_kib = numbers.next().unwrap_or(2_048);

    let root = tempfile::tempdir().unwrap();
    let config_bytes = steam_root(root.path(), apps, installed, filler_kib);
    let steam = Steam::new(vec![root.path().to_owned()]);
    println!(
        "{apps} applis dont {installed} installées, localconfig.vdf de {} Kio, {runs} exécutions",
        config_bytes / 1024
    );

    let read = Read {
        games: steam.installed_games().unwrap(),
        played: steam.prior_playtime().unwrap(),
    };
    assert_eq!(read.games.len(), installed as usize);
    assert_eq!(read.played.len(), apps as usize);
    let steam: Vec<Box<dyn LauncherCatalog>> = vec![Box::new(steam)];
    let read: Vec<Box<dyn LauncherCatalog>> = vec![Box::new(read)];

    report("jeux installés (manifestes)", runs, || {
        let start = Instant::now();
        std::hint::black_box(steam[0].installed_games().unwrap());
        start.elapsed()
    });
    report("temps de Steam (localconfig.vdf)", runs, || {
        let start = Instant::now();
        std::hint::black_box(steam[0].prior_playtime().unwrap());
        start.elapsed()
    });
    report("écriture dans une base neuve", runs, || {
        import(&read, installed)
    });
    report("import complet", runs, || import(&steam, installed));
}

/// `prior_time_once` sur une base neuve, chronométré sans l'ouverture de
/// la base. Vérifie que chaque jeu installé a reçu son temps.
fn import(catalogs: &[Box<dyn LauncherCatalog>], installed: u32) -> Duration {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join(tdj_store::DATABASE_FILE);
    let mut store = Store::open(&db).unwrap();
    let start = Instant::now();
    prior_time_once(&mut store, catalogs, 1).unwrap();
    let elapsed = start.elapsed();
    assert!(store.prior_time_to_read().unwrap().is_none());
    let rows: u32 = rusqlite::Connection::open(&db)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM prior_time", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, installed);
    elapsed
}

/// Ce que Steam a rendu, lu une fois : l'écriture se mesure seule.
struct Read {
    games: Vec<InstalledGame>,
    played: Vec<PriorPlaytime>,
}

impl LauncherCatalog for Read {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        Ok(self.games.clone())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(self.played.clone())
    }
}

fn report(step: &str, runs: u32, mut once: impl FnMut() -> Duration) {
    let mut times: Vec<f64> = (0..runs).map(|_| once().as_secs_f64() * 1_000.).collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{step} : médiane {:.2} ms (min {:.2}, max {:.2})",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1]
    );
}

/// Un dossier de Steam comme celui d'un compte bien rempli. Rend la taille
/// de `localconfig.vdf` en octets.
fn steam_root(root: &Path, apps: u32, installed: u32, filler_kib: u32) -> usize {
    let config = root.join("config");
    let steamapps = root.join("steamapps");
    let user = root
        .join("userdata")
        .join(ACCOUNT.to_string())
        .join("config");
    for dir in [&config, &steamapps, &user] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(
        config.join("loginusers.vdf"),
        format!(
            "\"users\"\n{{\n\t\"{}\"\n\t{{\n\t\t\"AccountName\"\t\t\"banc\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"1796000000\"\n\t}}\n}}\n",
            STEAM_ID64_BASE + ACCOUNT
        ),
    )
    .unwrap();
    for i in 0..installed {
        let id = FIRST_APP + i;
        std::fs::write(
            steamapps.join(format!("appmanifest_{id}.acf")),
            manifest(id),
        )
        .unwrap();
    }
    let text = localconfig(apps, filler_kib);
    std::fs::write(user.join("localconfig.vdf"), &text).unwrap();
    text.len()
}

fn manifest(id: u32) -> String {
    format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"universe\"\t\t\"1\"\n\t\"name\"\t\t\"Jeu {id}\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"installdir\"\t\t\"Jeu{id}\"\n\t\"LastUpdated\"\t\t\"1796000000\"\n\t\"SizeOnDisk\"\t\t\"12345678901\"\n\t\"buildid\"\t\t\"16000000\"\n\t\"LastOwner\"\t\t\"{}\"\n\t\"AutoUpdateBehavior\"\t\t\"0\"\n\t\"AllowOtherDownloadsWhileRunning\"\t\t\"0\"\n\t\"ScheduledAutoUpdate\"\t\t\"0\"\n\t\"InstalledDepots\"\n\t{{\n\t\t\"{}\"\n\t\t{{\n\t\t\t\"manifest\"\t\t\"1234567890123456789\"\n\t\t\t\"size\"\t\t\"12345678901\"\n\t\t}}\n\t}}\n\t\"UserConfig\"\n\t{{\n\t\t\"language\"\t\t\"french\"\n\t}}\n}}\n",
        STEAM_ID64_BASE + ACCOUNT,
        id + 1
    )
}

/// `localconfig.vdf` : des amis, que l'import ne lit pas, jusqu'à
/// `filler_kib` en tout, puis une entrée par appli sous
/// `Software/Valve/Steam/apps`, avec les clés qu'y écrit Steam. Dans les
/// vrais fichiers aussi, `friends` vient avant `Software`.
fn localconfig(apps: u32, filler_kib: u32) -> String {
    let mut software = String::from(
        "\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n",
    );
    for i in 0..apps {
        let id = FIRST_APP + i;
        let minutes = 30 + (i * 37) % 6_000;
        write!(
            software,
            "\t\t\t\t\t\"{id}\"\n\t\t\t\t\t{{\n\t\t\t\t\t\t\"LastPlayed\"\t\t\"1796000000\"\n\t\t\t\t\t\t\"Playtime2wks\"\t\t\"0\"\n\t\t\t\t\t\t\"Playtime\"\t\t\"{minutes}\"\n\t\t\t\t\t\t\"cloud\"\n\t\t\t\t\t\t{{\n\t\t\t\t\t\t\t\"last_sync_state\"\t\t\"synchronized\"\n\t\t\t\t\t\t}}\n\t\t\t\t\t\t\"autocloud\"\n\t\t\t\t\t\t{{\n\t\t\t\t\t\t\t\"lastlaunch\"\t\t\"1796000000\"\n\t\t\t\t\t\t\t\"lastexit\"\t\t\"1796003600\"\n\t\t\t\t\t\t}}\n\t\t\t\t\t\t\"BadgeData\"\t\t\"\"\n\t\t\t\t\t}}\n"
        )
        .unwrap();
    }
    software.push_str("\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n");

    let mut text = String::from("\"UserLocalConfigStore\"\n{\n\t\"friends\"\n\t{\n");
    let mut friend = 0u64;
    while text.len() + software.len() < filler_kib as usize * 1024 {
        write!(
            text,
            "\t\t\"{}\"\n\t\t{{\n\t\t\t\"name\"\t\t\"Ami {friend}\"\n\t\t\t\"NameHistory\"\n\t\t\t{{\n\t\t\t\t\"0\"\t\t\"Ami {friend}\"\n\t\t\t}}\n\t\t\t\"avatar\"\t\t\"0123456789abcdef0123456789abcdef01234567\"\n\t\t}}\n",
            STEAM_ID64_BASE + 1_000 + friend
        )
        .unwrap();
        friend += 1;
    }
    text.push_str("\t}\n");
    text.push_str(&software);
    text
}
