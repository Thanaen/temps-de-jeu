//! Écran Réglages (T057, design-system.md, planche « Réglages ») : pour
//! l'instant « Accès à Internet » (FR-036), avec ce qu'il permet et ce que
//! voient les services interrogés (FR-034), puis les programmes écartés
//! (FR-024), dont le lien ouvre la liste, l'export de l'historique
//! (FR-031), « Effacer toutes les données » (FR-026) et la version de l'app.
//!
//! La bascule change d'état au clic et l'agent écrit le réglage. Une fois
//! toutes les réponses arrivées, ou quand l'agent dit avoir écrit, elle
//! reprend ce que dit la base : refusée, perdue ou arrivée tard, une
//! demande ne la laisse pas mentir. Si elle revient ainsi en arrière, un
//! message le dit (T057a) ; il se retire si l'agent écrit finalement le
//! réglage demandé.

use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, relative,
};
use tdj_core::protocol::{Outcome, Setting};

use crate::appearance::Appearance;
use crate::commands::{Commands, log};
use crate::data::Database;
use crate::env::Env;
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::icon::Icon;
use crate::link::text_link;
use crate::message::{Notice, Subject};
use crate::scroll::ScrollArea;
use crate::tab::Screen;
use crate::text::{exposed, page_title};
use crate::theme::{Colors, size, space, type_size};
use crate::toggle::{Toggle, ToggleState};

pub(crate) mod export;
mod feedback;
pub(crate) mod wipe;

/// La colonne des réglages : la fenêtre minimale moins ses marges, pour
/// qu'elle s'aligne sur l'icône Réglages.
const COLUMN_MAX_WIDTH: f32 = 756.;
/// Environ 90 signes par ligne.
const DESCRIPTION_MAX_WIDTH: f32 = 560.;
/// Ce dont la boîte d'un contrôle dépasse la colonne à droite : la bascule
/// déborde de 2 px.
const CONTROL_OVERHANG: gpui::Pixels = px(2.);
const DESCRIPTION_LINE_HEIGHT: f32 = 1.45;

pub struct Settings {
    scroll: ScrollArea,
    internet: ToggleState,
    /// Demandes envoyées à l'agent, sans réponse encore.
    pending: usize,
    /// La dernière valeur demandée.
    wanted: bool,
    data_version: u64,
    /// Le titre prend le focus, sans anneau, quand le lien qui l'avait
    /// disparaît ; il n'est pas dans l'ordre de tabulation, Tab repart de
    /// lui.
    title_focus: FocusHandle,
    internet_focus: FocusHandle,
    /// Les programmes écartés, à la dernière lecture réussie de la base.
    dismissed: u32,
    dismissed_focus: FocusHandle,
    export: export::Exporter,
    wipe: wipe::Wiper,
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
                settings.reread(cx);
                if let Some(stored) = settings.sync(cx)
                    && stored == settings.wanted
                {
                    cx.emit(Notice::Withdraw(Subject::InternetAccess));
                }
            }
        })
        .detach();
        let data_version = feed.read(cx).data_version();
        let stored = stored_internet_access(cx);
        let mut settings = Settings {
            scroll: ScrollArea::new("screen-settings"),
            internet: ToggleState::new(stored),
            pending: 0,
            wanted: stored,
            data_version,
            title_focus: cx.focus_handle(),
            internet_focus: cx.focus_handle().tab_stop(true),
            dismissed: 0,
            dismissed_focus: cx.focus_handle().tab_stop(true),
            export: export::Exporter::new(cx),
            wipe: wipe::Wiper::new(cx),
            feedback: feedback::Feedback::new(cx),
        };
        settings.count_dismissed(cx);
        settings
    }

    /// À l'ouverture : en haut, le réglage tel que la base le dit.
    pub fn enter(&mut self, cx: &mut Context<Settings>) {
        self.scroll.scroll_to_top();
        self.internet.reset(stored_internet_access(cx));
        self.reread(cx);
        self.wipe.close();
    }

    /// Ce que les réglages lisent de la base, relu.
    fn reread(&mut self, cx: &mut Context<Settings>) {
        self.count_dismissed(cx);
        self.export.refresh(cx);
        self.wipe.refresh(cx);
    }

    /// Au retour des programmes écartés : le focus revient sur leur lien,
    /// ou, la liste vidée, sur le titre, comme après « Tout effacer »
    /// (design-system.md).
    pub fn come_back(&mut self, window: &mut Window, cx: &mut Context<Settings>) {
        self.enter(cx);
        if self.dismissed > 0 {
            window.focus(&self.dismissed_focus, cx);
        } else {
            window.focus(&self.title_focus, cx);
        }
    }

    #[cfg(test)]
    pub fn dismissed_focus(&self) -> &FocusHandle {
        &self.dismissed_focus
    }

    #[cfg(test)]
    pub fn title_focus(&self) -> &FocusHandle {
        &self.title_focus
    }

    /// Ce que dit le contrôle « Programmes écartés ».
    #[cfg(test)]
    pub fn dismissed_for_test(&self, i18n: &I18n) -> String {
        self.dismissed_label(i18n)
    }

    /// « 3 programmes », ou « Aucun ».
    fn dismissed_label(&self, i18n: &I18n) -> String {
        if self.dismissed == 0 {
            i18n.text(Text::SettingsDismissedNone)
        } else {
            i18n.count(Counted::DismissedPrograms, u64::from(self.dismissed))
        }
    }

    /// Une base absente ou illisible laisse le compte d'avant.
    fn count_dismissed(&mut self, cx: &mut Context<Settings>) {
        if let Some(count) = cx
            .global::<Database>()
            .read(|store| store.dismissed_count())
            && count != self.dismissed
        {
            self.dismissed = count;
            cx.notify();
        }
    }

    /// « 3 programmes », qui ouvre leur liste, ou « Aucun ».
    fn dismissed_control(&self, colors: &Colors, cx: &Context<Settings>) -> AnyElement {
        let i18n = cx.global::<I18n>();
        let label = self.dismissed_label(i18n);
        if self.dismissed == 0 {
            // Le texte s'arrête au bord de la colonne, où s'arrête la
            // bascule, et non au bord de sa boîte, qui le dépasse.
            return div()
                .mr(CONTROL_OVERHANG)
                .text_size(type_size::SMALL)
                .text_color(colors.text_secondary)
                .child(SharedString::from(label))
                .into_any_element();
        }
        // Lu seul, le lien dit aussi ce qu'il compte.
        let aria = i18n.template(Template::SettingsDismissedAria { count: &label });
        text_link(
            "settings-dismissed",
            label,
            Icon::ChevronRight,
            &self.dismissed_focus,
            colors.bg_app,
            colors,
            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Screen::Dismissed)),
        )
        .aria_label(SharedString::from(aria))
        .into_any_element()
    }

    #[cfg(test)]
    pub fn exporter(&self) -> &export::Exporter {
        &self.export
    }

    #[cfg(test)]
    pub fn wiper(&self) -> &wipe::Wiper {
        &self.wipe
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
        cx.emit(Notice::Withdraw(Subject::InternetAccess));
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
        log("accès à Internet", &outcome);
        // Toutes les réponses arrivées, la base ne dit pas ce qui a été
        // demandé en dernier : la demande n'a pas été écrite.
        if let Some(stored) = self.sync(cx)
            && stored != self.wanted
        {
            let text = cx.global::<I18n>().text(if stored {
                Text::SettingsInternetStillOn
            } else {
                Text::SettingsInternetStillOff
            });
            cx.emit(Notice::show(Subject::InternetAccess, text));
        }
    }

    /// Reprend ce que dit la base, une fois aucune demande en route, et le
    /// rend.
    fn sync(&mut self, cx: &mut Context<Settings>) -> Option<bool> {
        if self.pending > 0 {
            return None;
        }
        let stored = stored_internet_access(cx);
        if self.internet.set(stored) {
            cx.notify();
        }
        Some(stored)
    }
}

impl EventEmitter<Notice> for Settings {}

/// Le lien des programmes écartés : la coquille ouvre leur écran.
impl EventEmitter<Screen> for Settings {}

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
        // La liste vidée pendant que son lien a le focus : le lien part,
        // le focus va au titre, comme au retour d'une liste vidée.
        if self.dismissed == 0 && self.dismissed_focus.is_focused(window) {
            window.focus(&self.title_focus, cx);
        }
        let colors = Appearance::colors(cx);
        let feedback = self.feedback.element(&colors, window, cx);
        let dismissed = self.dismissed_control(&colors, cx);
        let export = self.export.control(&colors, cx);
        let wipe = self.wipe.control(&colors, cx);
        let dialog = self.wipe.dialog(&colors, window, cx);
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
                    .child(title(
                        i18n.text(Text::TabSettings),
                        &self.title_focus,
                        &colors,
                    ))
                    .child(
                        div()
                            .border_b_1()
                            .border_color(colors.border_subtle)
                            .child(item(
                                i18n.text(Text::SettingsInternet),
                                vec![use_text, privacy],
                                internet,
                                &colors,
                            ))
                            .child(item(
                                i18n.text(Text::SettingsExport),
                                vec![self.export.description(i18n)],
                                export,
                                &colors,
                            ))
                            .child(item(
                                i18n.text(Text::DismissedTitle),
                                vec![i18n.text(Text::SettingsDismissed)],
                                dismissed,
                                &colors,
                            ))
                            .child(item(
                                i18n.text(Text::SettingsWipe),
                                self.wipe.description(i18n),
                                wipe,
                                &colors,
                            )),
                    )
                    .children(feedback)
                    .child(footer_line(footer, &colors))
                    .children(dialog),
            );
        self.scroll.render(&colors, content)
    }
}

/// Le titre ; il prend le focus sans anneau.
fn title(text: String, focus: &FocusHandle, colors: &Colors) -> Div {
    div()
        .min_h(size::CONTROL_HEIGHT)
        .flex()
        .items_center()
        .child(page_title("settings-title", text, colors).track_focus(focus))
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
