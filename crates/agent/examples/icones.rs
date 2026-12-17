//! Écrit les fichiers d'icône de `assets/icons` à partir du logo
//! (`tdj_core::logo`) : `cargo run -p tdj-agent --example icones`. Le test
//! `icones` vérifie qu'ils sont à jour.

// La relecture des fichiers ne sert qu'au test.
#[allow(dead_code)]
#[path = "icones/fichiers.rs"]
mod fichiers;

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons");
    for (path, contents) in fichiers::all() {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("dossier")).expect("dossier des icônes");
        std::fs::write(&path, contents.bytes()).expect("écriture de l'icône");
        println!("{}", path.display());
    }
}
