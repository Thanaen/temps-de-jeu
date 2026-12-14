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
//! son message aussi ([`Said`]) : une décision qui n'a pas été écrite ramène
//! sa ligne et le dit, une annulation dit ce qui est resté écarté, et un
//! message qui ne dit plus vrai se retire. Tant que des écarts se défont
//! encore, leur message reste : ce que l'écran a d'autre à dire attend
//! qu'il s'en aille, chaque échec à son tour, et ne se montre que s'il est
//! encore vrai. Un écart dont le jeton échoit n'est plus proposé, même
//! message en pause.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    App, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, IntoElement, Render,
    SharedString, StatefulInteractiveElement as _, Task, Window,
};
use jiff::civil::Date;
use tdj_core::model::{ProgramId, ProgramState};
use tdj_core::protocol::{NotGameTarget, Outcome, UiMessage};
use tdj_store::UnrecognizedProgram;

use super::{page, program_row};
use crate::appearance::Appearance;
use crate::button::secondary_button;
use crate::clock::Clock;
use crate::commands::Commands;
use crate::data::Database;
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::link::back_link;
use crate::message::{MessageEvent, Notice, Subject, UndoScope};
use crate::name::middle_cut;
use crate::scroll::ScrollArea;
use crate::tab::{Screen, Tab};
use crate::text::notice;
use crate::theme::Colors;

/// Ce que l'utilisateur décide d'un programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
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
#[derive(Clone)]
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

/// Un programme tel que les messages le nomment : coupé au milieu.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Named {
    id: ProgramId,
    name: String,
}

impl Named {
    fn of(program: &UnrecognizedProgram) -> Named {
        Named {
            id: program.id,
            name: middle_cut(&program.name),
        }
    }
}

/// Un écart que l'agent peut défaire jusqu'à `until`, en millisecondes
/// UTC : chaque jeton a sa propre échéance, huit secondes après son écart.
struct Undoable {
    program: Named,
    token: String,
    until: i64,
}

/// Ce que dit le message de l'écran, tant qu'il est affiché.
enum Said {
    Nothing,
    /// Les écarts dans le délai, du plus ancien au plus récent ; le message
    /// propose de les défaire. `_expiry` le refait sans le premier jeton
    /// échu, à son échéance.
    Undoable {
        undoable: Vec<Undoable>,
        _expiry: Task<()>,
    },
    Told(Told),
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

impl Told {
    /// Ce qui reste vrai du message quand la liste est celle que dit
    /// `listed` : dans la liste ou non, `None` tant qu'une décision sur le
    /// programme attend sa réponse.
    fn still_true(&self, listed: impl Fn(ProgramId) -> Option<bool>) -> Option<Told> {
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

    /// Ce qui n'a pas été fait comme demandé : une confirmation ne le
    /// remplace pas pendant qu'il attend.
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
    /// Le bouton du message, que la coquille affiche.
    message_button: FocusHandle,
    /// L'écran est celui que montre la coquille.
    on_screen: bool,
    data_version: u64,
    /// Ce que dit la base, à la dernière lecture réussie.
    programs: Vec<UnrecognizedProgram>,
    /// Les boutons de chaque ligne de `programs`.
    buttons: HashMap<ProgramId, RowButtons>,
    /// Décisions envoyées, sans réponse encore : leur ligne est déjà partie.
    deciding: Vec<ProgramId>,
    said: Said,
    /// Ce qui attend la fin du message affiché, dans l'ordre : chaque échec,
    /// ou à défaut la confirmation la plus récente.
    waiting: Vec<Told>,
}

/// Le lien « Jeux » : la coquille ouvre l'onglet.
impl EventEmitter<Screen> for Unrecognized {}

/// Les messages de l'écran, que la coquille affiche.
impl EventEmitter<Notice> for Unrecognized {}

impl Unrecognized {
    pub fn new(
        feed: Entity<Feed>,
        message_button: FocusHandle,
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
            message_button,
            on_screen: false,
            data_version: feed.read(cx).data_version(),
            programs: Vec::new(),
            buttons: HashMap::new(),
            deciding: Vec::new(),
            said: Said::Nothing,
            waiting: Vec::new(),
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
            self.undo_all(window, cx);
        }
        self.next(cx);
    }

    /// Le message est parti : ce qui l'attendait se dit, s'il est encore
    /// vrai ; le reste attend son tour.
    fn next(&mut self, cx: &mut Context<Unrecognized>) {
        self.said = Said::Nothing;
        while !self.waiting.is_empty() {
            let told = self.waiting.remove(0);
            if let Some(told) = told.still_true(|id| self.listing(id)) {
                self.say(told, cx);
                return;
            }
        }
    }

    /// Les noms des lignes affichées, dans l'ordre.
    #[cfg(test)]
    pub fn shown_for_test(&self) -> Vec<String> {
        self.visible().map(|p| p.name.clone()).collect()
    }

    /// Le bouton d'une décision sur une ligne affichée.
    #[cfg(test)]
    fn button_for_test(&self, name: &str, decision: Decision) -> Option<FocusHandle> {
        let program = self.visible().find(|p| p.name == name)?;
        self.buttons
            .get(&program.id)
            .map(|buttons| buttons.get(decision).clone())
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

    fn listed(&self, program: ProgramId) -> bool {
        self.programs.iter().any(|listed| listed.id == program)
    }

    /// Dans la liste ou non, une fois décidé : `None` tant qu'une décision
    /// sur le programme attend sa réponse.
    fn listing(&self, program: ProgramId) -> Option<bool> {
        (!self.deciding.contains(&program)).then(|| self.listed(program))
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
        let previous = std::mem::take(&mut self.buttons);
        self.buttons = programs
            .iter()
            .map(|program| {
                let buttons = previous
                    .get(&program.id)
                    .cloned()
                    .unwrap_or_else(|| RowButtons::new(cx));
                (program.id, buttons)
            })
            .collect();
        self.programs = programs;
        // Le message affiché dit ce qui reste vrai, ou se retire.
        let change = match &self.said {
            Said::Told(told) => {
                let now = told.still_true(|id| self.listing(id));
                (now.as_ref() != Some(told)).then_some(now)
            }
            Said::Nothing | Said::Undoable { .. } => None,
        };
        match change {
            Some(Some(now)) => self.say(now, cx),
            Some(None) => {
                cx.emit(Notice::Withdraw(Subject::Programs));
                self.next(cx);
            }
            None => {}
        }
        cx.notify();
        true
    }

    /// Montre ce que dit `told`, ou le fait attendre derrière le message qui
    /// défait et ce qui attend déjà. Un échec ne se perd pas ; une
    /// confirmation ne passe pas devant un échec.
    fn tell(&mut self, told: Told, cx: &mut Context<Unrecognized>) {
        if !matches!(self.said, Said::Undoable { .. }) && self.waiting.is_empty() {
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

    fn say(&mut self, told: Told, cx: &mut Context<Unrecognized>) {
        let text = told.text(cx.global::<I18n>());
        cx.emit(Notice::show(Subject::Programs, text));
        self.said = Said::Told(told);
    }

    /// Ajoute un écart au message qui défait ; il repart pour 8 secondes.
    fn offer(&mut self, undo: Undoable, cx: &mut Context<Unrecognized>) {
        let mut undoable = match std::mem::replace(&mut self.said, Said::Nothing) {
            Said::Undoable { undoable, .. } => undoable,
            Said::Nothing | Said::Told(_) => Vec::new(),
        };
        undoable.push(undo);
        self.propose(undoable, cx);
    }

    /// Propose de défaire les écarts dont le jeton vaut encore, et se refait
    /// quand le premier échoit, même message en pause. Plus aucun : le
    /// message s'en va, et ce qui l'attendait se dit.
    fn propose(&mut self, mut undoable: Vec<Undoable>, cx: &mut Context<Unrecognized>) {
        let now = cx.global::<Clock>().timestamp().as_millisecond();
        undoable.retain(|undo| now < undo.until);
        let Some(first) = undoable.iter().map(|undo| undo.until).min() else {
            cx.emit(Notice::Withdraw(Subject::Programs));
            self.next(cx);
            return;
        };
        let i18n = cx.global::<I18n>();
        let (text, scope) = match undoable.as_slice() {
            [one] => (
                i18n.template(Template::ProgramDismissed {
                    name: &one.program.name,
                }),
                UndoScope::One,
            ),
            all => (
                i18n.count(Counted::ProgramsDismissed, all.len() as u64),
                UndoScope::All,
            ),
        };
        cx.emit(Notice::with_undo(Subject::Programs, text, scope));
        let left = Duration::from_millis((first - now).unsigned_abs());
        let expiry = cx.spawn(async move |screen, cx| {
            cx.background_executor().timer(left).await;
            let _ = screen.update(cx, |screen, cx| {
                if let Said::Undoable { undoable, .. } = &mut screen.said {
                    let undoable = std::mem::take(undoable);
                    screen.propose(undoable, cx);
                }
            });
        });
        self.said = Said::Undoable {
            undoable,
            _expiry: expiry,
        };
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
            .and_then(|row| self.buttons.get(&row))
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
        // Une ligne déjà partie n'est plus affichée : un second clic ne
        // renvoie rien.
        let shown: Vec<&UnrecognizedProgram> = self.visible().collect();
        let Some(index) = shown.iter().position(|p| p.id == program) else {
            return;
        };
        let named = Named::of(shown[index]);
        // Le focus suit la liste : la ligne suivante, ou la précédente si
        // c'était la dernière ; la liste vidée, le lien de retour.
        let next = shown
            .get(index + 1)
            .or_else(|| index.checked_sub(1).and_then(|before| shown.get(before)))
            .map(|next| next.id);
        self.deciding.push(program);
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
        self.deciding.retain(|id| *id != program.id);
        let listed = self.reload(cx).then(|| self.listed(program.id));
        match &outcome {
            Ok(Outcome::Done { .. }) => {}
            Ok(Outcome::Failed(code)) => eprintln!(
                "temps-de-jeu : décision sur {} refusée par l'agent : {code:?}",
                program.name
            ),
            Err(e) => eprintln!("temps-de-jeu : décision sur {} : {e}", program.name),
        }
        match (outcome, listed) {
            // Toujours dans la liste : la décision n'a pas été écrite, quoi
            // qu'ait répondu l'agent.
            (_, Some(true)) => self.tell(Told::Refused(program), cx),
            (Ok(Outcome::Done { undo: Some(undo) }), _) if decision == Decision::NotGame => {
                self.offer(
                    Undoable {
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
                self.tell(told, cx);
            }
            // Refusée ou sans réponse, et pourtant partie : une décision
            // plus ancienne a été écrite entre-temps. La base dit laquelle.
            (_, Some(false)) => {
                if let Some(told) = settled(program, cx) {
                    self.tell(told, cx);
                }
            }
            // La base illisible : rien à conclure.
            (_, None) => {}
        }
    }

    /// Défait les écarts du message. Un jeton échu ne part pas : l'agent le
    /// refuserait.
    fn undo_all(&mut self, window: &mut Window, cx: &mut Context<Unrecognized>) {
        let undoable = match std::mem::replace(&mut self.said, Said::Nothing) {
            Said::Undoable { undoable, .. } => undoable,
            other => {
                self.said = other;
                return;
            }
        };
        let now = cx.global::<Clock>().timestamp().as_millisecond();
        let commands = cx.global::<Commands>();
        let sent: Vec<_> = undoable
            .iter()
            .filter(|undo| now < undo.until)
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
        let programs: Vec<Named> = undoable.into_iter().map(|undo| undo.program).collect();
        cx.spawn_in(window, async move |screen, cx| {
            for answer in sent {
                match answer.await {
                    Ok(Outcome::Done { .. }) => {}
                    Ok(Outcome::Failed(code)) => {
                        eprintln!("temps-de-jeu : annulation refusée par l'agent : {code:?}");
                    }
                    Err(e) => eprintln!("temps-de-jeu : annulation : {e}"),
                }
            }
            let _ = screen.update_in(cx, |screen, window, cx| {
                screen.undone(programs, window, cx);
            });
        })
        .detach();
    }

    /// Les réponses arrivées, ce que dit la base : ce qui est revenu, ce
    /// qui est resté écarté. Une réponse manquée a pu aboutir quand même.
    fn undone(
        &mut self,
        programs: Vec<Named>,
        window: &mut Window,
        cx: &mut Context<Unrecognized>,
    ) {
        let focus = self.focus(window, cx);
        if !self.reload(cx) {
            if focus == Focus::Lost {
                self.focus_row_or_back(None, Decision::NotGame, window, cx);
            }
            return;
        }
        let (back, still): (Vec<Named>, Vec<Named>) = programs
            .into_iter()
            .partition(|program| self.listed(program.id));
        if !still.is_empty() {
            self.tell(Told::StillDismissed(still), cx);
        }
        let first_back = self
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
    /// prendre quand l'écran est caché, ni sur un « Annuler » encore
    /// proposé.
    fn focus(&self, window: &Window, cx: &App) -> Focus {
        if !self.on_screen {
            return Focus::Elsewhere;
        }
        match window.focused(cx) {
            None => Focus::Lost,
            Some(focus) if focus == self.message_button => match self.said {
                Said::Undoable { .. } => Focus::Elsewhere,
                Said::Nothing | Said::Told(_) => Focus::Lost,
            },
            Some(focus)
                if focus == self.back_focus
                    || self.buttons.values().any(|buttons| buttons.focused(window)) =>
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
        let mut details = vec![i18n.template(Template::ProgramObserved {
            duration: &i18n.duration(program.observed),
        })];
        if let Some(first) = program.first_seen {
            details.push(i18n.program_seen(program.sightings, first, today));
        }
        let buttons = &self.buttons[&id];
        let actions = Decision::ALL.map(|decision| {
            secondary_button(
                (decision.id(), key),
                decision.label(i18n),
                buttons.get(decision),
                colors.bg_app,
                colors,
                cx.listener(move |screen, _: &ClickEvent, window, cx| {
                    screen.decide(id, decision, window, cx);
                }),
            )
            .aria_label(SharedString::from(decision.aria(&program.name, i18n)))
        });
        program_row(key, &program.name, Some(details), actions, colors)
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

impl Render for Unrecognized {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Unrecognized>) -> impl IntoElement {
        // « Annuler » avait le focus et le message est parti sans réponse
        // à attendre (délai échu, ou remplacé) : GPUI laisserait le focus
        // sur un bouton qui n'est plus dessiné, et Tab repartirait du haut
        // de la fenêtre. Il revient à la première ligne.
        if self.on_screen
            && self.message_button.is_focused(window)
            && matches!(self.said, Said::Nothing | Said::Told(_))
        {
            let first = self.visible().next().map(|program| program.id);
            self.focus_row_or_back(first, Decision::NotGame, window, cx);
        }
        let colors = Appearance::colors(cx);
        let today = cx.global::<Clock>().now().date();
        let rows: Vec<Div> = self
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
