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
mod merge;
mod model;
mod rename;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::time::Instant;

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
use crate::data::Database;
use crate::duration::{DurationStyle, approximate, baseline_offset, duration, numeral};
use crate::env::Env;
use crate::feed::Feed;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::icon::Icon;
use crate::link::{back_link, expander};
use crate::menu::{Entry, Item, menu, under_button};
use crate::message::MessageArea;
use crate::screens::undo_offer::UndoOffer;
use crate::scroll::ScrollArea;
use crate::segmented::{Segment, segmented};
use crate::tab::{Screen, Tab};
use crate::text::{dots, exposed, label, notice};
use crate::theme::{Colors, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

use correct::{GameErasure, Popup, Reversible, Told};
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

/// Jusqu'à trois jeux absorbés, une entrée « Séparer <jeu> » chacun ; au
/// delà, une seule entrée « Séparer… » ouvre leur liste.
const MENU_SPLIT_INLINE: usize = 3;

struct Loaded {
    version: u64,
    detail: GameDetail,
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
    /// Le jour du dernier dessin.
    today: Date,
    _minute: Task<()>,
    /// Le crayon et le « … » de l'en-tête.
    rename_focus: FocusHandle,
    more_focus: FocusHandle,
    /// Le « … » de chaque session close, gardé d'une lecture à l'autre.
    session_focus: HashMap<SessionId, FocusHandle>,
    /// Les entrées du menu ouvert, dans l'ordre.
    item_focus: Vec<FocusHandle>,
    /// Le message, que la coquille affiche, et son bouton.
    message: WeakEntity<MessageArea>,
    message_button: FocusHandle,
    popup: Option<Popup>,
    renaming: Option<rename::Rename>,
    /// Le nom envoyé à l'agent, montré en attendant sa réponse.
    pending_name: Option<String>,
    /// Sessions dont la suppression attend sa réponse : leur ligne est déjà
    /// partie.
    asked_sessions: Vec<SessionId>,
    /// Une suppression, un écart ou une fusion du jeu attend sa réponse :
    /// le menu ne s'ouvre plus.
    leaving: bool,
    /// Le message qui défait, tant qu'il est affiché.
    offer: UndoOffer<Reversible>,
    /// « Annuler » attend ses réponses : le focus resté sur le bouton du
    /// message ira à ce qui revient.
    undoing: bool,
    teller: crate::screens::teller::Teller<Told>,
}

/// Le lien « Jeux », ou un jeu disparu : la coquille ouvre l'écran dit.
impl EventEmitter<Screen> for GameSheet {}

/// Les messages des corrections, que la coquille affiche.
impl EventEmitter<crate::message::Notice> for GameSheet {}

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
            session_focus: HashMap::new(),
            item_focus: Vec::new(),
            message: message.downgrade(),
            message_button,
            popup: None,
            renaming: None,
            pending_name: None,
            asked_sessions: Vec::new(),
            leaving: false,
            offer: UndoOffer::new(),
            undoing: false,
            teller: crate::screens::teller::Teller::new(crate::message::Subject::Game),
        }
    }

    /// Ouvre la fiche de `game`, en haut, par semaine, la liste repliée.
    pub fn show(&mut self, game: GameId, back: Tab, cx: &mut Context<GameSheet>) {
        self.loaded = None;
        self.popup = None;
        self.renaming = None;
        self.pending_name = None;
        self.leaving = false;
        self.back = back;
        self.period = Grouping::Weeks;
        self.shown = SHOWN_SESSIONS;
        self.game = Some(game);
        self.scroll.scroll_to_top();
        self.refresh(cx);
    }

    /// La fiche n'est plus à l'écran : elle cesse de suivre la base, et ce
    /// qui flottait se ferme.
    pub fn close(&mut self) {
        self.game = None;
        self.popup = None;
        self.renaming = None;
    }

    /// Le lien de retour : le premier arrêt de tabulation de la fiche.
    pub fn back_focus(&self) -> &FocusHandle {
        &self.back_focus
    }

    #[cfg(test)]
    pub(crate) fn detail_for_test(&self) -> Option<&GameDetail> {
        self.loaded.as_ref().map(|l| &l.detail)
    }

    /// Relit la fiche si les données ont changé. Un jeu effacé ou fusionné
    /// pendant qu'on le regarde renvoie à l'onglet Jeux ; une base absente
    /// ou illisible laisse ce qu'on avait.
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
        match cx
            .global::<Database>()
            .read(|store| store.game_detail(game))
        {
            Some(Some(detail)) => {
                self.loaded = Some(Loaded { version, detail });
                cx.notify();
            }
            // Une suppression ou une fusion demandée d'ici : sa réponse dit
            // où aller, et quoi en dire.
            Some(None) if self.leaving => {}
            Some(None) => {
                self.loaded = None;
                cx.emit(Screen::Tab(self.back));
            }
            None => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn header(
        &self,
        view: &SheetView<'_>,
        name: AnyElement,
        popup: Option<AnyElement>,
        i18n: &I18n,
        colors: &Colors,
        covers: &Covers,
        degraded: bool,
        cx: &Context<GameSheet>,
    ) -> Div {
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
        let shown_name = self.pending_name.as_deref().unwrap_or(&detail.name);
        let pencil = icon_button(
            "game-rename",
            Look::Ghost,
            Icon::Pencil,
            i18n.text(Text::GameRename),
            Some(i18n.template(Template::GameRenameAria { name: shown_name })),
            false,
            &self.rename_focus,
            colors,
            Some(cx.listener(|sheet, event: &ClickEvent, window, cx| {
                if event.click_count() == 1 {
                    sheet.start_rename(window, cx);
                }
            })),
        );
        let more = icon_button(
            "game-more",
            Look::Secondary,
            Icon::More,
            i18n.text(Text::GameCorrect),
            Some(i18n.template(Template::GameCorrectAria { name: shown_name })),
            self.popup
                .as_ref()
                .is_some_and(|popup| !matches!(popup, Popup::Session(_))),
            &self.more_focus,
            colors,
            Some(cx.listener(|sheet, event: &ClickEvent, window, cx| {
                if event.click_count() == 1 {
                    sheet.toggle_game_menu(window, cx);
                }
            })),
        );
        // À place fixe, en haut à droite : le nom peut passer sur deux
        // lignes sans les déplacer ni passer dessous.
        let buttons = div().flex_none().flex().gap(space::S1).child(pencil).child(
            div()
                .relative()
                .flex_none()
                .child(more)
                .children(popup.map(|popup| under_button(size::CONTROL_HEIGHT, popup))),
        );
        let mut column = div()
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
        // La colonne passe sous le visuel quand elle n'a plus 420 px.
        let style = column.style();
        style.flex_grow = Some(1.);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(420.).into());
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(space::S6)
            .child(covers.visual(detail.id, &detail.name, COVER, colors))
            .child(column)
    }

    /// Le nom, ou le champ qui le renomme.
    fn title(&self, detail: &GameDetail, colors: &Colors) -> AnyElement {
        let name = self
            .pending_name
            .clone()
            .unwrap_or_else(|| detail.name.clone());
        exposed("game-name", name)
            .debug_selector(|| "game-name".to_owned())
            .role(Role::Heading)
            .text_size(type_size::H1)
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(relative(1.3))
            .text_color(colors.text_primary)
            .into_any_element()
    }

    /// Les sessions montrées, sauf celles dont la suppression attend sa
    /// réponse, avec leur rang dans la fiche.
    fn visible_sessions<'a>(
        &'a self,
        detail: &'a GameDetail,
    ) -> impl Iterator<Item = &'a GameSession> + 'a {
        let shown = self.shown.min(detail.sessions.len());
        detail.sessions[..shown]
            .iter()
            .filter(|session| !self.asked_sessions.contains(&session.id))
    }

    /// Ce qui flotte, et le bouton qui l'a ouvert : celui de l'en-tête, ou le
    /// « … » d'une session.
    fn popup_element(
        &mut self,
        colors: &Colors,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) -> Option<(Option<SessionId>, AnyElement)> {
        let detail = self.loaded.as_ref().map(|loaded| loaded.detail.clone())?;
        // Ce que le menu visait est parti entre-temps : il se ferme.
        let gone = match &self.popup {
            Some(Popup::Session(id)) => !self.visible_sessions(&detail).any(|s| s.id == *id),
            Some(Popup::Split) => detail.absorbed.is_empty(),
            _ => false,
        };
        if gone {
            self.popup = None;
            self.refocus_if_lost(window, cx);
        }
        let sheet = cx.entity().downgrade();
        let close = move |window: &mut Window, cx: &mut gpui::App| {
            let _ = sheet.update(cx, |sheet, cx| sheet.close_popup(window, cx));
        };
        let mut focus = self.item_focus.iter();
        let mut next = || focus.next().expect("assez d'entrées").clone();
        let i18n = cx.global::<I18n>();
        let entries_menu = |entries: Vec<Entry>, label: String| {
            menu("game-menu", label, entries, colors, close).into_any_element()
        };
        match &mut self.popup {
            None => None,
            Some(Popup::Game { others }) => {
                let mut entries = vec![Entry::Item(Item::new(
                    "menu-rename",
                    Icon::Pencil,
                    i18n.text(Text::GameRename),
                    &next(),
                    cx.listener(|sheet, _: &ClickEvent, window, cx| sheet.start_rename(window, cx)),
                ))];
                if *others {
                    entries.push(Entry::Item(Item::new(
                        "menu-merge",
                        Icon::Merge,
                        i18n.text(Text::GameMerge),
                        &next(),
                        cx.listener(|sheet, _: &ClickEvent, window, cx| {
                            sheet.open_merge(window, cx)
                        }),
                    )));
                }
                if detail.absorbed.len() > MENU_SPLIT_INLINE {
                    entries.push(Entry::Item(Item::new(
                        "menu-split-many",
                        Icon::Split,
                        i18n.text(Text::GameSplitMany),
                        &next(),
                        cx.listener(|sheet, _: &ClickEvent, window, cx| {
                            sheet.open_split_list(window, cx);
                        }),
                    )));
                } else {
                    for absorbed in &detail.absorbed {
                        let target = absorbed.clone();
                        entries.push(Entry::Item(
                            Item::new(
                                ("menu-split", absorbed.id.0 as u64),
                                Icon::Split,
                                i18n.template(Template::GameSplit {
                                    name: &absorbed.name,
                                }),
                                &next(),
                                cx.listener(move |sheet, _: &ClickEvent, window, cx| {
                                    sheet.split(target.clone(), window, cx);
                                }),
                            )
                            .name(absorbed.name.clone()),
                        ));
                    }
                }
                if detail.has_programs {
                    entries.push(Entry::Item(
                        Item::new(
                            "menu-not-game",
                            Icon::Ban,
                            i18n.text(Text::ProgramNotGame),
                            &next(),
                            cx.listener(|sheet, _: &ClickEvent, window, cx| {
                                sheet.erase_game(GameErasure::NotGame, window, cx);
                            }),
                        )
                        .tip(i18n.text(Text::GameNotGameTip)),
                    ));
                }
                entries.push(Entry::Separator);
                entries.push(Entry::Item(
                    Item::new(
                        "menu-delete",
                        Icon::Trash,
                        i18n.text(Text::GameDelete),
                        &next(),
                        cx.listener(|sheet, _: &ClickEvent, window, cx| {
                            sheet.erase_game(GameErasure::Delete, window, cx);
                        }),
                    )
                    .danger()
                    .tip(i18n.text(Text::GameDeleteTip)),
                ));
                let label = i18n.template(Template::GameCorrectAria { name: &detail.name });
                Some((None, entries_menu(entries, label)))
            }
            Some(Popup::Split) => {
                let title = i18n.template(Template::GameSplitTitle { name: &detail.name });
                let mut entries = vec![Entry::Title(title.clone())];
                for absorbed in &detail.absorbed {
                    let target = absorbed.clone();
                    entries.push(Entry::Item(Item::new(
                        ("menu-split", absorbed.id.0 as u64),
                        Icon::Split,
                        absorbed.name.clone(),
                        &next(),
                        cx.listener(move |sheet, _: &ClickEvent, window, cx| {
                            sheet.split(target.clone(), window, cx);
                        }),
                    )));
                }
                Some((None, entries_menu(entries, title)))
            }
            Some(Popup::Session(id)) => {
                let session = *id;
                let entries = vec![Entry::Item(
                    Item::new(
                        "menu-delete-session",
                        Icon::Trash,
                        i18n.text(Text::SessionDelete),
                        &next(),
                        cx.listener(move |sheet, _: &ClickEvent, window, cx| {
                            sheet.delete_session(session, window, cx);
                        }),
                    )
                    .danger(),
                )];
                let label = i18n.text(Text::SessionActions);
                Some((Some(session), entries_menu(entries, label)))
            }
            Some(Popup::Merge(merge)) => Some((
                None,
                merge
                    .element(&detail.name, colors, window, cx)
                    .into_any_element(),
            )),
        }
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
        let mut column = div()
            .min_w_0()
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
            ));
        let style = column.style();
        style.flex_grow = Some(1.2);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(360.).into());
        column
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
            .filter(|(_, session)| !self.asked_sessions.contains(&session.id))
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
                // Une session ouverte ne se supprime pas (contracts/ipc.md) :
                // sa place reste vide.
                let more = (!session.is_open)
                    .then(|| self.session_focus.get(&session.id))
                    .flatten()
                    .map(|focus| {
                        let id = session.id;
                        let menu = popup
                            .take_if(|(open, _)| *open == id)
                            .map(|(_, menu)| under_button(size::CONTROL_HEIGHT, menu));
                        let open = menu.is_some();
                        div()
                            .relative()
                            .child(icon_button(
                                ("game-session-more", id.0 as u64),
                                Look::Ghost,
                                Icon::More,
                                i18n.text(Text::SessionActions),
                                Some(
                                    i18n.template(Template::SessionActionsAria { session: &aria }),
                                ),
                                open,
                                focus,
                                colors,
                                Some(cx.listener(move |sheet, event: &ClickEvent, window, cx| {
                                    if event.click_count() == 1 {
                                        sheet.toggle_session_menu(id, window, cx);
                                    }
                                })),
                            ))
                            .children(menu)
                    });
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
        let mut column = div()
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
                                cx.notify();
                            }),
                        )
                    })),
            );
        let style = column.style();
        style.flex_grow = Some(1.);
        style.flex_shrink = Some(1.);
        style.flex_basis = Some(px(320.).into());
        column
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
    active: std::time::Duration,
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
        let title = match &self.renaming {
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
        let (header_popup, session_popup) = match self.popup_element(&colors, window, cx) {
            Some((Some(session), popup)) => (None, Some((session, popup))),
            Some((None, popup)) => (Some(popup), None),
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
            content = content.child(self.header(
                &view,
                title,
                header_popup,
                i18n,
                &colors,
                cx.global::<Covers>(),
                degraded,
                cx,
            ));
            // Sans session, ou la dernière en train de partir.
            let none = view
                .detail
                .sessions
                .iter()
                .all(|s| self.asked_sessions.contains(&s.id));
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
                        .child(self.chart_block(&view, i18n, &colors, cx))
                        .child(self.sessions_block(&view, session_popup, i18n, &colors, cx)),
                )
            };
        }
        self.scroll.render(&colors, content)
    }
}

impl GameSheet {
    /// Les focus du dessin à venir : un « … » par session close montrée,
    /// assez d'entrées pour le menu ; et le focus resté sur le bouton d'un
    /// message parti, sans annulation à attendre, revient au « … » de
    /// l'en-tête, plutôt que sur un bouton qui n'est plus dessiné. Le
    /// bouton d'un message encore affiché, de la fiche ou d'un autre écran,
    /// garde le focus.
    fn prepare_focus(&mut self, window: &mut Window, cx: &mut Context<GameSheet>) {
        let missing: Vec<SessionId> = self
            .loaded
            .as_ref()
            .map(|loaded| {
                let shown = self.shown.min(loaded.detail.sessions.len());
                loaded.detail.sessions[..shown]
                    .iter()
                    .filter(|s| !s.is_open && !self.session_focus.contains_key(&s.id))
                    .map(|s| s.id)
                    .collect()
            })
            .unwrap_or_default();
        for id in missing {
            self.session_focus
                .insert(id, cx.focus_handle().tab_stop(true));
        }
        self.ensure_items(cx);
        let button_shown = self
            .message
            .upgrade()
            .is_some_and(|message| message.read(cx).shows_button());
        if self.game.is_some()
            && !self.undoing
            && !button_shown
            && self.message_button.is_focused(window)
        {
            window.focus(&self.more_focus, cx);
        }
    }
}
