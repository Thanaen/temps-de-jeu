//! Les fichiers d'icône livrés sont ceux que donne le logo : à régénérer
//! avec `cargo run -p tdj-agent --example icones` quand il change.

#[path = "../examples/icones/fichiers.rs"]
mod fichiers;

#[test]
fn the_delivered_icons_are_the_logo() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons");
    for (path, contents) in fichiers::all() {
        let bytes =
            std::fs::read(root.join(&path)).unwrap_or_else(|e| panic!("{} : {e}", path.display()));
        if let fichiers::Contents::Svg = contents {
            assert_eq!(bytes, contents.bytes(), "{}", path.display());
            continue;
        }
        let images = contents.images();
        let pngs = fichiers::pngs(&contents, &bytes);
        assert_eq!(pngs.len(), images.len(), "{}", path.display());
        for (png, image) in pngs.iter().zip(images) {
            let decoded = image::load_from_memory(png)
                .unwrap_or_else(|e| panic!("{} : {e}", path.display()))
                .into_rgba8();
            assert_eq!(decoded.dimensions(), (image.pixels, image.pixels));
            assert!(
                decoded.into_raw() == image.rgba(),
                "{} ({} px) n'est plus le logo : relancer l'exemple icones",
                path.display(),
                image.pixels
            );
        }
    }
}
