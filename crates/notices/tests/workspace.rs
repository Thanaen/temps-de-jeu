//! Le générateur lancé sur cet espace de travail, comme par
//! `scripts/release.sh`, pour chaque cible publiée : une dépendance dont la
//! licence n'est pas admise échoue ici, avant la publication.

use std::path::Path;
use std::process::Command;

fn notices(target: &str) -> String {
    let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("notices-{target}.txt"));
    let run = Command::new(env!("CARGO_BIN_EXE_tdj-notices"))
        .arg(&output)
        .arg(target)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    std::fs::read_to_string(&output).unwrap()
}

#[test]
fn every_published_target_has_its_notices() {
    for target in [
        "x86_64-pc-windows-msvc",
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
    ] {
        let notices = notices(target);
        let listed = |name: &str| {
            notices
                .lines()
                .any(|line| line.starts_with(&format!("{name} ")) && line.contains(" — "))
        };
        assert!(listed("velopack"), "{target}");
        assert!(listed("libsqlite3-sys"), "{target}");
        assert!(
            !listed("serde_derive"),
            "{target} : une macro n'est pas dans l'app"
        );
        assert!(!listed("tdj-core"), "{target} : pas les crates du projet");
    }
}
