//! Écran « Programmes écartés » (T064, FR-024), sous Réglages : les
//! programmes marqués « Ce n'est pas un jeu », dont seul le nom est gardé.
//! L'en-tête reste fixe et seules les lignes défilent (design-system.md,
//! « Défilement ») : la liste peut compter plus d'une centaine de noms.
//!
//! « Proposer de nouveau » s'applique tout de suite : la ligne part au clic
//! et le focus passe à la ligne suivante, ou à la précédente si c'était la
//! dernière, ou au lien de retour. Rien ne se défait : l'agent rend le
//! programme aux non reconnus (`restore_dismissed`, contracts/ipc.md), où
//! il paraîtra à son prochain lancement.
//!
//! Une fois la réponse arrivée, l'écran reprend ce que dit la base, et son
//! message aussi ([`Teller`]) : une demande qui n'a pas été écrite ramène
//! sa ligne et le dit, et un message qui ne dit plus vrai se retire. Le
//! message a son propre sujet : il attend que celui qui défait un écart
//! s'en aille.

#[cfg(test)]
mod tests;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use tdj_core::model::ProgramId;
use tdj_core::protocol::{Outcome, UiMessage};
use tdj_store::DismissedProgram;

use super::rows::{Named, Rows, Taken};
use super::teller::Teller;
use super::{BOTTOM, column, header, page, program_row};
use crate::appearance::Appearance;
use crate::button::secondary_button;
use crate::commands::Commands;
use crate::data::Database;
use crate::feed::Feed;
use crate::i18n::{I18n, Template, Text};
use crate::link::back_link;
use crate::message::{MessageEvent, Notice, Subject};
use crate::scroll::ScrollArea;
use crate::tab::{Screen, Tab};
use crate::text::notice;
use crate::theme::{Colors, size, space};

/// Ce que dit le message de l'écran.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
    /// Sorti de la liste : il sera de nouveau proposé.
    Restored(Named),
    /// La demande n'a pas été écrite : il est resté dans la liste.
    Refused(Named),
}

impl super::teller::Told for Told {
    fn still_true(&self, listed: &dyn Fn(ProgramId) -> Option<bool>) -> Option<Told> {
        let wanted = match self {
            Told::Restored(_) => false,
            Told::Refused(_) => true,
        };
        let program = match self {
            Told::Restored(program) | Told::Refused(program) => program.id,
        };
        (listed(program) == Some(wanted)).then(|| self.clone())
    }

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
    data_version: u64,
    /// « Proposer de nouveau », sur chaque ligne.
    rows: Rows<DismissedProgram, FocusHandle>,
    teller: Teller<Told>,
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
            data_version: feed.read(cx).data_version(),
            rows: Rows::new(),
            teller: Teller::new(Subject::Dismissed),
            revealed: None,
        };
        screen.reload(cx);
        screen
    }

    /// À l'ouverture : en haut, la liste telle que la base la dit.
    pub fn enter(&mut self, cx: &mut Context<Dismissed>) {
        self.scroll.scroll_to_top();
        self.reload(cx);
    }

    /// Le message de l'écran est parti de lui-même : ce qui l'attendait se
    /// dit, s'il est encore vrai. Il n'a pas de bouton à défaire.
    pub fn message_event(&mut self, event: MessageEvent, cx: &mut Context<Dismissed>) {
        if let MessageEvent::Ended(_) = event {
            self.teller.ended(&|id| self.rows.listing(id), cx);
        }
    }

    /// Les noms des lignes affichées, dans l'ordre.
    #[cfg(test)]
    pub fn shown_for_test(&self) -> Vec<String> {
        self.rows.visible().map(|p| p.name.clone()).collect()
    }

    /// Le bouton d'une ligne affichée.
    #[cfg(test)]
    fn button_for_test(&self, name: &str) -> Option<FocusHandle> {
        let program = self.rows.visible().find(|p| p.name == name)?;
        self.rows.buttons(program.id).cloned()
    }

    #[cfg(test)]
    pub fn back_focus(&self) -> &FocusHandle {
        &self.back_focus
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
        self.rows.set(programs, || cx.focus_handle().tab_stop(true));
        self.teller.refresh(&|id| self.rows.listing(id), cx);
        cx.notify();
        true
    }

    /// Le bouton de la ligne `row`, ou le lien de retour sans ligne.
    fn focus_row_or_back(
        &self,
        row: Option<ProgramId>,
        window: &mut Window,
        cx: &mut Context<Dismissed>,
    ) {
        let focus = row
            .and_then(|row| self.rows.buttons(row))
            .unwrap_or(&self.back_focus);
        window.focus(focus, cx);
    }

    fn restore(&mut self, program: ProgramId, window: &mut Window, cx: &mut Context<Dismissed>) {
        let Some(Taken {
            program: named,
            next,
        }) = self.rows.take(program)
        else {
            return;
        };
        // Le focus suit la liste ; la liste vidée, il va au lien de retour.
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
        self.rows.answered(program.id);
        let listed = self.reload(cx).then(|| self.rows.listed(program.id));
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
            (_, Some(true)) => self.teller.tell(Told::Refused(program), cx),
            // Sorti de la liste, même sans réponse : seul « Proposer de
            // nouveau » efface un programme écarté.
            (Ok(Outcome::Done { .. }), _) | (_, Some(false)) => {
                self.teller.tell(Told::Restored(program), cx);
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
            self.rows.buttons(id).expect("chaque ligne a son bouton"),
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
        )))
        .debug_selector(move || format!("program-restore-{key}"));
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
            .rows
            .visible()
            .enumerate()
            .find(|(_, program)| {
                self.rows
                    .buttons(program.id)
                    .is_some_and(|button| button.is_focused(window))
            })
            .map(|(index, program)| (index, program.id));
        if let Some((index, id)) = focused
            && self.revealed != Some(id)
        {
            self.scroll.reveal(index);
        }
        self.revealed = focused.map(|(_, id)| id);
        let colors = Appearance::colors(cx);
        let shown: Vec<&DismissedProgram> = self.rows.visible().collect();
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
