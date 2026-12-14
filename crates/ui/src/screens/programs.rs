//! Écran « Programmes non reconnus » (T064, FR-021, design-system.md,
//! planche « Programmes non reconnus ») : ce que l'agent a vu tourner sans
//! savoir si c'est un jeu. Rien n'y compte dans les statistiques tant que
//! l'utilisateur n'a pas tranché, un programme à la fois.
//!
//! « C'est un jeu » et « Ce n'est pas un jeu » s'appliquent tout de suite,
//! sans fenêtre de confirmation : la ligne part au clic et le focus passe à
//! la ligne suivante, ou à la précédente si c'était la dernière. Seul
//! « Ce n'est pas un jeu » se défait (contracts/ipc.md : `mark_game` ne
//! rend pas de jeton) ; son message propose « Annuler », ou « Tout
//! annuler » quand plusieurs écarts sont dans le délai, et dit alors tout
//! ce qu'il défait. Une fois les réponses arrivées, l'écran reprend ce que
//! dit la base : une décision refusée ou restée sans réponse ramène sa
//! ligne, et un message le dit ; il se retire si l'agent l'écrit plus tard.
//!
//! Les morceaux de l'écran (page, pavé, nom coupé au milieu) servent aussi
//! à la liste des programmes écartés, dans les Réglages.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use gpui::{
    ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement,
    ParentElement as _, Render, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, px, relative,
};
use jiff::civil::Date;
use tdj_core::model::ProgramId;
use tdj_core::protocol::{NotGameTarget, Outcome, UiMessage};
use tdj_store::UnrecognizedProgram;

use crate::appearance::Appearance;
use crate::button::secondary_button;
use crate::clock::Clock;
use crate::commands::Commands;
use crate::data::Database;
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::icon::Icon;
use crate::link::back_link;
use crate::message::{MessageEvent, Notice, Subject};
use crate::name::{NameStyle, middle_cut, program_label};
use crate::scroll::ScrollArea;
use crate::tab::{Screen, Tab};
use crate::text::{dots, exposed, notice};
use crate::theme::{Colors, radius, size, space, type_size};

/// Le titre et son paragraphe : environ 100 signes par ligne.
const INTRO_MAX_WIDTH: f32 = 680.;
/// Le pavé « ? » d'un programme.
const ICON_BOX: f32 = 40.;

/// Ce que l'utilisateur décide d'un programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Game,
    NotGame,
}

impl Decision {
    /// Rang de son bouton dans la ligne.
    fn index(self) -> usize {
        match self {
            Decision::Game => 0,
            Decision::NotGame => 1,
        }
    }

    fn message(self, program_id: ProgramId) -> UiMessage {
        match self {
            Decision::Game => UiMessage::MarkGame {
                request_id: 1,
                program_id,
                game_id: None,
            },
            Decision::NotGame => UiMessage::MarkNotGame {
                request_id: 1,
                target: NotGameTarget::Program { program_id },
            },
        }
    }
}

/// Un écart que l'agent peut encore défaire.
struct Undoable {
    program: ProgramId,
    name: String,
    token: String,
}

pub struct Unrecognized {
    scroll: ScrollArea,
    back_focus: FocusHandle,
    data_version: u64,
    /// Ce que dit la base.
    programs: Vec<UnrecognizedProgram>,
    /// Décisions envoyées, sans réponse encore : leur ligne est déjà partie.
    deciding: Vec<ProgramId>,
    /// Les écarts que le message affiché propose de défaire, du plus ancien
    /// au plus récent.
    undoable: Vec<Undoable>,
    /// Le programme dont la décision n'a pas été écrite, tant que son
    /// message est affiché.
    refused: Option<ProgramId>,
    /// Les deux boutons de chaque ligne, par décision.
    buttons: HashMap<ProgramId, [FocusHandle; 2]>,
}

/// Le lien « Jeux » : la coquille ouvre l'onglet.
impl EventEmitter<Screen> for Unrecognized {}

/// Les messages de l'écran, que la coquille affiche.
impl EventEmitter<Notice> for Unrecognized {}

impl Unrecognized {
    pub fn new(feed: Entity<Feed>, cx: &mut Context<Unrecognized>) -> Unrecognized {
        cx.observe(&feed, |screen, feed, cx| {
            let version = feed.read(cx).data_version();
            if version != screen.data_version {
                screen.data_version = version;
                screen.reload(cx);
            }
        })
        .detach();
        let mut screen = Unrecognized {
            scroll: ScrollArea::new("screen-unrecognized"),
            back_focus: cx.focus_handle().tab_stop(true),
            data_version: feed.read(cx).data_version(),
            programs: Vec::new(),
            deciding: Vec::new(),
            undoable: Vec::new(),
            refused: None,
            buttons: HashMap::new(),
        };
        screen.reload(cx);
        screen
    }

    /// À l'ouverture : en haut, la liste telle que la base la dit.
    pub fn enter(&mut self, cx: &mut Context<Unrecognized>) {
        self.scroll.scroll_to_top();
        self.reload(cx);
    }

    /// Ce que la zone de message dit d'un message de l'écran. `refocus` :
    /// le focus était sur le bouton du message, qui s'en va ; il passe à la
    /// première ligne revenue.
    pub fn message_event(
        &mut self,
        event: MessageEvent,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<Unrecognized>,
    ) {
        match event {
            MessageEvent::Undo(Subject::Programs) => self.undo_all(refocus, window, cx),
            MessageEvent::Ended(Subject::Programs) => self.undoable.clear(),
            MessageEvent::Ended(Subject::ProgramRefused) => self.refused = None,
            MessageEvent::Undo(_) | MessageEvent::Ended(_) => {}
        }
    }

    /// Les noms des lignes affichées, dans l'ordre.
    #[cfg(test)]
    pub fn shown_for_test(&self) -> Vec<String> {
        self.visible().map(|p| p.name.clone()).collect()
    }

    /// Le bouton « C'est un jeu » (`not_game` faux) ou « Ce n'est pas un
    /// jeu » d'une ligne affichée.
    #[cfg(test)]
    pub fn button_for_test(&self, name: &str, not_game: bool) -> Option<FocusHandle> {
        let decision = if not_game {
            Decision::NotGame
        } else {
            Decision::Game
        };
        let program = self.visible().find(|p| p.name == name)?;
        self.buttons
            .get(&program.id)
            .map(|buttons| buttons[decision.index()].clone())
    }

    #[cfg(test)]
    pub fn back_focus(&self) -> &FocusHandle {
        &self.back_focus
    }

    fn visible(&self) -> impl Iterator<Item = &UnrecognizedProgram> {
        self.programs
            .iter()
            .filter(|program| !self.deciding.contains(&program.id))
    }

    /// Relit la liste ; une base absente ou illisible laisse ce qu'on avait.
    fn reload(&mut self, cx: &mut Context<Unrecognized>) {
        let Some(programs) = cx
            .global::<Database>()
            .read(|store| store.unrecognized_programs())
        else {
            return;
        };
        self.programs = programs;
        let programs = &self.programs;
        self.buttons
            .retain(|id, _| programs.iter().any(|program| program.id == *id));
        // Écrite finalement : le message du refus ne dit plus vrai.
        if let Some(refused) = self.refused
            && !self.listed(refused)
        {
            self.refused = None;
            cx.emit(Notice::Withdraw(Subject::ProgramRefused));
        }
        cx.notify();
    }

    fn listed(&self, program: ProgramId) -> bool {
        self.programs.iter().any(|listed| listed.id == program)
    }

    fn buttons(&mut self, program: ProgramId, cx: &Context<Unrecognized>) -> &[FocusHandle; 2] {
        self.buttons
            .entry(program)
            .or_insert_with(|| [0; 2].map(|_| cx.focus_handle().tab_stop(true)))
    }

    fn decide(
        &mut self,
        program: ProgramId,
        decision: Decision,
        window: &mut Window,
        cx: &mut Context<Unrecognized>,
    ) {
        // Une ligne déjà partie n'est plus affichée : un second clic ne
        // renvoie rien.
        let shown: Vec<&UnrecognizedProgram> = self.visible().collect();
        let Some(index) = shown.iter().position(|p| p.id == program) else {
            return;
        };
        let name = shown[index].name.clone();
        let shown: Vec<ProgramId> = shown.iter().map(|p| p.id).collect();
        self.deciding.push(program);
        // Le focus suit la liste : la ligne suivante, ou la précédente si
        // c'était la dernière ; la liste vidée, le lien de retour.
        let next = shown
            .get(index + 1)
            .or_else(|| index.checked_sub(1).and_then(|before| shown.get(before)));
        match next {
            Some(next) => {
                let focus = self.buttons(*next, cx)[decision.index()].clone();
                window.focus(&focus, cx);
            }
            None => window.focus(&self.back_focus, cx),
        }
        cx.notify();
        let sent = cx.global::<Commands>().send(decision.message(program), cx);
        cx.spawn(async move |screen, cx| {
            let outcome = sent.await;
            let _ = screen.update(cx, |screen, cx| {
                screen.answered(program, name, decision, outcome, cx);
            });
        })
        .detach();
    }

    fn answered(
        &mut self,
        program: ProgramId,
        name: String,
        decision: Decision,
        outcome: Result<Outcome, String>,
        cx: &mut Context<Unrecognized>,
    ) {
        self.deciding.retain(|id| *id != program);
        self.reload(cx);
        match outcome {
            Ok(Outcome::Done { undo }) => match (decision, undo) {
                (Decision::NotGame, Some(undo)) => {
                    self.undoable.push(Undoable {
                        program,
                        name: name.clone(),
                        token: undo.token,
                    });
                    self.offer_undo(cx);
                }
                // Le message d'un écart à défaire reste : il ne dit que ce
                // qu'il défait.
                (Decision::Game, _) if self.undoable.is_empty() => {
                    let text = cx.global::<I18n>().template(Template::ProgramMarkedGame {
                        name: &middle_cut(&name),
                    });
                    cx.emit(Notice::show(Subject::Programs, text));
                }
                _ => {}
            },
            Ok(Outcome::Failed(code)) => {
                eprintln!("temps-de-jeu : décision sur {name} refusée par l'agent : {code:?}");
            }
            Err(e) => eprintln!("temps-de-jeu : décision sur {name} : {e}"),
        }
        // Toujours dans la liste : la décision n'a pas été écrite, quoi
        // qu'ait répondu l'agent.
        if self.listed(program) {
            self.refused = Some(program);
            let text = cx.global::<I18n>().template(Template::ProgramRefused {
                name: &middle_cut(&name),
            });
            cx.emit(Notice::show(Subject::ProgramRefused, text));
        }
    }

    /// Le message qui propose de défaire les écarts dans le délai ; il
    /// repart pour 8 secondes.
    fn offer_undo(&self, cx: &mut Context<Unrecognized>) {
        let i18n = cx.global::<I18n>();
        let (text, button) = match self.undoable.as_slice() {
            [one] => (
                i18n.template(Template::ProgramDismissed {
                    name: &middle_cut(&one.name),
                }),
                Text::MessageUndo,
            ),
            all => (
                i18n.count(Counted::ProgramsDismissed, all.len() as u64),
                Text::MessageUndoAll,
            ),
        };
        let undo = Some(SharedString::from(i18n.text(button)));
        cx.emit(Notice::Show {
            subject: Subject::Programs,
            text: text.into(),
            undo,
        });
    }

    /// Défait tous les écarts du message. Ceux que l'agent ne défait pas
    /// (délai passé, pas de réponse) restent écartés, et un message le dit.
    fn undo_all(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Unrecognized>) {
        let undoable = std::mem::take(&mut self.undoable);
        if undoable.is_empty() {
            return;
        }
        let commands = cx.global::<Commands>();
        let sent: Vec<_> = undoable
            .iter()
            .map(|undo| {
                commands.send(
                    UiMessage::Undo {
                        request_id: 1,
                        undo_token: undo.token.clone(),
                    },
                    cx,
                )
            })
            .collect();
        let programs: Vec<ProgramId> = undoable.iter().map(|undo| undo.program).collect();
        cx.spawn_in(window, async move |screen, cx| {
            let mut failed = false;
            for answer in sent {
                match answer.await {
                    Ok(Outcome::Done { .. }) => {}
                    Ok(Outcome::Failed(code)) => {
                        eprintln!("temps-de-jeu : annulation refusée par l'agent : {code:?}");
                        failed = true;
                    }
                    Err(e) => {
                        eprintln!("temps-de-jeu : annulation : {e}");
                        failed = true;
                    }
                }
            }
            let _ = screen.update_in(cx, |screen, window, cx| {
                screen.undone(&programs, failed, refocus, window, cx);
            });
        })
        .detach();
    }

    fn undone(
        &mut self,
        programs: &[ProgramId],
        failed: bool,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<Unrecognized>,
    ) {
        self.reload(cx);
        if failed {
            let text = cx.global::<I18n>().text(Text::ProgramsUndoFailed);
            cx.emit(Notice::show(Subject::Programs, text));
        }
        if !refocus {
            return;
        }
        // Le bouton du message est parti : le focus va à la première ligne
        // revenue, sinon au lien de retour.
        match programs.iter().find(|program| self.listed(**program)) {
            Some(back) => {
                let focus = self.buttons(*back, cx)[Decision::NotGame.index()].clone();
                window.focus(&focus, cx);
            }
            None => window.focus(&self.back_focus, cx),
        }
    }

    fn row(
        &mut self,
        program: &UnrecognizedProgram,
        today: Date,
        colors: &Colors,
        cx: &mut Context<Unrecognized>,
    ) -> Div {
        let id = program.id;
        let key = id.0 as u64;
        let [game_focus, not_game_focus] = self.buttons(id, cx).clone();
        let i18n = cx.global::<I18n>();
        let mut details = vec![i18n.template(Template::ProgramObserved {
            duration: &i18n.duration(program.observed),
        })];
        if let Some(first) = program.first_seen {
            details.push(i18n.program_seen(program.sightings, first, today));
        }
        let game = secondary_button(
            ("program-game", key),
            i18n.text(Text::ProgramIsGame),
            &game_focus,
            colors.bg_app,
            colors,
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.decide(id, Decision::Game, window, cx);
            }),
        )
        .aria_label(SharedString::from(i18n.template(
            Template::ProgramIsGameAria {
                name: &program.name,
            },
        )));
        let not_game = secondary_button(
            ("program-not-game", key),
            i18n.text(Text::ProgramNotGame),
            &not_game_focus,
            colors.bg_app,
            colors,
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.decide(id, Decision::NotGame, window, cx);
            }),
        )
        .aria_label(SharedString::from(i18n.template(
            Template::ProgramNotGameAria {
                name: &program.name,
            },
        )));
        program_row(colors)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().flex().child(program_label(
                        ("program-name", key),
                        &program.name,
                        name_style(colors),
                    )))
                    .child(dots(("program-details", key), details, colors)),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(space::S4)
                    .child(game)
                    .child(not_game),
            )
    }
}

impl Render for Unrecognized {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Unrecognized>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let today = cx.global::<Clock>().now().date();
        let shown: Vec<UnrecognizedProgram> = self.visible().cloned().collect();
        let rows: Vec<Div> = shown
            .iter()
            .map(|program| self.row(program, today, &colors, cx))
            .collect();
        let i18n = cx.global::<I18n>();
        let back = back_link(
            "unrecognized-back",
            i18n.text(Tab::Games.msg()),
            &self.back_focus,
            &colors,
            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Screen::Tab(Tab::Games))),
        );
        let empty = notice(
            "unrecognized-empty",
            i18n.text(Text::UnrecognizedEmpty),
            colors.text_secondary,
        );
        let content = page(
            back,
            i18n.text(Text::UnrecognizedTitle),
            i18n.text(Text::UnrecognizedIntro),
            rows,
            empty,
            &colors,
        );
        self.scroll.render(&colors, content)
    }
}

/// Un écran de programmes : le lien de retour, le titre et son paragraphe,
/// qui reste quand la liste se vide (rien ne saute après la dernière
/// décision), puis les lignes ou la phrase qui en tient lieu. La marge du
/// bas laisse la dernière ligne au-dessus du message.
fn page(
    back: Stateful<Div>,
    title: String,
    intro: String,
    rows: Vec<Div>,
    empty: Stateful<Div>,
    colors: &Colors,
) -> Div {
    let list = if rows.is_empty() {
        empty.into_any_element()
    } else {
        div()
            .border_b_1()
            .border_color(colors.border_subtle)
            .children(rows)
            .into_any_element()
    };
    div()
        .w_full()
        .max_w(size::CONTENT_MAX_WIDTH)
        .mx_auto()
        .px(size::PAGE_MARGIN)
        .pt(space::S5)
        .pb(space::S16 + space::S8)
        .flex()
        .flex_col()
        .gap(space::S5)
        .child(back)
        .child(
            div()
                .max_w(px(INTRO_MAX_WIDTH))
                .flex()
                .flex_col()
                .gap(space::S2)
                .child(
                    exposed("programs-title", title)
                        .role(Role::Heading)
                        .text_size(type_size::TITLE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(relative(1.2))
                        .text_color(colors.text_primary),
                )
                .child(
                    exposed("programs-intro", intro)
                        .text_size(type_size::BODY)
                        .line_height(relative(1.5))
                        .text_color(colors.text_secondary),
                ),
        )
        .child(list)
}

/// Une ligne de 72 px : le pavé « ? », puis ce que l'appelant y met.
fn program_row(colors: &Colors) -> Div {
    div()
        .h(size::ROW_PROGRAM)
        .flex()
        .items_center()
        .gap(space::S4)
        .border_t_1()
        .border_color(colors.border_subtle)
        .child(program_icon(colors))
}

/// Le pavé de 40 px qui tient lieu de jaquette : un programme n'en a pas.
fn program_icon(colors: &Colors) -> Div {
    div()
        .flex_none()
        .size(px(ICON_BOX))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::MD)
        .bg(colors.bg_raised)
        .border_1()
        .border_color(colors.border_subtle)
        .child(Icon::Help.element(px(18.), colors.text_secondary))
}

fn name_style(colors: &Colors) -> NameStyle {
    NameStyle {
        size: type_size::LEAD,
        weight: FontWeight::MEDIUM,
        color: colors.text_primary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    }
}
