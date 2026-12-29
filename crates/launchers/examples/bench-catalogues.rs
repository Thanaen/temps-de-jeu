//! Banc de la relecture des catalogues Heroic et Lutris
//! (docs/perf/catalogues.md) : ce que coûtent `installed_games` et la
//! recherche d'une jaquette locale, que l'agent appelle toutes les
//! 15 minutes, et chaque minute après l'arrivée d'un programme inconnu.
//!
//! `cargo run --release -p tdj-launchers --example bench-catalogues -- [exécutions] [jeux en bibliothèque] [installés] [Kio par jeu]`
//!
//! Le dossier de Heroic est fabriqué à chaque lancement : des bibliothèques
//! Epic et GOG de `jeux en bibliothèque` jeux chacune (400 par défaut),
//! dont `installés` sont installés (20), chaque jeu de bibliothèque portant
//! une description d'environ `Kio par jeu` (2), comme la page de boutique
//! que Heroic garde en cache. Le dossier de Lutris a `installés` jeux, avec
//! leur fichier de configuration. Rend la médiane, le minimum et le maximum
//! en millisecondes, et le pic de mémoire allouée pendant un appel.

use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use tdj_launchers::LauncherCatalog;
use tdj_launchers::heroic::Heroic;
use tdj_launchers::lutris::{Install, Lutris};
use tdj_launchers::testing::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn main() {
    // `cargo run` peut passer d'autres options au programme.
    let mut numbers = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .filter_map(|a| a.parse::<usize>().ok());
    let runs = numbers.next().unwrap_or(11).max(1);
    let library = numbers.next().unwrap_or(400);
    let installed = numbers.next().unwrap_or(20).min(library);
    let kib = numbers.next().unwrap_or(2);

    let root = tempfile::tempdir().unwrap();
    let heroic_dir = root.path().join("heroic");
    let bytes = heroic(&heroic_dir, library, installed, kib);
    let heroic = Heroic::new(vec![heroic_dir]);
    let lutris_dir = root.path().join("lutris");
    lutris_root(&lutris_dir, installed);
    let lutris = Lutris::new(vec![Install {
        database: lutris_dir.join("pga.db"),
        game_configs: vec![lutris_dir.join("games")],
    }]);
    println!(
        "Heroic : {library} jeux Epic et {library} GOG en bibliothèque ({} Kio), {installed} installés de chaque ; Lutris : {installed} installés ; {runs} exécutions",
        bytes / 1024
    );

    assert_eq!(heroic.installed_games().unwrap().len(), 2 * installed);
    assert_eq!(lutris.installed_games().unwrap().len(), installed);
    report("Heroic : jeux installés", runs, || {
        let start = Instant::now();
        std::hint::black_box(heroic.installed_games().unwrap());
        start.elapsed()
    });
    // Le dernier jeu GOG : sa jaquette se cherche dans les deux
    // bibliothèques, comme pour la plupart des jeux GOG.
    let last_gog = format!("{}", GOG_BASE + library - 1);
    assert!(heroic.cover(&last_gog).is_some());
    report("Heroic : une jaquette", runs, || {
        let start = Instant::now();
        std::hint::black_box(heroic.cover(&last_gog).unwrap());
        start.elapsed()
    });
    report("Lutris : jeux installés", runs, || {
        let start = Instant::now();
        std::hint::black_box(lutris.installed_games().unwrap());
        start.elapsed()
    });
}

/// Premier identifiant GOG (ceux d'Epic sont des noms).
const GOG_BASE: usize = 1_000_000_000;

/// Fabrique le dossier de Heroic et rend la taille des deux bibliothèques.
fn heroic(dir: &Path, library: usize, installed: usize, kib: usize) -> usize {
    for sub in [
        "store_cache",
        "legendaryConfig/legendary",
        "gog_store",
        "images-cache",
    ] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let epic_ids: Vec<String> = (0..library).map(|n| format!("epic{n:05}")).collect();
    let gog_ids: Vec<String> = (0..library).map(|n| (GOG_BASE + n).to_string()).collect();
    let description = filler(kib * 1024);

    let entries = |ids: &[String], runner: &str| -> String {
        let entries: Vec<String> = ids
            .iter()
            .enumerate()
            .map(|(n, id)| entry(id, runner, n < installed, &description))
            .collect();
        entries.join(",")
    };
    let epic = format!("{{\"library\":[{}]}}", entries(&epic_ids, "legendary"));
    let gog = format!("{{\"games\":[{}]}}", entries(&gog_ids, "gog"));
    std::fs::write(dir.join("store_cache/legendary_library.json"), &epic).unwrap();
    std::fs::write(dir.join("store_cache/gog_library.json"), &gog).unwrap();

    // Epic : un objet par jeu installé, sans le nom de boutique.
    let mut epic_installed = String::from("{");
    for (n, id) in epic_ids.iter().take(installed).enumerate() {
        if n > 0 {
            epic_installed.push(',');
        }
        write!(
            epic_installed,
            "\"{id}\":{{\"app_name\":\"{id}\",\"title\":\"Jeu Epic {n}\",\"install_path\":\"/jeux/epic/{id}\",\"executable\":\"Binaries/{id}.exe\",\"is_dlc\":false,\"version\":\"1.0.{n}\",\"platform\":\"Windows\",\"install_size\":{size},\"can_run_offline\":true}}",
            size = 1_000_000 * (n + 1)
        )
        .unwrap();
    }
    epic_installed.push('}');
    std::fs::write(
        dir.join("legendaryConfig/legendary/installed.json"),
        epic_installed,
    )
    .unwrap();
    // GOG : une liste, le nom vient de la bibliothèque.
    let gog_installed: Vec<String> = gog_ids
        .iter()
        .take(installed)
        .map(|id| {
            format!(
                "{{\"appName\":\"{id}\",\"install_path\":\"/jeux/gog/{id}\",\"executable\":\"\",\"is_dlc\":false,\"platform\":\"windows\",\"version\":\"1.0\",\"install_size\":\"1.2 GiB\",\"language\":\"fr-FR\"}}"
            )
        })
        .collect();
    std::fs::write(
        dir.join("gog_store/installed.json"),
        format!("{{\"installed\":[{}]}}", gog_installed.join(",")),
    )
    .unwrap();
    // La jaquette du dernier jeu GOG, déjà dans le cache de Heroic.
    let art = format!("https://images.gog.com/{}.jpg", gog_ids[library - 1]);
    let name: String = {
        use sha2::Digest as _;
        sha2::Sha256::digest(&art)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    };
    std::fs::write(dir.join("images-cache").join(name), b"jpeg").unwrap();
    epic.len() + gog.len()
}

/// Un jeu de bibliothèque, avec les champs qu'y écrit Heroic.
fn entry(id: &str, runner: &str, installed: bool, description: &str) -> String {
    let art = if runner == "gog" {
        format!("https://images.gog.com/{id}.jpg")
    } else {
        format!("https://cdn1.epicgames.com/{id}/square.jpg")
    };
    format!(
        "{{\"app_name\":\"{id}\",\"title\":\"Jeu {id}\",\"runner\":\"{runner}\",\
         \"art_cover\":\"https://cdn.example/{id}/cover.jpg\",\
         \"art_background\":\"https://cdn.example/{id}/background.jpg\",\
         \"art_square\":\"{art}\",\"art_logo\":\"https://cdn.example/{id}/logo.png\",\
         \"cloud_save_enabled\":true,\"developer\":\"Studio {id}\",\
         \"extra\":{{\"about\":{{\"description\":\"{description}\",\"shortDescription\":\"Un jeu.\"}},\
         \"reqs\":[{{\"title\":\"Système\",\"minimum\":\"Windows 10\",\"recommended\":\"Windows 11\"}},\
         {{\"title\":\"Mémoire\",\"minimum\":\"8 Go\",\"recommended\":\"16 Go\"}}],\
         \"genres\":[\"Aventure\",\"Action\"],\"releaseDate\":\"2020-01-01\",\
         \"storeUrl\":\"https://store.example/{id}\"}},\
         \"folder_name\":\"{id}\",\"install\":{{\"is_dlc\":false}},\
         \"is_installed\":{installed},\"is_mac_native\":false,\"is_linux_native\":false,\
         \"canRunOffline\":true,\"namespace\":\"{id}\",\"store_url\":\"https://store.example/{id}\"}}"
    )
}

/// Du texte HTML d'environ `bytes` octets, comme une page de boutique.
fn filler(bytes: usize) -> String {
    const SENTENCE: &str = "<p>Explorez un monde ouvert, rencontrez ses habitants et percez ses secrets, seul ou entre amis.</p>";
    SENTENCE.repeat(bytes / SENTENCE.len() + 1)[..bytes].to_owned()
}

/// Fabrique le dossier de Lutris : la base et une configuration par jeu.
fn lutris_root(dir: &Path, installed: usize) {
    std::fs::create_dir_all(dir.join("games")).unwrap();
    let db = rusqlite::Connection::open(dir.join("pga.db")).unwrap();
    db.execute_batch(
        "CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, slug TEXT, installer_slug TEXT, \
         parent_slug TEXT, platform TEXT, runner TEXT, executable TEXT, directory TEXT, \
         updated DATETIME, lastplayed INTEGER, installed INTEGER, installed_at INTEGER, \
         year INTEGER, configpath TEXT, has_custom_banner INTEGER, has_custom_icon INTEGER, \
         has_custom_coverart_big INTEGER, playtime REAL, service TEXT, service_id TEXT, \
         discord_id TEXT)",
    )
    .unwrap();
    for n in 0..installed {
        let slug = format!("jeu-{n}");
        let config = format!("{slug}-{}", 1_700_000_000 + n);
        db.execute(
            "INSERT INTO games (name, slug, runner, directory, installed, configpath, playtime) \
             VALUES (?1, ?2, 'linux', ?3, 1, ?4, 1.5)",
            rusqlite::params![
                format!("Jeu {n}"),
                slug,
                format!("/jeux/lutris/{slug}"),
                config
            ],
        )
        .unwrap();
        std::fs::write(
            dir.join("games").join(format!("{config}.yml")),
            format!(
                "game:\n  exe: /jeux/lutris/{slug}/start.sh\n  prefix: /jeux/lutris/{slug}\nsystem:\n  env:\n    DXVK_HUD: '0'\nlinux: {{}}\n"
            ),
        )
        .unwrap();
    }
}

fn report(what: &str, runs: usize, mut once: impl FnMut() -> Duration) {
    let ((), peak) = CountingAllocator::peak_during(|| {
        once();
    });
    let mut times: Vec<Duration> = (0..runs).map(|_| once()).collect();
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1_000.0;
    println!(
        "{what} : médiane {:.2} ms (min {:.2}, max {:.2}), pic alloué {:.1} Mio",
        ms(times[runs / 2]),
        ms(times[0]),
        ms(times[runs - 1]),
        peak as f64 / (1024.0 * 1024.0)
    );
}
