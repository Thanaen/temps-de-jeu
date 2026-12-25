//! Écran « Programmes non reconnus » (T064, FR-021) : ce que l'agent a vu
//! tourner sans savoir si c'est un jeu. Rien n'y compte dans les
//! statistiques tant que l'utilisateur n'a pas tranché, un programme à la
//! fois.
//!
//! « C'est un jeu » et « Ce n'est pas un jeu » s'appliquent tout de suite,
//! sans fenêtre de confirmation : la ligne part au clic et le focus passe à
//! la ligne suivante, ou à la précédente si c'était la dernière. Seul
//! « Ce n'est pas un jeu » se défait (contracts/ipc.md : `mark_game` ne
//! rend pas de jeton) ; son message propose « Annuler », ou « Tout
//! annuler » quand plusieurs écarts sont dans le délai, et dit alors tout
//! ce qu'il défait.
//!
//! Une fois les réponses arrivées, l'écran reprend ce que dit la base, et
//! son message aussi ([`Teller`]) : une décision qui n'a pas été écrite
//! ramène sa ligne et le dit, une annulation dit ce qui est resté écarté,
//! et un message qui ne dit plus vrai se retire. Tant que des écarts se
//! défont encore, leur message reste ([`UndoOffer`]) : ce que l'écran a d'autre
//! à dire attend qu'il s'en aille, chaque échec à son tour, et ne se montre
//! que s'il est encore vrai. Un écart dont le jeton échoit n'est plus
//! proposé, même message en pause.

#[cfg(test)]
mod tests;

use gpui::{
    App, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, IntoElement, Render,
    Styled as _, Window,
};
use jiff::civil::Date;
use tdj_core::model::{ProgramId, ProgramState};
use tdj_core::protocol::{NotGameTarget, Outcome, UiMessage};
use tdj_store::UnrecognizedProgram;

use super::rows::Named;
use super::{page, program_row, row_button};
use crate::appearance::Appearance;
use crate::clock::Clock;
use crate::commands::{Commands, log};
use crate::data::Database;
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::link::back_link;
use crate::message::{MessageArea, MessageEvent, Notice, Subject};
use crate::screens::rows::Rows;
use crate::screens::teller::{self, Teller};
use crate::screens::undo_offer::{UndoOffer, UndoScreen, Undoable};
use crate::scroll::ScrollArea;
use crate::tab::{Screen, Tab};
use crate::text::notice;
use crate::theme::Colors;

/// Ce que l'utilisateur décide d'un programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Decision {
    Game,
    NotGame,
}

impl Decision {
    /// Dans l'ordre des boutons de la ligne.
    const ALL: [Decision; 2] = [Decision::Game, Decision::NotGame];

    fn id(self) -> &'static str {
        match self {
            Decision::Game => "program-game",
            Decision::NotGame => "program-not-game",
        }
    }

    fn label(self, i18n: &I18n) -> String {
        i18n.text(match self {
            Decision::Game => Text::ProgramIsGame,
            Decision::NotGame => Text::ProgramNotGame,
        })
    }

    /// Le libellé lu : le bouton et le programme qu'il décide.
    fn aria(self, name: &str, i18n: &I18n) -> String {
        i18n.template(match self {
            Decision::Game => Template::ProgramIsGameAria { name },
            Decision::NotGame => Template::ProgramNotGameAria { name },
        })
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

/// Les deux boutons d'une ligne.
struct RowButtons {
    game: FocusHandle,
    not_game: FocusHandle,
}

impl RowButtons {
    fn new(cx: &Context<Unrecognized>) -> RowButtons {
        RowButtons {
            game: cx.focus_handle().tab_stop(true),
            not_game: cx.focus_handle().tab_stop(true),
        }
    }

    fn get(&self, decision: Decision) -> &FocusHandle {
        match decision {
            Decision::Game => &self.game,
            Decision::NotGame => &self.not_game,
        }
    }

    fn focused(&self, window: &Window) -> bool {
        self.game.is_focused(window) || self.not_game.is_focused(window)
    }
}

/// Où est le focus quand une annulation a répondu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    /// Nulle part, ou sur le bouton d'un message parti : il revient à la
    /// liste.
    Lost,
    /// Sur le lien de retour ou une ligne, où un retrait l'a amené : il va
    /// à la ligne rendue, s'il y en a une.
    InList,
    /// Ailleurs, ou l'écran est caché : il y reste.
    Elsewhere,
}

/// Un écart que l'agent peut défaire jusqu'à `until`, en millisecondes
/// UTC : chaque jeton a sa propre échéance, huit secondes après son écart.
pub(crate) struct Dismissal {
    program: Named,
    token: String,
    until: i64,
}

impl Undoable for Dismissal {
    fn until(&self) -> i64 {
        self.until
    }

    fn reverse(&self) -> UiMessage {
        UiMessage::Undo {
            request_id: 1,
            undo_token: self.token.clone(),
        }
    }

    fn offer_text(all: &[Dismissal], i18n: &I18n) -> String {
        match all {
            [one] => i18n.template(Template::ProgramDismissed {
                name: &one.program.name,
            }),
            all => i18n.count(Counted::ProgramsDismissed, all.len() as u64),
        }
    }
}

/// Un message sans bouton : ce que la base dit de programmes décidés.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
    /// C'est un jeu, à la demande de l'utilisateur ou plus tôt.
    Game(Named),
    /// Écarté, sans jeton pour le défaire.
    Dismissed(Named),
    /// La décision n'a pas été écrite : il est resté dans la liste.
    Refused(Named),
    /// Défaits à la demande, ils sont restés écartés.
    StillDismissed(Vec<Named>),
}

impl teller::Told for Told {
    type Key = ProgramId;

    fn still_true(&self, listed: &dyn Fn(ProgramId) -> Option<bool>) -> Option<Told> {
        match self {
            Told::Game(program) | Told::Dismissed(program) => {
                (listed(program.id) == Some(false)).then(|| self.clone())
            }
            Told::Refused(program) => (listed(program.id) == Some(true)).then(|| self.clone()),
            Told::StillDismissed(programs) => {
                let left: Vec<Named> = programs
                    .iter()
                    .filter(|program| listed(program.id) == Some(false))
                    .cloned()
                    .collect();
                (!left.is_empty()).then_some(Told::StillDismissed(left))
            }
        }
    }

    fn failure(&self) -> bool {
        matches!(self, Told::Refused(_) | Told::StillDismissed(_))
    }

    fn text(&self, i18n: &I18n) -> String {
        match self {
            Told::Game(program) => i18n.template(Template::ProgramMarkedGame {
                name: &program.name,
            }),
            Told::Dismissed(program) => i18n.template(Template::ProgramDismissed {
                name: &program.name,
            }),
            Told::Refused(program) => i18n.template(Template::ProgramRefused {
                name: &program.name,
            }),
            Told::StillDismissed(programs) => match programs.as_slice() {
                [program] => i18n.template(Template::ProgramStillDismissed {
                    name: &program.name,
                }),
                all => i18n.count(Counted::ProgramsStillDismissed, all.len() as u64),
            },
        }
    }
}

pub struct Unrecognized {
    scroll: ScrollArea,
    back_focus: FocusHandle,
    /// Le message, que la coquille affiche, et son bouton.
    message: Entity<MessageArea>,
    /// L'écran est celui que montre la coquille.
    on_screen: bool,
    data_version: u64,
    rows: Rows<UnrecognizedProgram, RowButtons>,
    /// Le message qui défait, tant qu'il est affiché.
    offer: UndoOffer<Dismissal>,
    teller: Teller<Told>,
}

/// Le lien « Jeux » : la coquille ouvre l'onglet.
impl EventEmitter<Screen> for Unrecognized {}

/// Les messages de l'écran, que la coquille affiche.
impl EventEmitter<Notice> for Unrecognized {}

impl Unrecognized {
    pub fn new(
        feed: Entity<Feed>,
        message: Entity<MessageArea>,
        cx: &mut Context<Unrecognized>,
    ) -> Unrecognized {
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
            message,
            on_screen: false,
            data_version: feed.read(cx).data_version(),
            rows: Rows::new(),
            offer: UndoOffer::new(),
            teller: Teller::new(Subject::Programs),
        };
        screen.reload(cx);
        screen
    }

    /// À l'ouverture : en haut, la liste telle que la base la dit.
    pub fn enter(&mut self, cx: &mut Context<Unrecognized>) {
        self.on_screen = true;
        self.scroll.scroll_to_top();
        self.reload(cx);
    }

    /// Un autre écran s'ouvre : le focus n'est plus à prendre ici.
    pub fn leave(&mut self) {
        self.on_screen = false;
    }

    /// Le message de l'écran est parti, défait ou de lui-même.
    pub fn message_event(
        &mut self,
        event: MessageEvent,
        window: &mut Window,
        cx: &mut Context<Unrecognized>,
    ) {
        if let MessageEvent::Undo(_) = event {
            self.undo_offered(window, cx, Unrecognized::undone);
        }
        self.offer.clear();
        if let MessageEvent::Superseded(_) = event {
            self.teller.forget();
        } else {
            self.teller.ended(&|id| self.rows.listing(id), cx);
        }
    }

    /// Les noms des lignes affichées, dans l'ordre.
    #[cfg(test)]
    pub fn shown_for_test(&self) -> Vec<String> {
        self.rows.visible().map(|p| p.name.clone()).collect()
    }

    /// Le bouton d'une décision sur une ligne affichée.
    #[cfg(test)]
    pub(super) fn button_for_test(&self, name: &str, decision: Decision) -> Option<FocusHandle> {
        let program = self.rows.visible().find(|p| p.name == name)?;
        self.rows
            .buttons(program.id)
            .map(|buttons| buttons.get(decision).clone())
    }

    /// Le lien de retour, qui prend le focus à l'ouverture.
    pub fn back_focus(&self) -> &FocusHandle {
        &self.back_focus
    }

    /// Relit la liste et rend vrai si la lecture a réussi ; une base absente
    /// ou illisible laisse ce qu'on avait, sans rien en conclure.
    fn reload(&mut self, cx: &mut Context<Unrecognized>) -> bool {
        let Some(programs) = cx
            .global::<Database>()
            .read(|store| store.unrecognized_programs())
        else {
            return false;
        };
        self.rows.set(programs, || RowButtons::new(cx));
        self.teller.refresh(&|id| self.rows.listing(id), cx);
        cx.notify();
        true
    }

    /// Le bouton `decision` de la ligne `row`, ou le lien de retour sans
    /// ligne.
    fn focus_row_or_back(
        &self,
        row: Option<ProgramId>,
        decision: Decision,
        window: &mut Window,
        cx: &mut Context<Unrecognized>,
    ) {
        let focus = row
            .and_then(|row| self.rows.buttons(row))
            .map_or(&self.back_focus, |buttons| buttons.get(decision));
        window.focus(focus, cx);
    }

    fn decide(
        &mut self,
        program: ProgramId,
        decision: Decision,
        window: &mut Window,
        cx: &mut Context<Unrecognized>,
    ) {
        let Some((named, next)) = self
            .rows
            .take(program)
            .map(|taken| (Named::of(taken.row), taken.next))
        else {
            return;
        };
        // Le focus suit la liste ; la liste vidée, il va au lien de retour.
        self.focus_row_or_back(next, decision, window, cx);
        cx.notify();
        let sent = cx.global::<Commands>().send(decision.message(program), cx);
        cx.spawn(async move |screen, cx| {
            let outcome = sent.await;
            let _ = screen.update(cx, |screen, cx| {
                screen.answered(named, decision, outcome, cx);
            });
        })
        .detach();
    }

    fn answered(
        &mut self,
        program: Named,
        decision: Decision,
        outcome: Result<Outcome, String>,
        cx: &mut Context<Unrecognized>,
    ) {
        self.rows.answered(program.id);
        let listed = self.reload(cx).then(|| self.rows.listed(program.id));
        log(&format!("décision sur {}", program.name), &outcome);
        match (outcome, listed) {
            // Toujours dans la liste : la décision n'a pas été écrite, quoi
            // qu'ait répondu l'agent.
            (_, Some(true)) => self.teller.tell(Told::Refused(program), cx),
            (Ok(Outcome::Done { undo: Some(undo) }), _) if decision == Decision::NotGame => {
                self.offer_undo(
                    Dismissal {
                        program,
                        token: undo.token,
                        until: undo.until,
                    },
                    cx,
                );
            }
            (Ok(Outcome::Done { .. }), _) => {
                let told = match decision {
                    Decision::Game => Told::Game(program),
                    Decision::NotGame => Told::Dismissed(program),
                };
                self.teller.tell(told, cx);
            }
            // Refusée ou sans réponse, et pourtant partie : une décision
            // plus ancienne a été écrite entre-temps. La base dit laquelle.
            (_, Some(false)) => {
                if let Some(told) = settled(program, cx) {
                    self.teller.tell(told, cx);
                }
            }
            // La base illisible : rien à conclure.
            (_, None) => {}
        }
    }

    /// Les réponses arrivées, ce que dit la base : ce qui est revenu, ce
    /// qui est resté écarté. Une réponse manquée a pu aboutir quand même.
    fn undone(
        &mut self,
        undone: Vec<Dismissal>,
        window: &mut Window,
        cx: &mut Context<Unrecognized>,
    ) {
        let programs = undone.into_iter().map(|undo| undo.program);
        let focus = self.focus(window, cx);
        if !self.reload(cx) {
            if focus == Focus::Lost {
                self.focus_row_or_back(None, Decision::NotGame, window, cx);
            }
            return;
        }
        let (back, still): (Vec<Named>, Vec<Named>) =
            programs.partition(|program| self.rows.listed(program.id));
        if !still.is_empty() {
            self.teller.tell(Told::StillDismissed(still), cx);
        }
        let first_back = self
            .rows
            .visible()
            .find(|shown| back.iter().any(|program| program.id == shown.id))
            .map(|shown| shown.id);
        let take = match focus {
            Focus::Lost => true,
            Focus::InList => first_back.is_some(),
            Focus::Elsewhere => false,
        };
        if take {
            self.focus_row_or_back(first_back, Decision::NotGame, window, cx);
        }
    }

    /// Où est le focus, pour savoir s'il revient à la liste. Rien n'est à
    /// prendre quand l'écran est caché. Sur le bouton d'un message parti, il
    /// est perdu ; un autre écran peut avoir proposé « Annuler » depuis, et le
    /// focus y reste.
    fn focus(&self, window: &Window, cx: &App) -> Focus {
        if !self.on_screen {
            return Focus::Elsewhere;
        }
        let message = self.message.read(cx);
        match window.focused(cx) {
            None => Focus::Lost,
            Some(focus) if focus == *message.button_focus() && !message.shows_button() => {
                Focus::Lost
            }
            Some(focus)
                if focus == self.back_focus
                    || self
                        .rows
                        .all_buttons()
                        .any(|buttons| buttons.focused(window)) =>
            {
                Focus::InList
            }
            Some(_) => Focus::Elsewhere,
        }
    }

    fn row(
        &self,
        program: &UnrecognizedProgram,
        today: Date,
        colors: &Colors,
        cx: &Context<Unrecognized>,
    ) -> Div {
        let id = program.id;
        let key = id.0 as u64;
        let i18n = cx.global::<I18n>();
        let details = vec![
            i18n.template(Template::ProgramObserved {
                duration: &i18n.duration(program.observed),
            }),
            i18n.program_seen(program.sightings, program.first_seen, today),
        ];
        let buttons = self.rows.buttons(id).expect("chaque ligne a ses boutons");
        let actions = Decision::ALL.map(|decision| {
            row_button(
                (decision.id(), key),
                decision.label(i18n),
                decision.aria(&program.name, i18n),
                buttons.get(decision),
                colors,
                cx.listener(move |screen, _: &ClickEvent, window, cx| {
                    screen.decide(id, decision, window, cx);
                }),
            )
        });
        program_row(key, &program.name, Some(details), actions, colors).border_t_1()
    }
}

/// Ce que la base a retenu d'un programme sorti de la liste.
fn settled(program: Named, cx: &Context<Unrecognized>) -> Option<Told> {
    let state = cx
        .global::<Database>()
        .read(|store| store.program_state(program.id))
        .flatten()?;
    match state {
        ProgramState::Game => Some(Told::Game(program)),
        ProgramState::Dismissed => Some(Told::Dismissed(program)),
        ProgramState::Unrecognized => None,
    }
}

impl UndoScreen for Unrecognized {
    type Undoable = Dismissal;

    /// La liste relue après toutes les réponses dit ce qui est revenu.
    type Settled = Dismissal;

    const SUBJECT: Subject = Subject::Programs;

    fn undo_offer(&mut self) -> &mut UndoOffer<Dismissal> {
        &mut self.offer
    }

    fn settle(&mut self, undo: Dismissal, _: &mut Context<Unrecognized>) -> Dismissal {
        undo
    }

    fn offer_shown(&mut self) {
        self.teller.hold();
    }

    fn offer_ended(&mut self, cx: &mut Context<Unrecognized>) {
        self.teller.ended(&|id| self.rows.listing(id), cx);
    }
}

impl Render for Unrecognized {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Unrecognized>) -> impl IntoElement {
        // « Annuler » avait le focus et le message est parti : GPUI laisserait
        // le focus sur un bouton qui n'est plus dessiné, et Tab repartirait
        // du haut de la fenêtre. Il revient à la première ligne. Le bouton
        // d'un message encore affiché, même d'un autre écran, garde le focus.
        let message = self.message.read(cx);
        if self.on_screen && message.button_focus().is_focused(window) && !message.shows_button() {
            let first = self.rows.visible().next().map(|program| program.id);
            self.focus_row_or_back(first, Decision::NotGame, window, cx);
        }
        let colors = Appearance::colors(cx);
        let today = cx.global::<Clock>().now().date();
        let rows: Vec<Div> = self
            .rows
            .visible()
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
