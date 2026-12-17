//! Sous Windows, le logo devient l'icône de l'exécutable : la ressource 1,
//! que GPUI charge aussi pour la fenêtre et la barre des tâches (#112).

fn main() {
    println!("cargo::rerun-if-changed=temps-de-jeu.rc");
    println!("cargo::rerun-if-changed=../../assets/icons/windows/temps-de-jeu.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("temps-de-jeu.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("icône de l'exécutable");
    }
}
