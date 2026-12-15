use super::*;

#[test]
fn a_taken_name_gets_the_next_number() {
    assert_eq!(numbered("temps-de-jeu.json", 1), "temps-de-jeu.json");
    assert_eq!(numbered("temps-de-jeu.json", 2), "temps-de-jeu (2).json");
    assert_eq!(numbered("sans-extension", 3), "sans-extension (3)");
}

#[test]
fn a_drive_root_keeps_its_path() {
    assert_eq!(
        folder_name(Path::new("/home/joueur/Documents")),
        "Documents"
    );
    assert_eq!(folder_name(Path::new("/")), "/");
}

#[test]
fn a_long_folder_name_is_cut_at_its_end() {
    let long = "Sauvegardes de l’historique de jeu de toute l’année";
    let shown = folder_name(Path::new("/home/joueur").join(long).as_path());
    assert_eq!(shown, "Sauvegardes de l’historique de…");
    assert_eq!(shown.chars().count(), 31);
    let fits = "Une longueur de trente-deux sign";
    assert_eq!(folder_name(Path::new(fits)), fits);
}
