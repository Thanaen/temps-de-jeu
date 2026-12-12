//! Écran Réglages (T057, design-system.md, planche « Réglages ») : pour
//! l'instant le seul « Accès à Internet » (FR-036), avec ce qu'il permet et
//! ce que voient les services interrogés (FR-034), puis la version de l'app.
//!
//! La bascule change d'état au clic et l'agent écrit le réglage. Une fois
//! toutes les réponses arrivées, ou quand l'agent dit avoir écrit, elle
//! reprend ce que dit la base : refusée, perdue ou arrivée tard, une
//! demande ne la laisse pas mentir. Si elle revient ainsi en arrière, un
//! message le dit (T057a) ; il se retire si l'agent écrit finalement le
//! réglage demandé.

use gpui::{
    Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, ParentElement as _,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    relative,
};
use tdj_core::protocol::{Outcome, Setting};

use crate::appearance::Appearance;
use crate::commands::Commands;
use crate::data::Database;
use crate::env::Env;
use crate::feed::Feed;
use crate::i18n::{I18n, Text};
use crate::message::Notice;
use crate::scroll::ScrollArea;
use crate::text::exposed;
use crate::theme::{Colors, size, space, type_size};
use crate::toggle::{Toggle, ToggleState};

mod feedback;

/// La colonne des réglages : la fenêtre minimale moins ses marges, pour
/// qu'elle s'aligne sur l'icône Réglages.
const COLUMN_MAX_WIDTH: f32 = 756.;
/// Environ 90 signes par ligne.
const DESCRIPTION_MAX_WIDTH: f32 = 560.;
const DESCRIPTION_LINE_HEIGHT: f32 = 1.45;

pub struct Settings {
    scroll: ScrollArea,
    internet: ToggleState,
    /// Demandes envoyées à l'agent, sans réponse encore.
    pending: usize,
    /// La dernière valeur demandée.
    wanted: bool,
    /// Une demande a échoué depuis que toutes les réponses sont arrivées.
    failed: bool,
    /// Le message affiché, et la valeur qu'il dit non enregistrée.
    reported: Option<(SharedString, bool)>,
    data_version: u64,
    internet_focus: FocusHandle,
    /// Build perso : « Envoyer un retour ».
    feedback: feedback::Feedback,
}

impl Settings {
    pub fn new(feed: Entity<Feed>, cx: &mut Context<Settings>) -> Settings {
        // L'agent publie après avoir écrit un réglage, même une demande
        // dont la réponse n'a pas été attendue.
        cx.observe(&feed, |settings, feed, cx| {
            let version = feed.read(cx).data_version();
            if version != settings.data_version {
                settings.data_version = version;
                settings.sync(cx);
            }
        })
        .detach();
        let data_version = feed.read(cx).data_version();
        Settings {
            scroll: ScrollArea::new("screen-settings"),
            internet: ToggleState::new(stored_internet_access(cx)),
            pending: 0,
            wanted: false,
            failed: false,
            reported: None,
            data_version,
            internet_focus: cx.focus_handle().tab_stop(true),
            feedback: feedback::Feedback::new(cx),
        }
    }

    /// À l'ouverture : en haut, le réglage tel que la base le dit.
    pub fn enter(&mut self, cx: &mut Context<Settings>) {
        self.scroll.scroll_to_top();
        self.internet.reset(stored_internet_access(cx));
    }

    #[cfg(test)]
    pub fn internet_access(&self) -> bool {
        self.internet.on()
    }

    #[cfg(test)]
    pub fn internet_focus(&self) -> &FocusHandle {
        &self.internet_focus
    }

    fn set_internet_access(&mut self, on: bool, cx: &mut Context<Settings>) {
        if !self.internet.set(on) {
            return;
        }
        self.pending += 1;
        self.wanted = on;
        cx.notify();
        let sent = cx
            .global::<Commands>()
            .send(Setting::InternetAccess(on).message(1), cx);
        cx.spawn(async move |settings, cx| {
            let outcome = sent.await;
            let _ = settings.update(cx, |settings, cx| settings.answered(outcome, cx));
        })
        .detach();
    }

    fn answered(&mut self, outcome: Result<Outcome, String>, cx: &mut Context<Settings>) {
        self.pending -= 1;
        match outcome {
            Ok(Outcome::Done { .. }) => {}
            Ok(Outcome::Failed(code)) => {
                eprintln!("temps-de-jeu : accès à Internet refusé par l'agent : {code:?}");
                self.failed = true;
            }
            Err(e) => {
                eprintln!("temps-de-jeu : accès à Internet : {e}");
                self.failed = true;
            }
        }
        self.sync(cx);
    }

    /// Reprend ce que dit la base, une fois aucune demande en route, et dit
    /// si une demande ratée n'a pas été écrite.
    fn sync(&mut self, cx: &mut Context<Settings>) {
        if self.pending > 0 {
            return;
        }
        let stored = stored_internet_access(cx);
        if self.internet.set(stored) {
            cx.notify();
        }
        if let Some((text, _)) = self.reported.take_if(|(_, wanted)| *wanted == stored) {
            cx.emit(Notice::Withdraw(text));
        }
        if std::mem::take(&mut self.failed) && stored != self.wanted {
            let text = SharedString::from(cx.global::<I18n>().text(if stored {
                Text::SettingsInternetStillOn
            } else {
                Text::SettingsInternetStillOff
            }));
            self.reported = Some((text.clone(), self.wanted));
            cx.emit(Notice::Show(text));
        }
    }
}

impl EventEmitter<Notice> for Settings {}

/// Sans base encore, le réglage vaut sa valeur par défaut : actif. Une base
/// illisible le dit aussi, quand l'agent, lui, le tient pour coupé : rien ne
/// part sur un doute.
fn stored_internet_access(cx: &Context<Settings>) -> bool {
    cx.global::<Database>()
        .read(|store| store.internet_access())
        .unwrap_or(true)
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Settings>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let feedback = self.feedback.element(&colors, window, cx);
        let i18n = cx.global::<I18n>();
        let reduce_motion = cx.global::<Env>().reduce_motion;
        let use_text = i18n.text(Text::SettingsInternetUse);
        let privacy = i18n.text(Text::SettingsInternetPrivacy);
        let listener = cx.listener(|settings, on: &bool, _, cx| {
            settings.set_internet_access(*on, cx);
        });
        let internet = Toggle {
            id: "settings-internet",
            label: i18n.text(Text::SettingsInternet),
            description: format!("{use_text} {privacy}"),
            state: self.internet,
            focus: &self.internet_focus,
        }
        .render(&colors, reduce_motion, move |on, window, cx| {
            listener(&on, window, cx);
        });
        let footer = [
            format!("{} {}", i18n.text(Text::AppName), crate::VERSION),
            i18n.text(Text::ReadyPrivacy),
        ];
        let content = div()
            .w_full()
            .max_w(size::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(size::PAGE_MARGIN)
            .pt(space::S6)
            .pb(size::PAGE_MARGIN)
            .child(
                div()
                    .max_w(px(COLUMN_MAX_WIDTH))
                    .flex()
                    .flex_col()
                    .gap(space::S4)
                    .child(title(i18n.text(Text::TabSettings), &colors))
                    .child(
                        div()
                            .border_b_1()
                            .border_color(colors.border_subtle)
                            .child(item(
                                i18n.text(Text::SettingsInternet),
                                vec![use_text, privacy],
                                internet,
                                &colors,
                            )),
                    )
                    .children(feedback)
                    .child(footer_line(footer, &colors)),
            );
        self.scroll.render(&colors, content)
    }
}

fn title(text: String, colors: &Colors) -> Div {
    div()
        .min_h(size::CONTROL_HEIGHT)
        .flex()
        .items_center()
        .child(
            exposed("settings-title", text)
                .role(Role::Heading)
                .text_size(type_size::TITLE)
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(relative(1.2))
                .text_color(colors.text_primary),
        )
}

/// Un réglage : son titre et sa description à gauche, son contrôle à droite,
/// aligné sur la ligne du titre.
fn item(
    title: String,
    description: Vec<String>,
    control: impl IntoElement,
    colors: &Colors,
) -> Div {
    div()
        .flex()
        .items_start()
        .justify_between()
        .gap(space::S6)
        .py(space::S4)
        .border_t_1()
        .border_color(colors.border_subtle)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(type_size::BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                        .text_color(colors.text_primary)
                        .child(SharedString::from(title)),
                )
                .child(
                    div()
                        .max_w(px(DESCRIPTION_MAX_WIDTH))
                        .flex()
                        .flex_col()
                        .gap(space::S2)
                        .children(description.into_iter().map(|paragraph| {
                            div()
                                .text_size(type_size::SMALL)
                                .line_height(relative(DESCRIPTION_LINE_HEIGHT))
                                .text_color(colors.text_secondary)
                                .child(SharedString::from(paragraph))
                        })),
                ),
        )
        .child(
            div()
                .flex_none()
                .h(size::CONTROL_HEIGHT)
                .mt(px(-5.))
                .mr(px(-2.))
                .flex()
                .items_center()
                .child(control),
        )
}

/// « Temps de Jeu 0.1.0 · Les temps de jeu restent sur cet ordinateur. »
fn footer_line(parts: [String; 2], colors: &Colors) -> Div {
    let [version, privacy] = parts;
    div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .text_size(type_size::CAPTION)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .text_color(colors.text_tertiary)
        .child(exposed("settings-version", version))
        .child(div().mx(px(6.)).child("·"))
        .child(exposed("settings-privacy", privacy))
}
