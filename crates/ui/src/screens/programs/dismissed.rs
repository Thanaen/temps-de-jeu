//! Écran « Programmes écartés » (T064, FR-024), sous Réglages : les
//! programmes marqués « Ce n'est pas un jeu », dont seul le nom est gardé.
//! L'en-tête reste fixe et seules les lignes défilent (design-system.md,
//! « Défilement ») : la liste peut compter plus d'une centaine de noms.
//!
//! « Proposer de nouveau » s'applique tout de suite : la ligne part au clic
//! et le focus passe à la ligne suivante, ou à la précédente si c'était la
//! dernière, ou au lien de retour. Rien ne se défait : l'agent efface le
//! programme (`restore_dismissed`, contracts/ipc.md), qui reviendra parmi
//! les programmes non reconnus à son prochain lancement.
//!
//! Une fois la réponse arrivée, l'écran reprend ce que dit la base, et son
//! message aussi ([`Told`]) : une demande qui n'a pas été écrite ramène sa
//! ligne et le dit, et un message qui ne dit plus vrai se retire. Le
//! message a son propre sujet : il attend que celui qui défait un écart
//! s'en aille. Un échec ne se perd pas : ce qui suit attend qu'il s'en
//! aille, chaque échec à son tour, et ne se montre que s'il est encore vrai.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use tdj_core::model::ProgramId;
use tdj_core::protocol::{Outcome, UiMessage};
use tdj_store::DismissedProgram;

use super::{BOTTOM, column, header, page, program_row};
use crate::appearance::Appearance;
use crate::button::secondary_button;
use crate::commands::Commands;
use crate::data::Database;
use crate::feed::Feed;
use crate::i18n::{I18n, Template, Text};
use crate::link::back_link;
use crate::message::{MessageEvent, Notice, Subject};
use crate::name::middle_cut;
use crate::scroll::ScrollArea;
use crate::tab::{Screen, Tab};
use crate::text::notice;
use crate::theme::{Colors, size, space};

/// Un programme tel que les messages le nomment : coupé au milieu.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Named {
    id: ProgramId,
    name: String,
}

/// Ce que dit le message de l'écran.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
    /// Sorti de la liste : il sera de nouveau proposé.
    Restored(Named),
    /// La demande n'a pas été écrite : il est resté dans la liste.
    Refused(Named),
}

impl Told {
    fn program(&self) -> ProgramId {
        match self {
            Told::Restored(program) | Told::Refused(program) => program.id,
        }
    }

    /// Le message dit vrai quand la liste est celle que dit `listed` : dans
    /// la liste ou non, `None` tant qu'une demande attend sa réponse.
    fn still_true(&self, listed: impl Fn(ProgramId) -> Option<bool>) -> bool {
        let listed = listed(self.program());
        match self {
            Told::Restored(_) => listed == Some(false),
            Told::Refused(_) => listed == Some(true),
        }
    }

    /// Ce qui n'a pas été fait comme demandé : rien ne le remplace tant
    /// qu'il est à dire.
    fn failure(&self) -> bool {
        matches!(self, Told::Refused(_))
    }

    fn text(&self, i18n: &I18n) -> String {
        i18n.template(match self {
            Told::Restored(program) => Template::ProgramRestored {
                name: &program.name,
            },
            Told::Refused(program) => Template::ProgramRestoreRefused {
                name: &program.name,
            },
        })
    }
}

pub struct Dismissed {
    scroll: ScrollArea,
    back_focus: FocusHandle,
    /// L'écran est celui que montre la coquille.
    on_screen: bool,
    data_version: u64,
    /// Ce que dit la base, à la dernière lecture réussie.
    programs: Vec<DismissedProgram>,
    /// Le bouton de chaque ligne de `programs`.
    buttons: HashMap<ProgramId, FocusHandle>,
    /// Demandes envoyées, sans réponse encore : leur ligne est déjà partie.
    restoring: Vec<ProgramId>,
    /// Le message de l'écran, affiché ou en attente dans la zone, jusqu'à
    /// ce qu'il s'en aille.
    said: Option<Told>,
    /// Ce qui attend qu'un échec s'en aille, dans l'ordre : chaque échec,
    /// ou à défaut la confirmation la plus récente.
    waiting: Vec<Told>,
    /// La ligne dont le bouton avait le focus au dernier dessin.
    revealed: Option<ProgramId>,
}

/// Le lien « Réglages » : la coquille ouvre l'onglet.
impl EventEmitter<Screen> for Dismissed {}

/// Les messages de l'écran, que la coquille affiche.
impl EventEmitter<Notice> for Dismissed {}

impl Dismissed {
    pub fn new(feed: Entity<Feed>, cx: &mut Context<Dismissed>) -> Dismissed {
        cx.observe(&feed, |screen, feed, cx| {
            let version = feed.read(cx).data_version();
            if version != screen.data_version {
                screen.data_version = version;
                screen.reload(cx);
            }
        })
        .detach();
        let mut screen = Dismissed {
            scroll: ScrollArea::new("screen-dismissed"),
            back_focus: cx.focus_handle().tab_stop(true),
            on_screen: false,
            data_version: feed.read(cx).data_version(),
            programs: Vec::new(),
            buttons: HashMap::new(),
            restoring: Vec::new(),
            said: None,
            waiting: Vec::new(),
            revealed: None,
        };
        screen.reload(cx);
        screen
    }

    /// À l'ouverture : en haut, la liste telle que la base la dit.
    pub fn enter(&mut self, cx: &mut Context<Dismissed>) {
        self.on_screen = true;
        self.scroll.scroll_to_top();
        self.reload(cx);
    }

    /// Un autre écran s'ouvre.
    pub fn leave(&mut self) {
        self.on_screen = false;
    }

    /// Le message de l'écran est parti de lui-même : ce qui l'attendait se
    /// dit, s'il est encore vrai. Il n'a pas de bouton à défaire.
    pub fn message_event(&mut self, event: MessageEvent, cx: &mut Context<Dismissed>) {
        if let MessageEvent::Ended(_) = event {
            self.next(cx);
        }
    }

    /// Les noms des lignes affichées, dans l'ordre.
    #[cfg(test)]
    pub fn shown_for_test(&self) -> Vec<String> {
        self.visible().map(|p| p.name.clone()).collect()
    }

    /// Le bouton d'une ligne affichée.
    #[cfg(test)]
    fn button_for_test(&self, name: &str) -> Option<FocusHandle> {
        let program = self.visible().find(|p| p.name == name)?;
        self.buttons.get(&program.id).cloned()
    }

    #[cfg(test)]
    pub fn back_focus(&self) -> &FocusHandle {
        &self.back_focus
    }

    #[cfg(test)]
    fn scroll_for_test(&self) -> &ScrollArea {
        &self.scroll
    }

    fn visible(&self) -> impl Iterator<Item = &DismissedProgram> {
        self.programs
            .iter()
            .filter(|program| !self.restoring.contains(&program.id))
    }

    fn listed(&self, program: ProgramId) -> bool {
        self.programs.iter().any(|listed| listed.id == program)
    }

    /// Dans la liste ou non : `None` tant qu'une demande sur le programme
    /// attend sa réponse.
    fn listing(&self, program: ProgramId) -> Option<bool> {
        (!self.restoring.contains(&program)).then(|| self.listed(program))
    }

    /// Relit la liste et rend vrai si la lecture a réussi ; une base absente
    /// ou illisible laisse ce qu'on avait, sans rien en conclure.
    fn reload(&mut self, cx: &mut Context<Dismissed>) -> bool {
        let Some(programs) = cx
            .global::<Database>()
            .read(|store| store.dismissed_programs())
        else {
            return false;
        };
        let mut previous = std::mem::take(&mut self.buttons);
        self.buttons = programs
            .iter()
            .map(|program| {
                let button = previous
                    .remove(&program.id)
                    .unwrap_or_else(|| cx.focus_handle().tab_stop(true));
                (program.id, button)
            })
            .collect();
        self.programs = programs;
        // Le message affiché, ou en attente, ne dit plus vrai : il se retire.
        if self
            .said
            .as_ref()
            .is_some_and(|told| !told.still_true(|id| self.listing(id)))
        {
            cx.emit(Notice::Withdraw(Subject::Dismissed));
            self.next(cx);
        }
        cx.notify();
        true
    }

    /// Montre ce que dit `told`, ou le fait attendre derrière un échec qui
    /// n'est pas encore parti. Un échec ne se perd pas ; une confirmation ne
    /// passe pas devant un échec.
    fn tell(&mut self, told: Told, cx: &mut Context<Dismissed>) {
        if !self.said.as_ref().is_some_and(Told::failure) {
            self.say(told, cx);
        } else if told.failure() {
            self.waiting.retain(Told::failure);
            if !self.waiting.contains(&told) {
                self.waiting.push(told);
            }
        } else if !self.waiting.iter().any(Told::failure) {
            self.waiting = vec![told];
        }
    }

    fn say(&mut self, told: Told, cx: &mut Context<Dismissed>) {
        let text = told.text(cx.global::<I18n>());
        cx.emit(Notice::show(Subject::Dismissed, text));
        self.said = Some(told);
    }

    /// Le message est parti : ce qui l'attendait se dit, s'il est encore
    /// vrai ; le reste attend son tour.
    fn next(&mut self, cx: &mut Context<Dismissed>) {
        self.said = None;
        while !self.waiting.is_empty() {
            let told = self.waiting.remove(0);
            if told.still_true(|id| self.listing(id)) {
                self.say(told, cx);
                return;
            }
        }
    }

    /// Le bouton de la ligne `row`, ou le lien de retour sans ligne.
    fn focus_row_or_back(
        &self,
        row: Option<ProgramId>,
        window: &mut Window,
        cx: &mut Context<Dismissed>,
    ) {
        let focus = row
            .and_then(|row| self.buttons.get(&row))
            .unwrap_or(&self.back_focus);
        window.focus(focus, cx);
    }

    fn restore(&mut self, program: ProgramId, window: &mut Window, cx: &mut Context<Dismissed>) {
        // Une ligne déjà partie n'est plus affichée : un second clic ne
        // renvoie rien.
        let shown: Vec<&DismissedProgram> = self.visible().collect();
        let Some(index) = shown.iter().position(|p| p.id == program) else {
            return;
        };
        let named = Named {
            id: program,
            name: middle_cut(&shown[index].name),
        };
        // Le focus suit la liste : la ligne suivante, ou la précédente si
        // c'était la dernière ; la liste vidée, le lien de retour.
        let next = shown
            .get(index + 1)
            .or_else(|| index.checked_sub(1).and_then(|before| shown.get(before)))
            .map(|next| next.id);
        self.restoring.push(program);
        self.focus_row_or_back(next, window, cx);
        cx.notify();
        let sent = cx.global::<Commands>().send(
            UiMessage::RestoreDismissed {
                request_id: 1,
                program_id: program,
            },
            cx,
        );
        cx.spawn(async move |screen, cx| {
            let outcome = sent.await;
            let _ = screen.update(cx, |screen, cx| screen.answered(named, outcome, cx));
        })
        .detach();
    }

    fn answered(
        &mut self,
        program: Named,
        outcome: Result<Outcome, String>,
        cx: &mut Context<Dismissed>,
    ) {
        self.restoring.retain(|id| *id != program.id);
        let listed = self.reload(cx).then(|| self.listed(program.id));
        match &outcome {
            Ok(Outcome::Done { .. }) => {}
            Ok(Outcome::Failed(code)) => eprintln!(
                "temps-de-jeu : {} non reproposé, refusé par l'agent : {code:?}",
                program.name
            ),
            Err(e) => eprintln!("temps-de-jeu : {} non reproposé : {e}", program.name),
        }
        match (outcome, listed) {
            // Toujours dans la liste : la demande n'a pas été écrite, quoi
            // qu'ait répondu l'agent.
            (_, Some(true)) => self.tell(Told::Refused(program), cx),
            // Sorti de la liste, même sans réponse : seul « Proposer de
            // nouveau » efface un programme écarté.
            (Ok(Outcome::Done { .. }), _) | (_, Some(false)) => {
                self.tell(Told::Restored(program), cx);
            }
            // La base illisible : rien à conclure.
            (_, None) => {}
        }
    }

    fn row(
        &self,
        program: &DismissedProgram,
        last: bool,
        colors: &Colors,
        cx: &Context<Dismissed>,
    ) -> Div {
        let id = program.id;
        let key = id.0 as u64;
        let i18n = cx.global::<I18n>();
        let button = secondary_button(
            ("program-restore", key),
            i18n.text(Text::ProgramRestore),
            &self.buttons[&id],
            colors.bg_app,
            colors,
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.restore(id, window, cx);
            }),
        )
        .aria_label(SharedString::from(i18n.template(
            Template::ProgramRestoreAria {
                name: &program.name,
            },
        )));
        // Chaque ligne est un enfant de la zone qui défile, à la largeur du
        // contenu : la zone sait ainsi la montrer.
        div().w_full().child(
            div()
                .w_full()
                .max_w(size::CONTENT_MAX_WIDTH)
                .mx_auto()
                .px(size::PAGE_MARGIN)
                .child(
                    program_row(key, &program.name, None, [button], colors)
                        .when(last, |row| row.border_b_1()),
                ),
        )
    }
}

impl Render for Dismissed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Dismissed>) -> impl IntoElement {
        // La zone suit le focus d'une ligne à l'autre : Tab ne mène jamais
        // à un bouton caché sous le bord.
        let focused = self
            .visible()
            .enumerate()
            .find(|(_, program)| self.buttons[&program.id].is_focused(window))
            .map(|(index, program)| (index, program.id));
        if let Some((index, id)) = focused
            && self.revealed != Some(id)
        {
            self.scroll.reveal(index);
        }
        self.revealed = focused.map(|(_, id)| id);
        let colors = Appearance::colors(cx);
        let shown: Vec<&DismissedProgram> = self.visible().collect();
        let rows: Vec<Div> = shown
            .iter()
            .enumerate()
            .map(|(index, program)| self.row(program, index + 1 == shown.len(), &colors, cx))
            .collect();
        let i18n = cx.global::<I18n>();
        let back = back_link(
            "dismissed-back",
            i18n.text(Tab::Settings.msg()),
            &self.back_focus,
            &colors,
            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Screen::Tab(Tab::Settings))),
        );
        let title = i18n.text(Text::DismissedTitle);
        let intro = i18n.text(Text::DismissedIntro);
        if rows.is_empty() {
            let empty = notice(
                "dismissed-empty",
                i18n.text(Text::DismissedEmpty),
                colors.text_secondary,
            );
            let content = page(back, title, intro, rows, empty, &colors);
            return self.scroll.render(&colors, content);
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                column()
                    .flex_none()
                    .pb(space::S5)
                    .child(header(back, title, intro, &colors)),
            )
            .child(self.scroll.render_rows(&colors, rows, BOTTOM))
    }
}
