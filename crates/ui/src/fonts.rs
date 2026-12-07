//! Fontes embarquées (licence SIL OFL 1.1, fichiers dans `assets/fonts/`).

use std::borrow::Cow;

use gpui::App;

const FONTS: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/InstrumentSans-Regular.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-Medium.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/AzeretMono-Regular.ttf"),
    include_bytes!("../assets/fonts/AzeretMono-Medium.ttf"),
    include_bytes!("../assets/fonts/AzeretMono-SemiBold.ttf"),
];

/// Enregistre les fontes du design system auprès de GPUI.
pub fn register(cx: &App) {
    let fonts = FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    cx.text_system()
        .add_fonts(fonts)
        .expect("fontes embarquées valides");
}
