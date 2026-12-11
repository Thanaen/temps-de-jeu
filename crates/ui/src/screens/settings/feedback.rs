//! Build perso (fonction `perso`, docs/perso.md) : « Envoyer un retour »,
//! sous les réglages, quand le build perso est installé. Le texte est déposé
//! dans la boîte des retours (`tdj_store::perso`) ; l'agent en fait une issue
//! du dépôt privé dès que l'accès à Internet le permet. Textes en français
//! seulement : ce build n'a qu'un lecteur. Sans la fonction `perso`,
//! [`Feedback`] ne dessine rien.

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
    use std::path::PathBuf;

    use gpui::{
        App, AppContext as _, Context, Div, Entity, FocusHandle, ParentElement as _, Styled as _,
        Window, div, relative,
    };
    use gpui_base::input::{InputEditorStyle, Textarea, TextareaState};

    use super::super::Settings;
    use crate::button::secondary_button;
    use crate::theme::{Colors, radius, space, type_size};

    pub struct Feedback {
        /// Le dossier du build perso ; `None` s'il n'est pas installé.
        perso: Option<PathBuf>,
        /// Créé au premier dessin, qui a la fenêtre.
        state: Option<Entity<TextareaState>>,
        focus: FocusHandle,
        status: Option<String>,
    }

    impl Feedback {
        pub fn new(cx: &mut Context<Settings>) -> Feedback {
            Feedback {
                perso: tdj_store::perso::installed().map(|(_, perso)| perso),
                state: None,
                focus: cx.focus_handle().tab_stop(true),
                status: None,
            }
        }

        /// Dépose le texte saisi, puis vide le champ.
        fn send(&mut self, window: &mut Window, cx: &mut App) {
            let (Some(perso), Some(state)) = (&self.perso, &self.state) else {
                return;
            };
            let text = state.read(cx).value().trim().to_owned();
            if text.is_empty() {
                return;
            }
            let now_ms = jiff::Timestamp::now().as_millisecond();
            self.status = Some(
                match tdj_store::perso::deposit_feedback(perso, &text, now_ms) {
                    Ok(()) => {
                        state.update(cx, |state, cx| state.clean(window, cx));
                        "Retour enregistré : il part bientôt si l'accès à Internet est actif."
                            .to_owned()
                    }
                    Err(e) => format!("Retour pas enregistré : {e}"),
                },
            );
        }

        /// Le titre, le champ, le bouton et ce qu'est devenu le dernier
        /// envoi ; rien hors du build perso installé.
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
                        "Build perso : le retour part dans le dépôt privé, avec le numéro du build.",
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
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(space::S3)
                            .child(secondary_button(
                                "settings-feedback-send",
                                "Envoyer".to_owned(),
                                &self.focus,
                                colors.bg_app,
                                colors,
                                move |event, window, cx| send(event, window, cx),
                            ))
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
}
