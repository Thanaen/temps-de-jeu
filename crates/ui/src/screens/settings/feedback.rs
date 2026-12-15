//! Build perso (fonction `perso`, docs/perso.md) : « Envoyer un retour »,
//! sous les réglages, quand le build perso est installé. Le texte et ses
//! captures d'écran (collées depuis le presse-papiers ou choisies sur le
//! disque) sont déposés dans la boîte des retours (`tdj_store::perso`) ;
//! l'agent en fait une issue du dépôt privé dès que l'accès à Internet le
//! permet. Textes en français seulement : ce build n'a qu'un lecteur. Sans
//! la fonction `perso`, [`Feedback`] ne dessine rien.

#[cfg(feature = "perso")]
pub use on::Feedback;

#[cfg(not(feature = "perso"))]
pub use off::Feedback;

#[cfg(not(feature = "perso"))]
mod off {
    use gpui::{Context, Div, Window};

    use super::super::Settings;
    use crate::theme::Colors;

    pub struct Feedback;

    impl Feedback {
        pub fn new(_cx: &mut Context<Settings>) -> Feedback {
            Feedback
        }

        pub fn element(
            &mut self,
            _colors: &Colors,
            _window: &mut Window,
            _cx: &mut Context<Settings>,
        ) -> Option<Div> {
            None
        }
    }
}

#[cfg(feature = "perso")]
mod on {
    use std::path::{Path, PathBuf};

    use gpui::{
        App, AppContext as _, ClipboardEntry, Context, Div, Entity, FocusHandle, ImageFormat,
        InteractiveElement as _, ParentElement as _, PathPromptOptions, Role,
        StatefulInteractiveElement as _, Styled as _, Window, div, relative,
    };
    use gpui_base::input::{InputEditorStyle, Textarea, TextareaState};
    use tdj_store::perso::{FEEDBACK_MAX_IMAGES, IMAGE_MAX_BYTES, Image, ImageKind};

    use super::super::Settings;
    use crate::button::secondary_button;
    use crate::theme::{Colors, radius, space, type_size};

    /// Le plus gros fichier lu sur le disque : un BMP non compressé, plus
    /// lourd que le PNG qu'il devient, peut dépasser [`IMAGE_MAX_BYTES`].
    const FILE_MAX_BYTES: u64 = 4 * IMAGE_MAX_BYTES as u64;

    pub struct Feedback {
        /// Le dossier du build perso ; `None` s'il n'est pas installé.
        perso: Option<PathBuf>,
        /// Créé au premier dessin, qui a la fenêtre.
        state: Option<Entity<TextareaState>>,
        images: Vec<Image>,
        focus: FocusHandle,
        paste_focus: FocusHandle,
        pick_focus: FocusHandle,
        status: Option<String>,
    }

    impl Feedback {
        pub fn new(cx: &mut Context<Settings>) -> Feedback {
            Feedback {
                perso: tdj_store::perso::installed().map(|(_, perso)| perso),
                state: None,
                images: Vec::new(),
                focus: cx.focus_handle().tab_stop(true),
                paste_focus: cx.focus_handle().tab_stop(true),
                pick_focus: cx.focus_handle().tab_stop(true),
                status: None,
            }
        }

        /// Dépose le texte saisi et les images jointes, puis vide le tout.
        fn send(&mut self, window: &mut Window, cx: &mut App) {
            let (Some(perso), Some(state)) = (&self.perso, &self.state) else {
                return;
            };
            let text = state.read(cx).value().trim().to_owned();
            if text.is_empty() && self.images.is_empty() {
                return;
            }
            let now_ms = jiff::Timestamp::now().as_millisecond();
            self.status = Some(
                match tdj_store::perso::deposit_feedback(perso, &text, &self.images, now_ms) {
                    Ok(()) => {
                        state.update(cx, |state, cx| state.clean(window, cx));
                        self.images.clear();
                        "Retour enregistré : il part bientôt si l'accès à Internet est actif."
                            .to_owned()
                    }
                    Err(e) => format!("Retour pas enregistré : {e}"),
                },
            );
        }

        /// Joint l'image du presse-papiers (Win+Maj+S, Impr. écran…).
        fn paste(&mut self, cx: &mut App) {
            let image = cx.read_from_clipboard().and_then(|item| {
                item.entries().iter().find_map(|entry| match entry {
                    ClipboardEntry::Image(image) => Some((image.format, image.bytes.clone())),
                    _ => None,
                })
            });
            self.status = Some(match image {
                Some((format, bytes)) => match self.attach(attachment(format, bytes)) {
                    Ok(()) => format!("Capture {} jointe.", self.images.len()),
                    Err(e) => format!("Image pas jointe : {e}"),
                },
                None => "Pas d'image dans le presse-papiers : fais une capture (Win+Maj+S), \
                         puis recommence."
                    .to_owned(),
            });
        }

        /// Ouvre le sélecteur de fichiers, puis joint les images choisies.
        fn pick(cx: &mut Context<Settings>) {
            let chosen = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: Some("Joindre".into()),
            });
            cx.spawn(async move |settings, cx| {
                let paths = match chosen.await {
                    Ok(Ok(Some(paths))) => paths,
                    Ok(Ok(None)) | Err(_) => return,
                    Ok(Err(e)) => {
                        let _ = settings.update(cx, |settings, cx| {
                            settings.feedback.status =
                                Some(format!("Sélecteur de fichiers indisponible : {e}"));
                            cx.notify();
                        });
                        return;
                    }
                };
                let _ = settings.update(cx, |settings, cx| {
                    settings.feedback.add_files(&paths);
                    cx.notify();
                });
            })
            .detach();
        }

        /// Joint les images choisies sur le disque, et dit celles refusées.
        fn add_files(&mut self, paths: &[PathBuf]) {
            let mut joined = 0;
            let mut refused = Vec::new();
            for path in paths {
                match self.attach(read_file(path)) {
                    Ok(()) => joined += 1,
                    Err(e) => refused.push(e),
                }
            }
            let mut status = match joined {
                0 => String::new(),
                1 => "1 image jointe.".to_owned(),
                n => format!("{n} images jointes."),
            };
            if !refused.is_empty() {
                if !status.is_empty() {
                    status.push(' ');
                }
                status.push_str(&format!("Pas jointe : {}.", refused.join(" ; ")));
            }
            self.status = (!status.is_empty()).then_some(status);
        }

        fn attach(&mut self, image: Result<Image, String>) -> Result<(), String> {
            if self.images.len() >= FEEDBACK_MAX_IMAGES {
                return Err(format!("{FEEDBACK_MAX_IMAGES} images au plus par retour"));
            }
            self.images.push(image?);
            Ok(())
        }

        /// Le titre, le champ, les images jointes, les boutons et ce qu'est
        /// devenu le dernier envoi ; rien hors du build perso installé.
        pub fn element(
            &mut self,
            colors: &Colors,
            window: &mut Window,
            cx: &mut Context<Settings>,
        ) -> Option<Div> {
            self.perso.as_ref()?;
            let state = self
                .state
                .get_or_insert_with(|| {
                    cx.new(|cx| {
                        let mut state = TextareaState::new(window, cx).auto_grow(3, 10);
                        state.set_placeholder(
                            "Ce qui coince, ce qui manque, ce qui plaît…",
                            window,
                            cx,
                        );
                        state
                    })
                })
                .clone();
            // Le thème peut changer : le style suit à chaque dessin.
            state.update(cx, |state, _| {
                state.set_editor_style(InputEditorStyle {
                    foreground: colors.text_primary.into(),
                    muted_foreground: colors.text_tertiary.into(),
                    background: colors.bg_surface.into(),
                    border: colors.border_strong.into(),
                    selection: colors.data_bar.into(),
                    caret: colors.text_primary.into(),
                    ..InputEditorStyle::default()
                });
            });
            let send = cx.listener(|settings: &mut Settings, _, window, cx| {
                settings.feedback.send(window, cx);
                cx.notify();
            });
            let paste = cx.listener(|settings: &mut Settings, _, _, cx| {
                settings.feedback.paste(cx);
                cx.notify();
            });
            let pick = cx.listener(|_: &mut Settings, _, _, cx| Feedback::pick(cx));
            let images = self.images.iter().enumerate().map(|(n, image)| {
                let remove = cx.listener(move |settings: &mut Settings, _, _, cx| {
                    if n < settings.feedback.images.len() {
                        settings.feedback.images.remove(n);
                        settings.feedback.status = None;
                        cx.notify();
                    }
                });
                div()
                    .flex()
                    .items_center()
                    .gap(space::S2)
                    .text_size(type_size::CAPTION)
                    .text_color(colors.text_secondary)
                    .child(format!("Capture {} · {}", n + 1, weight(image.bytes.len())))
                    .child(
                        div()
                            .id(("settings-feedback-image-remove", n))
                            .role(Role::Button)
                            .cursor_pointer()
                            .text_color(colors.text_tertiary)
                            .hover(|style| style.text_color(colors.text_primary))
                            .on_click(remove)
                            .child("Retirer"),
                    )
            });
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S2)
                    .py(space::S4)
                    .child(
                        div()
                            .text_size(type_size::BODY)
                            .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                            .text_color(colors.text_primary)
                            .child("Envoyer un retour"),
                    )
                    .child(div().text_size(type_size::SMALL).text_color(colors.text_secondary).child(
                        "Build perso : le retour part dans le dépôt privé, avec le numéro du build \
                         et les captures jointes.",
                    ))
                    .child(
                        div()
                            .p(space::S2)
                            .rounded(radius::MD)
                            .border_1()
                            .border_color(colors.border_strong)
                            .bg(colors.bg_surface)
                            .text_size(type_size::SMALL)
                            .text_color(colors.text_primary)
                            .child(Textarea::new(&state)),
                    )
                    .children(images)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(space::S3)
                            .child(
                                secondary_button(
                                    "settings-feedback-send",
                                    "Envoyer".to_owned(),
                                    &self.focus,
                                    colors.bg_app,
                                )
                                .on_click(move |event, window, cx| send(event, window, cx))
                                .element(colors),
                            )
                            .child(
                                secondary_button(
                                    "settings-feedback-paste",
                                    "Coller une capture".to_owned(),
                                    &self.paste_focus,
                                    colors.bg_app,
                                )
                                .on_click(move |event, window, cx| paste(event, window, cx))
                                .element(colors),
                            )
                            .child(
                                secondary_button(
                                    "settings-feedback-pick",
                                    "Joindre une image…".to_owned(),
                                    &self.pick_focus,
                                    colors.bg_app,
                                )
                                .on_click(move |event, window, cx| pick(event, window, cx))
                                .element(colors),
                            )
                            .children(self.status.clone().map(|status| {
                                div()
                                    .text_size(type_size::CAPTION)
                                    .text_color(colors.text_tertiary)
                                    .child(status)
                            })),
                    ),
            )
        }
    }

    /// Une image prête à joindre : PNG, JPEG, GIF et WebP tels quels (une
    /// issue les affiche), les autres formats (le BMP du presse-papiers de
    /// Windows) convertis en PNG.
    pub(super) fn attachment(format: ImageFormat, bytes: Vec<u8>) -> Result<Image, String> {
        let kind = match format {
            ImageFormat::Png => ImageKind::Png,
            ImageFormat::Jpeg => ImageKind::Jpeg,
            ImageFormat::Gif => ImageKind::Gif,
            ImageFormat::Webp => ImageKind::Webp,
            _ => {
                let decoded = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
                let mut png = Vec::new();
                decoded
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .map_err(|e| e.to_string())?;
                return checked(ImageKind::Png, png);
            }
        };
        checked(kind, bytes)
    }

    fn checked(kind: ImageKind, bytes: Vec<u8>) -> Result<Image, String> {
        if bytes.len() > IMAGE_MAX_BYTES {
            return Err(format!("plus de {}", weight(IMAGE_MAX_BYTES)));
        }
        Ok(Image { kind, bytes })
    }

    /// Une image du disque, reconnue à son extension.
    fn read_file(path: &Path) -> Result<Image, String> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let format = match extension.as_str() {
            "png" => ImageFormat::Png,
            "jpg" | "jpeg" => ImageFormat::Jpeg,
            "gif" => ImageFormat::Gif,
            "webp" => ImageFormat::Webp,
            "bmp" => ImageFormat::Bmp,
            _ => {
                return Err(format!(
                    "{name} n'est pas une image PNG, JPEG, GIF, WebP ou BMP"
                ));
            }
        };
        let size = std::fs::metadata(path)
            .map_err(|e| format!("{name} : {e}"))?
            .len();
        if size > FILE_MAX_BYTES {
            return Err(format!(
                "{name} pèse plus de {}",
                weight(FILE_MAX_BYTES as usize)
            ));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{name} : {e}"))?;
        attachment(format, bytes).map_err(|e| format!("{name} : {e}"))
    }

    /// Un poids lisible : « 245 Ko », « 3,2 Mo ».
    pub(super) fn weight(bytes: usize) -> String {
        const KIB: usize = 1024;
        if bytes < KIB * KIB {
            format!("{} Ko", bytes.div_ceil(KIB))
        } else {
            let tenths = (bytes * 10).div_ceil(KIB * KIB);
            format!("{},{} Mo", tenths / 10, tenths % 10)
        }
    }
}

#[cfg(all(test, feature = "perso"))]
mod tests;
