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
    ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div,
};
use tdj_core::model::ProgramId;
use tdj_core::protocol::{Outcome, UiMessage};
use tdj_store::DismissedProgram;

use super::rows::{Named, Rows, Taken};
use super::{bottom, column, content_width, header, program_row, row_button};
use crate::appearance::Appearance;
use crate::commands::Commands;
use crate::data::Database;
use crate::feed::Feed;
use crate::i18n::{I18n, Template, Text};
use crate::link::back_link;
use crate::message::{MessageEvent, Notice, Subject};
use crate::screens::teller::Teller;
use crate::scroll::ScrollArea;
use crate::tab::{Screen, Tab};
use crate::text::notice;
use crate::theme::{Colors, space};

/// Ce que dit le message de l'écran.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
    /// Sorti de la liste : il sera de nouveau proposé.
    Restored(Named),
    /// La demande n'a pas été écrite : il est resté dans la liste.
    Refused(Named),
}

impl crate::screens::teller::Told for Told {
    type Key = ProgramId;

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

    /// Le lien de retour, qui prend le focus à l'ouverture.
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

    fn row(&self, program: &DismissedProgram, colors: &Colors, cx: &Context<Dismissed>) -> Div {
        let id = program.id;
        let key = id.0 as u64;
        let i18n = cx.global::<I18n>();
        let button = row_button(
            ("program-restore", key),
            i18n.text(Text::ProgramRestore),
            i18n.template(Template::ProgramRestoreAria {
                name: &program.name,
            }),
            self.rows.buttons(id).expect("chaque ligne a son bouton"),
            colors,
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.restore(id, window, cx);
            }),
        );
        // Chaque ligne est un enfant de la zone qui défile, à la largeur du
        // contenu : la zone sait ainsi la montrer. Son filet est en bas ;
        // celui de l'en-tête tient lieu du premier.
        content_width().child(program_row(key, &program.name, None, [button], colors).border_b_1())
    }
}

impl Render for Dismissed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Dismissed>) -> impl IntoElement {
        let focused = self
            .rows
            .visible()
            .enumerate()
            .find(|(_, program)| {
                self.rows
                    .buttons(program.id)
                    .is_some_and(|button| button.is_focused(window))
            })
            .map(|(index, program)| (index, program.id.0 as u64));
        let colors = Appearance::colors(cx);
        let mut rows: Vec<Div> = self
            .rows
            .visible()
            .map(|program| self.row(program, &colors, cx))
            .collect();
        let listed = !rows.is_empty();
        let i18n = cx.global::<I18n>();
        if !listed {
            rows.push(content_width().child(notice(
                "dismissed-empty",
                i18n.text(Text::DismissedEmpty),
                colors.text_secondary,
            )));
        }
        let back = back_link(
            "dismissed-back",
            i18n.text(Tab::Settings.msg()),
            &self.back_focus,
            &colors,
            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Screen::Tab(Tab::Settings))),
        );
        // L'en-tête reste fixe ; son filet marque le bord sous lequel les
        // lignes défilent. La liste vide n'en a pas.
        let header = header(
            back,
            i18n.text(Text::DismissedTitle),
            i18n.text(Text::DismissedIntro),
            &colors,
        )
        .pb(space::S5)
        .when(listed, |header| {
            header.border_b_1().border_color(colors.border_subtle)
        });
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(column().flex_none().child(header))
            .child(self.scroll.render_rows(&colors, rows, bottom(), focused))
    }
}
