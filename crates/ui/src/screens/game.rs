//! Fiche d'un jeu (T054, FR-011) : son temps de jeu, ses sessions, sa
//! session moyenne, le temps où il est resté ouvert et celui d'avant le
//! suivi, puis son évolution par semaine ou par jour et la liste de ses
//! sessions.
//!
//! On y arrive depuis l'onglet Jeux, qui reste l'onglet actif ; le lien
//! « Jeux » y ramène, la recherche intacte. La fiche est relue à
//! `data_changed` ; le temps de la session en cours avance avec l'état en
//! direct, sans requête ([`SheetView`]). « Aujourd'hui » et la semaine en
//! cours changent à minuit : l'écran se réveille chaque minute et se
//! redessine quand le jour a changé.
//!
//! Le crayon et le « … » de l'en-tête, à place fixe à droite du nom qui
//! passe à la ligne sans les recouvrir, renomment le jeu et ouvrent son
//! menu Corriger ; chaque session close a son « … », qui la supprime
//! ([`correct`]).

mod correct;
mod friends;
mod menus;
mod merge;
mod model;
mod rename;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window, div, px, relative,
};
use jiff::civil::Date;
use tdj_core::model::{GameId, SessionId};
use tdj_store::{GameDetail, GameSession};

use crate::appearance::Appearance;
use crate::button::{Look, icon_button};
use crate::chart::{Chart, Period, bar_chart};
use crate::clock::{Clock, until_next_minute};
use crate::cover::Covers;
use crate::duration::{DurationStyle, approximate, baseline_offset, duration, numeral};
use crate::env::Env;
use crate::feed::Feed;
use crate::friends::{hours_with_friends, spoken_with_friends};
use crate::i18n::{Counted, I18n, Template, Text};
use crate::icon::Icon;
use crate::link::{back_link, expander};
use crate::menu::{MenuFocus, under_button};
use crate::message::{MessageArea, Notice, Subject};
use crate::screens::rows::{Row, Rows};
use crate::screens::teller::Teller;
use crate::screens::undo_offer::UndoOffer;
use crate::scroll::ScrollArea;
use crate::segmented::{Segment, segmented};
use crate::tab::{Screen, Tab};
use crate::text::{dots, exposed, label, notice};
use crate::theme::{Colors, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

use correct::{Reread, Reversible, Told};
use menus::{Floating, MenuAnchor};
use model::{
    Expand, SESSION_PAGE, SHOWN_SESSIONS, SheetView, day_columns, expand, meta, session_day,
    session_day_spoken, week_columns,
};

/// Le regroupement du graphique de la fiche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grouping {
    Days,
    Weeks,
}

/// Côté du visuel du jeu : la plus grande jaquette affichée.
const COVER: f32 = 96.;
// L'agent enregistre les jaquettes au double de cette largeur, pas plus.
const _: () = assert!(COVER as u32 * 2 <= tdj_store::COVER_SAVED_WIDTH);

/// Place du bouton « … » d'une session, réservée (DESIGN.md, règle 1).
const MORE_WIDTH: gpui::Pixels = px(32.);
/// Interligne du nom (`h1`, 24 px), en pixels entiers : le champ qui le
/// renomme en déborde d'autant de pixels entiers, et rien en dessous ne
/// change d'arrondi quand il prend sa place (rename.rs).
const NAME_LINE: gpui::Pixels = px(31.);

struct Loaded {
    version: u64,
    detail: GameDetail,
}

/// Ce que la fiche attend de l'agent pour le jeu montré ; une autre fiche
/// repart de rien.
#[derive(Default)]
struct Pending {
    /// Le dernier nom envoyé, montré en attendant sa réponse, qui le
    /// reconnaît par son pointeur : un envoi plus ancien peut avoir le même.
    name: Option<Rc<str>>,
    /// Une suppression, un écart ou une fusion du jeu : le menu ne s'ouvre
    /// plus.
    leaving: bool,
}

pub struct GameSheet {
    feed: Entity<Feed>,
    /// Le jeu montré ; `None` quand la fiche est fermée : elle ne relit
    /// plus rien.
    game: Option<GameId>,
    /// L'onglet d'où la fiche a été ouverte : le lien de retour y ramène.
    back: Tab,
    loaded: Option<Loaded>,
    /// Par semaine d'abord : c'est l'évolution dans le temps que la fiche
    /// raconte (FR-011).
    period: Grouping,
    /// Sessions montrées : 5, puis par pages de 50.
    shown: usize,
    scroll: ScrollArea,
    back_focus: FocusHandle,
    group_focus: [FocusHandle; 2],
    expander_focus: FocusHandle,
    /// La liste des amis est dépliée.
    friends_open: bool,
    friends_focus: FocusHandle,
    /// Le jour du dernier dessin.
    today: Date,
    _minute: Task<()>,
    /// Le crayon et le « … » de l'en-tête.
    rename_focus: FocusHandle,
    more_focus: FocusHandle,
    /// Les sessions closes montrées, chacune avec son « … » ; une session
    /// dont la suppression attend sa réponse est déjà partie.
    sessions: Rows<GameSession, FocusHandle>,
    /// Les entrées du menu ouvert, et le bouton qui l'a ouvert.
    menu_focus: MenuFocus,
    /// Le message, que la coquille affiche, et son bouton.
    message: WeakEntity<MessageArea>,
    message_button: FocusHandle,
    floating: Floating,
    pending: Pending,
    /// Le message qui défait, tant qu'il est affiché.
    offer: UndoOffer<Reversible>,
    /// « Annuler » attend ses réponses : le focus resté sur le bouton du
    /// message ira à ce qui revient.
    undoing: bool,
    teller: Teller<Told>,
}

/// Le lien « Jeux », ou un jeu disparu : la coquille ouvre l'écran dit.
impl EventEmitter<Screen> for GameSheet {}

/// Les messages des corrections, que la coquille affiche.
impl EventEmitter<Notice> for GameSheet {}

impl GameSheet {
    pub fn new(
        feed: Entity<Feed>,
        message: &Entity<MessageArea>,
        cx: &mut Context<GameSheet>,
    ) -> GameSheet {
        let message_button = message.read(cx).button_focus().clone();
        cx.observe(&feed, |sheet, _, cx| {
            if sheet.game.is_some() {
                sheet.refresh(cx);
                cx.notify();
            }
        })
        .detach();
        GameSheet {
            feed,
            game: None,
            back: Tab::Games,
            loaded: None,
            period: Grouping::Weeks,
            shown: SHOWN_SESSIONS,
            scroll: ScrollArea::new("screen-game"),
            back_focus: cx.focus_handle().tab_stop(true),
            group_focus: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
            expander_focus: cx.focus_handle().tab_stop(true),
            friends_open: false,
            friends_focus: cx.focus_handle().tab_stop(true),
            today: cx.global::<Clock>().now().date(),
            _minute: cx.spawn(async move |sheet, cx| {
                loop {
                    let wait = cx.update(|cx| until_next_minute(cx.global::<Clock>().now()));
                    cx.background_executor().timer(wait).await;
                    let alive = sheet.update(cx, |sheet, cx| {
                        if sheet.game.is_some() && cx.global::<Clock>().now().date() != sheet.today
                        {
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }),
            rename_focus: cx.focus_handle().tab_stop(true),
            more_focus: cx.focus_handle().tab_stop(true),
            sessions: Rows::new(),
            menu_focus: MenuFocus::new(),
            message: message.downgrade(),
            message_button,
            floating: Floating::None,
            pending: Pending::default(),
            offer: UndoOffer::new(),
            undoing: false,
            teller: Teller::new(Subject::Game),
        }
    }

    /// Ouvre la fiche de `game`, en haut, par semaine, les listes repliées.
    pub fn show(&mut self, game: GameId, back: Tab, cx: &mut Context<GameSheet>) {
        self.loaded = None;
        self.floating = Floating::None;
        self.pending = Pending::default();
        self.sync_sessions(cx);
        self.back = back;
        self.period = Grouping::Weeks;
        self.shown = SHOWN_SESSIONS;
        self.friends_open = false;
        self.game = Some(game);
        self.scroll.scroll_to_top();
        self.refresh(cx);
    }

    /// La fiche n'est plus à l'écran : elle cesse de suivre la base, et ce
    /// qui flottait se ferme.
    pub fn close(&mut self) {
        self.game = None;
        self.floating = Floating::None;
    }

    /// Le lien de retour : le premier arrêt de tabulation de la fiche.
    pub fn back_focus(&self) -> &FocusHandle {
        &self.back_focus
    }

    /// Relit la fiche si les données ont changé. Un jeu effacé ou fusionné
    /// pendant qu'on le regarde renvoie à l'onglet d'où la fiche a été
    /// ouverte ; une base absente ou illisible laisse ce qu'on avait.
    fn refresh(&mut self, cx: &mut Context<GameSheet>) {
        let Some(game) = self.game else {
            return;
        };
        let version = self.feed.read(cx).data_version();
        if self
            .loaded
            .as_ref()
            .is_some_and(|l| l.version == version && l.detail.id == game)
        {
            return;
        }
        match self.reread(game, cx) {
            // Une suppression ou une fusion demandée d'ici : sa réponse dit
            // où aller, et quoi en dire.
            Reread::Gone if !self.pending.leaving => {
                self.loaded = None;
                self.sync_sessions(cx);
                cx.emit(Screen::Tab(self.back));
            }
            Reread::Shown(_) | Reread::Gone | Reread::Unreadable => {}
        }
    }

    /// La fiche lue devient `detail`.
    fn adopt(&mut self, detail: GameDetail, cx: &mut Context<GameSheet>) {
        let version = self.feed.read(cx).data_version();
        self.loaded = Some(Loaded { version, detail });
        self.sync_sessions(cx);
        cx.notify();
    }

    /// Les sessions à « … » suivent la fiche lue et ce qu'elle montre : les
    /// sessions closes parmi les `shown` premières.
    fn sync_sessions(&mut self, cx: &mut Context<GameSheet>) {
        let closed = self
            .detail()
            .map(|detail| {
                let shown = self.shown.min(detail.sessions.len());
                detail.sessions[..shown]
                    .iter()
                    .filter(|session| !session.is_open)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        self.sessions
            .set(closed, || cx.focus_handle().tab_stop(true));
        self.close_gone_popup();
    }

    /// Le visuel, le nom (ou son champ), ses boutons et le menu ouvert de
    /// l'en-tête, puis les valeurs.
    fn header(
        &self,
        view: &SheetView<'_>,
        name: AnyElement,
        popup: Option<AnyElement>,
        degraded: bool,
        colors: &Colors,
        cx: &Context<GameSheet>,
    ) -> Div {
        let i18n = cx.global::<I18n>();
        let detail = view.detail;
        let title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S1)
            .child(name)
            .child(
                dots("game-meta", meta(view, self.today, i18n), colors)
                    .debug_selector(|| "game-meta".to_owned()),
            );
        let shown_name = self.pending.name.as_deref().unwrap_or(&detail.name);
        let pencil = icon_button(
            "game-rename",
            Look::Ghost,
            Icon::Pencil,
            i18n.text(Text::GameRename),
            &self.rename_focus,
        )
        .aria(i18n.template(Template::GameRenameAria { name: shown_name }))
        .on_click(cx.listener(|sheet, event: &ClickEvent, window, cx| {
            if event.click_count() == 1 {
                sheet.start_rename(window, cx);
            }
        }))
        .element(colors);
        let more = icon_button(
            "game-more",
            Look::Secondary,
            Icon::More,
            i18n.text(Text::GameCorrect),
            &self.more_focus,
        )
        .aria(i18n.template(Template::GameCorrectAria { name: shown_name }))
        .open(
            self.floating
                .popup()
                .is_some_and(|popup| popup.anchor() == MenuAnchor::Header),
        )
        .on_click(cx.listener(|sheet, event: &ClickEvent, window, cx| {
            if event.click_count() == 1 {
                sheet.toggle_game_menu(window, cx);
            }
        }))
        .element(colors);
        // À place fixe, en haut à droite : le nom peut passer sur deux
        // lignes sans les déplacer ni passer dessous.
        let buttons = div().flex_none().flex().gap(space::S1).child(pencil).child(
            div()
                .relative()
                .flex_none()
                .child(more)
                .children(popup.map(|popup| under_button(size::CONTROL_HEIGHT, popup))),
        );
        // La colonne passe sous le visuel quand elle n'a plus 420 px.
        let column = div()
            .flex_grow(1.)
            .flex_basis(px(420.))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S5)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(space::S4)
                    .child(title)
                    .child(buttons),
            )
            .child(stats(view, i18n, colors, degraded));
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(space::S6)
            .child(
                cx.global::<Covers>()
                    .visual(detail.id, &detail.name, COVER, colors),
            )
            .child(column)
    }

    /// Le nom, ou le champ qui le renomme.
    fn title(&self, detail: &GameDetail, colors: &Colors) -> AnyElement {
        let name = self
            .pending
            .name
            .as_deref()
            .unwrap_or(&detail.name)
            .to_owned();
        exposed("game-name", name)
            .debug_selector(|| "game-name".to_owned())
            .role(Role::Heading)
            .text_size(type_size::H1)
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(NAME_LINE)
            .text_color(colors.text_primary)
            .into_any_element()
    }

    /// La colonne de gauche : le graphique, puis les amis s'il y en a.
    fn left_column(
        &self,
        view: &SheetView<'_>,
        i18n: &I18n,
        colors: &Colors,
        cx: &Context<GameSheet>,
    ) -> Div {
        let toggle = cx.listener(|sheet, _: &ClickEvent, _, cx| {
            sheet.friends_open = !sheet.friends_open;
            cx.notify();
        });
        div()
            .flex_grow(1.2)
            .flex_basis(px(360.))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(self.chart_block(view, i18n, colors, cx))
            .children(friends::block(
                &view.detail.friends,
                self.friends_open,
                &self.friends_focus,
                i18n,
                colors,
                toggle,
            ))
    }

    fn chart_block(
        &self,
        view: &SheetView<'_>,
        i18n: &I18n,
        colors: &Colors,
        cx: &Context<GameSheet>,
    ) -> Div {
        let first_weekday = cx.global::<Env>().first_weekday;
        let (title, columns) = match self.period {
            Grouping::Weeks => (
                Text::GameChartWeeks,
                week_columns(view, self.today, first_weekday, i18n),
            ),
            Grouping::Days => (
                Text::GameChartDays,
                day_columns(view, self.today, first_weekday, i18n),
            ),
        };
        let segments = [
            (Grouping::Days, Text::GameGroupDays),
            (Grouping::Weeks, Text::GameGroupWeeks),
        ]
        .into_iter()
        .zip(&self.group_focus)
        .map(|((value, text), focus)| Segment {
            value,
            label: i18n.text(text),
            focus,
        })
        .collect();
        let sheet = cx.entity().downgrade();
        let switch = segmented(
            "game-grouping",
            i18n.text(Text::GameGroupLabel),
            segments,
            self.period,
            colors,
            move |period, _, cx| {
                sheet
                    .update(cx, |sheet, cx| {
                        if sheet.period != period {
                            sheet.period = period;
                            cx.notify();
                        }
                    })
                    .ok();
            },
        );
        let title = i18n.text(title);
        div()
            .flex()
            .flex_col()
            .gap(space::S4)
            .child(title_row(
                label("game-chart-title", title.clone(), colors).into_any_element(),
                Some(switch.into_any_element()),
            ))
            .child(bar_chart(
                &Chart {
                    id: "game-chart",
                    title: title.clone(),
                    period: match self.period {
                        Grouping::Days => Period::Day,
                        Grouping::Weeks => Period::Week,
                    },
                    columns: &columns,
                    bar_max_width: size::CHART_BAR_MAX_WIDTH_HISTORY,
                    select: None,
                },
                i18n,
                colors,
            ))
    }

    fn sessions_block(
        &self,
        view: &SheetView<'_>,
        mut popup: Option<(SessionId, AnyElement)>,
        i18n: &I18n,
        colors: &Colors,
        cx: &Context<GameSheet>,
    ) -> Div {
        let sessions = &view.detail.sessions;
        let shown = self.shown.min(sessions.len());
        let button = expand(sessions.len(), shown);
        let rows: Vec<Stateful<Div>> = sessions[..shown]
            .iter()
            .enumerate()
            .filter(|(_, session)| !self.sessions.waiting(session.id))
            .enumerate()
            .map(|(position, (index, session))| {
                let ongoing = view.is_ongoing(index);
                let row = SessionRow {
                    position,
                    session,
                    active: view.session_active(index),
                    ongoing,
                };
                let (aria, row) = session_row(&row, self.today, i18n, colors);
                let menu = popup
                    .take_if(|(open, _)| *open == session.id)
                    .map(|(_, menu)| menu);
                let more = self.session_more(session, &aria, menu, colors, cx);
                row.child(div().flex_none().w(MORE_WIDTH).children(more))
            })
            .collect();
        let list = div()
            .id("game-sessions")
            .role(Role::List)
            .aria_label(SharedString::from(i18n.text(Text::GameSessions)))
            .flex()
            .flex_col()
            .children(rows);
        div()
            .flex_grow(1.)
            .flex_basis(px(320.))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S4)
            .child(title_row(
                label("game-sessions-title", i18n.text(Text::GameSessions), colors)
                    .into_any_element(),
                None,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(list)
                    .children(button.map(|button| {
                        let text = match button {
                            Expand::All(total) => {
                                i18n.count(Counted::GameAllSessions, total as u64)
                            }
                            Expand::More(more) => {
                                i18n.count(Counted::GameMoreSessions, more as u64)
                            }
                            Expand::Collapse => i18n.text(Text::HomeCollapse),
                        };
                        expander(
                            "game-sessions-expander",
                            text,
                            button == Expand::Collapse,
                            &self.expander_focus,
                            colors,
                            cx.listener(move |sheet, _: &ClickEvent, _, cx| {
                                sheet.shown = match button {
                                    Expand::Collapse => SHOWN_SESSIONS,
                                    _ => sheet.shown + SESSION_PAGE,
                                };
                                sheet.sync_sessions(cx);
                                cx.notify();
                            }),
                        )
                    })),
            )
    }
}

/// Une ligne de titre de bloc : l'étiquette, et un contrôle à droite.
fn title_row(label: AnyElement, control: Option<AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap(space::S4)
        .min_h(size::CONTROL_HEIGHT)
        .child(label)
        .children(control)
}

/// Une valeur de l'en-tête : son étiquette (et son infobulle) au-dessus, la
/// valeur posée sur la ligne de base commune, quelle que soit sa taille.
fn stat(label_el: Stateful<Div>, tip: Option<String>, value: impl IntoElement) -> Div {
    let label_el = match tip {
        Some(tip) => {
            let tip = SharedString::from(tip);
            with_tooltip(label_el, Anchor::start(), move |_, _| Some(tip.clone()))
        }
        None => label_el,
    };
    div()
        .flex()
        .flex_col()
        .gap(space::S2)
        .child(label_el.text_size(type_size::SMALL))
        .child(div().h(type_size::DISPLAY).flex().items_end().child(value))
}

fn stats(view: &SheetView<'_>, i18n: &I18n, colors: &Colors, degraded: bool) -> Div {
    let detail = view.detail;
    let none = detail.sessions.is_empty();
    let h1 = |color| DurationStyle {
        size: type_size::H1,
        optical: false,
        color,
        ..DurationStyle::display(colors)
    };
    // Une valeur de 24 px pose sa ligne de base sur celle d'une valeur de 40 px.
    let lift = baseline_offset(type_size::DISPLAY, type_size::H1);
    let play_tip = i18n.text(if degraded {
        Text::GamePlayTimeTipDegraded
    } else {
        Text::GamePlayTimeTip
    });
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap_x(space::S10)
        .gap_y(space::S5)
        .child(stat(
            label("game-play-time", i18n.text(Text::GamePlayTime), colors),
            Some(play_tip),
            duration(
                "game-play-time-value",
                view.active(),
                &DurationStyle::display(colors),
                i18n,
            ),
        ));
    if !none {
        row = row
            .child(stat(
                label("game-sessions-count", i18n.text(Text::GameSessions), colors),
                None,
                numeral(
                    "game-sessions-value",
                    detail.sessions.len() as u64,
                    &h1(colors.text_primary),
                    i18n,
                )
                .mb(lift),
            ))
            .children(view.average().map(|average| {
                stat(
                    label("game-average", i18n.text(Text::GameAverage), colors),
                    None,
                    duration(
                        "game-average-value",
                        average,
                        &h1(colors.text_primary),
                        i18n,
                    )
                    .mb(lift),
                )
            }))
            .child(stat(
                label("game-open", i18n.text(Text::GameOpen), colors),
                Some(i18n.text(Text::GameOpenTip)),
                duration(
                    "game-open-value",
                    view.launched(),
                    &DurationStyle {
                        unit_color: colors.text_secondary,
                        ..h1(colors.text_secondary)
                    },
                    i18n,
                )
                .mb(lift),
            ));
    }
    row.children(
        detail
            .before_tracking
            .iter()
            .enumerate()
            .map(|(index, prior)| {
                let launcher = prior.launcher.display_name();
                stat(
                    label(
                        ("game-before", index),
                        i18n.template(Template::GameBefore { launcher }),
                        colors,
                    ),
                    Some(i18n.template(Template::GameBeforeTip { launcher })),
                    approximate(
                        ("game-before-value", index),
                        prior.total,
                        &h1(colors.text_secondary),
                        i18n,
                    )
                    .mb(lift),
                )
            }),
    )
}

/// Une session telle que la liste la montre.
struct SessionRow<'a> {
    /// Son rang parmi les lignes affichées : la première n'a pas de filet.
    position: usize,
    session: &'a GameSession,
    active: Duration,
    ongoing: bool,
}

/// Une session : le jour au-dessus, les heures en dessous (la ligne tient à
/// toutes les largeurs), puis la durée ; l'appelant ajoute la place du
/// « … ». Rend aussi la ligne telle qu'elle se lit.
fn session_row(
    row: &SessionRow<'_>,
    today: Date,
    i18n: &I18n,
    colors: &Colors,
) -> (String, Stateful<Div>) {
    let (session, ongoing) = (row.session, row.ongoing);
    let day = session_day(session.started.date(), today, i18n);
    let from = i18n.clock_time(session.started);
    let times = if ongoing {
        format!("{from} – {}", i18n.text(Text::GameOngoing))
    } else {
        format!("{from} – {}", i18n.clock_time(session.ended))
    };
    let spoken_day = session_day_spoken(session.started.date(), today, i18n);
    let spoken = i18n.duration_spoken(row.active);
    let aria = if ongoing {
        i18n.template(Template::SessionAriaOngoing {
            day: &spoken_day,
            from: &from,
            duration: &spoken,
        })
    } else {
        i18n.template(Template::SessionAria {
            day: &spoken_day,
            from: &from,
            to: &i18n.clock_time(session.ended),
            duration: &spoken,
        })
    };
    let aria = spoken_with_friends(aria, session.friends.as_ref(), i18n);
    let hours = div()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .map(|line| {
            if ongoing {
                line.text_color(colors.accent_text)
                    .font_weight(FontWeight::SEMIBOLD)
            } else {
                line.text_color(colors.text_secondary)
            }
        })
        .child(SharedString::from(times));
    let hours = hours_with_friends(
        ("game-session-with", session.id.0 as u64),
        hours,
        session.friends.as_ref(),
        i18n,
        colors,
    );
    let element = div()
        .id(("game-session", session.id.0 as u64))
        .role(Role::ListItem)
        .aria_label(SharedString::from(aria.clone()))
        .h(size::ROW_SESSION_SHEET)
        .flex()
        .items_center()
        .gap(space::S4)
        .when(row.position > 0, |row| {
            row.border_t_1().border_color(colors.border_subtle)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                        .text_color(colors.text_primary)
                        .child(SharedString::from(day)),
                )
                .child(hours),
        )
        .child(duration(
            ("game-session-time", session.id.0 as u64),
            row.active,
            &DurationStyle {
                size: type_size::BODY,
                ..DurationStyle::lead(colors, FontWeight::NORMAL)
            },
            i18n,
        ));
    (aria, element)
}

impl Render for GameSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        self.prepare_focus(window, cx);
        // Avant les textes : le champ et le menu écrivent dans leur état.
        let title = match self.floating.rename() {
            Some(rename) => {
                let label = cx.global::<I18n>().text(Text::GameNameLabel);
                Some(
                    rename
                        .element(label, &colors, window, cx)
                        .into_any_element(),
                )
            }
            None => None,
        };
        let (header_popup, session_popup) = match self.popup_element(&colors, cx) {
            Some((MenuAnchor::Session(session), popup)) => (None, Some((session, popup))),
            Some((MenuAnchor::Header, popup)) => (Some(popup), None),
            None => (None, None),
        };
        let clock = cx.global::<Clock>();
        self.today = clock.now().date();
        let now = self.feed.read(cx).now(Instant::now(), clock);
        let i18n = cx.global::<I18n>();
        let back = back_link(
            "game-back",
            i18n.text(self.back.msg()),
            &self.back_focus,
            &colors,
            cx.listener(|sheet, _: &ClickEvent, _, cx| cx.emit(Screen::Tab(sheet.back))),
        );
        let mut content = div()
            .w_full()
            .max_w(size::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(size::PAGE_MARGIN)
            .pt(space::S5)
            .pb(size::PAGE_MARGIN)
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(back);
        if let Some(loaded) = &self.loaded {
            let live = now.live();
            let view = SheetView::new(&loaded.detail, live);
            let degraded = live.is_some_and(|live| live.degraded);
            let title = title.unwrap_or_else(|| self.title(&loaded.detail, &colors));
            content = content.child(self.header(&view, title, header_popup, degraded, &colors, cx));
            // Sans session, ou la dernière en train de partir.
            let none = view
                .detail
                .sessions
                .iter()
                .all(|s| self.sessions.waiting(s.id));
            content = if none {
                content.child(notice(
                    "game-no-session",
                    i18n.text(Text::GameNoSession),
                    colors.text_secondary,
                ))
            } else {
                content.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x(space::S12)
                        .gap_y(space::S8)
                        .child(self.left_column(&view, i18n, &colors, cx))
                        .child(self.sessions_block(&view, session_popup, i18n, &colors, cx)),
                )
            };
        }
        self.scroll.render(&colors, content)
    }
}

impl Row for GameSession {
    type Key = SessionId;

    fn key(&self) -> SessionId {
        self.id
    }
}
