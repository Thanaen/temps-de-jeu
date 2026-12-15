//! Graphique en barres (design-system.md, section 4, « Barres ») : les jours
//! de la semaine sur l'accueil et dans l'Historique, les jours ou les
//! semaines sur la fiche d'un jeu, les mois de l'année dans l'Historique.
//!
//! Hauteur fixe de 140 px et emplacements fixes, remplis ou non : rien ne bouge
//! quand la première minute arrive (DESIGN.md, règles 1 et 2). La durée est
//! écrite au-dessus de chaque barre ; l'échelle est donnée par la plus haute
//! barre, avec un plancher d'une heure. Une période d'avant le suivi ou à
//! venir n'a ni barre ni valeur (règle 14) ; une période à 0 min a un simple
//! trait.
//!
//! Sur l'accueil, chaque barre se découpe par jeu (#115, design-system.md,
//! section 4, « Barres par jeu ») : un morceau par jeu de la liste « Les
//! plus joués », à sa couleur, du plus joué de la semaine en bas ; les
//! autres jeux du jour se réunissent en un morceau gris, en haut.
//! Aujourd'hui y est marqué d'un trait d'accent sous sa barre plutôt que
//! par sa couleur, que les jeux ont prise.
//!
//! Dans l'Historique, une barre se choisit : le jour affiché est cerclé comme
//! dans le calendrier (règle 9), et au clavier la sélection suit le focus
//! (règle 10) : un seul arrêt de tabulation, sur la barre choisie, et les
//! flèches gauche et droite passent à la voisine.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, FocusHandle, FontWeight, InteractiveElement as _, KeyDownEvent, ParentElement as _,
    Pixels, Rgba, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Toggled, Window, div, px, relative,
};
use jiff::civil::Date;
use tdj_store::{GameId, GameTotal};

use crate::duration::{DurationStyle, duration, rounded_hours};
use crate::focus::focus_ring;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::text::small;
use crate::theme::{Colors, radius, size, space, type_size};
use crate::tooltip::{Align, Anchor, BoundsCell, measure, with_tooltip};

/// Un jour du graphique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartDay {
    pub date: Date,
    /// `None` : à venir, ou d'avant le début du suivi.
    pub active: Option<Duration>,
    pub today: bool,
    /// Le temps de chaque jeu joué ce jour, du plus joué au moins joué.
    pub games: Vec<(GameId, Duration)>,
}

/// Ce que représente une colonne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Day,
    Week,
    /// Les douze mois d'une année : colonnes serrées, heures arrondies.
    Month,
}

/// Une colonne du graphique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartColumn {
    /// Sous la barre : « ven. », « 19 », « 2 nov. ».
    pub label: String,
    /// Dans l'infobulle et le texte lu : « vendredi 4 décembre », « semaine
    /// du 30 novembre ».
    pub name: String,
    /// `None` : à venir, ou d'avant le début du suivi.
    pub active: Option<Duration>,
    /// Aujourd'hui, la semaine ou le mois en cours : en accent.
    pub current: bool,
    /// Le jour affiché, cerclé.
    pub selected: bool,
    /// Les morceaux de la barre, de bas en haut ; vide pour une barre d'un
    /// seul tenant.
    pub parts: Vec<BarPart>,
}

/// Un morceau de barre (#115) : un jeu de la liste, ou les autres jeux du
/// jour réunis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarPart {
    /// `None` : les jeux hors de la liste, en gris.
    pub game: Option<GameId>,
    /// Dans l'infobulle et le texte lu : le nom du jeu, ou « 3 autres
    /// jeux ».
    pub name: String,
    pub active: Duration,
}

impl ChartColumn {
    /// Un jour : « ven. » sous la barre, « vendredi 4 décembre » dans
    /// l'infobulle.
    pub fn day(date: Date, active: Option<Duration>, today: bool, i18n: &I18n) -> ChartColumn {
        ChartColumn {
            label: i18n.weekday_short(date),
            name: i18n.date_long(date),
            active,
            current: today,
            selected: false,
            parts: Vec::new(),
        }
    }
}

/// Ce que fait le choix de la colonne de rang donné.
pub type OnColumn = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Des barres qui se choisissent : un focus par colonne, et ce que fait le
/// choix d'une colonne.
pub struct Select<'a> {
    pub focus: &'a [FocusHandle],
    pub on_select: OnColumn,
}

/// Un graphique : ses colonnes et ce qui le décrit.
pub struct Chart<'a> {
    pub id: &'static str,
    /// Ce que lit un lecteur d'écran avant les valeurs.
    pub title: String,
    pub period: Period,
    pub columns: &'a [ChartColumn],
    pub bar_max_width: Pixels,
    /// `None` : un graphique qui se lit seulement.
    pub select: Option<Select<'a>>,
    /// La couleur des jeux des barres découpées.
    pub tints: Option<&'a HashMap<GameId, Rgba>>,
}

/// L'écart entre deux morceaux d'une barre.
const PART_GAP: f32 = 2.;
/// La hauteur d'un morceau, au moins, pour qu'il se voie.
const PART_MIN: f32 = 3.;
/// L'épaisseur du trait d'aujourd'hui sous une barre découpée…
const TODAY_MARK: f32 = 3.;
/// … et son écart avec l'axe, qui prend 1 px sous la barre.
const TODAY_MARK_GAP: f32 = 2.;
/// Le groupe de survol des morceaux d'une barre.
const BAR_GROUP: &str = "chart-bar";
/// L'opacité des autres morceaux quand un morceau est survolé.
const PART_DIMMED: f32 = 0.4;

/// Espace sous la barre la plus haute pour la valeur écrite au-dessus.
const VALUE_ROOM: f32 = 24.;

const ONE_MINUTE: Duration = Duration::from_secs(60);

/// À partir de là, un jour ne tient plus en « 161 h 00 » : les valeurs
/// s'écrivent en heures arrondies, unité dite une fois (design-system.md,
/// section 4, « Barres » ; DESIGN.md, règle 12). Une valeur de 100 h et plus
/// a au moins sept caractères, que la colonne d'un jour ne contient pas à
/// 820 px.
const ROUNDED_FROM: Duration = Duration::from_secs(100 * 3_600);

/// Hauteur de la barre de `value`, sur une échelle de `scale` pour `height` px.
fn bar_height(value: Duration, scale: Duration, height: f32) -> f32 {
    if value.is_zero() {
        return 0.;
    }
    ((value.as_secs_f64() / scale.as_secs_f64()) as f32 * height)
        .round()
        .max(3.)
}

/// La hauteur de chaque morceau d'une barre de `height` px : au moins
/// [`PART_MIN`] chacun, le reste au prorata, arrondi au plus fort reste pour
/// que les morceaux et leurs écarts fassent la barre au pixel près. Une
/// barre trop courte pour ses morceaux grandit jusqu'à les contenir.
fn part_heights(parts: &[BarPart], height: f32) -> Vec<f32> {
    let n = parts.len() as f32;
    let room = height.max(PART_MIN * n + PART_GAP * (n - 1.)) - PART_GAP * (n - 1.);
    let free = room - PART_MIN * n;
    let total: f64 = parts.iter().map(|p| p.active.as_secs_f64()).sum();
    let shares: Vec<f32> = parts
        .iter()
        .map(|p| (p.active.as_secs_f64() / total.max(f64::MIN_POSITIVE)) as f32 * free)
        .collect();
    let mut heights: Vec<f32> = shares.iter().map(|share| share.floor()).collect();
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|&a, &b| (shares[b] - heights[b]).total_cmp(&(shares[a] - heights[a])));
    let left = (free - heights.iter().sum::<f32>()).round() as usize;
    for &i in order.iter().take(left) {
        heights[i] += 1.;
    }
    heights.iter().map(|h| h + PART_MIN).collect()
}

/// L'échelle : la plus haute barre, au moins une heure.
fn scale(columns: &[ChartColumn]) -> Duration {
    let floor = ONE_MINUTE * size::CHART_SCALE_FLOOR_MINUTES as u32;
    columns
        .iter()
        .filter_map(|d| d.active)
        .fold(floor, Duration::max)
}

/// Une colonne atteint 100 h, ou ce sont les douze mois : les valeurs sont
/// des heures arrondies.
fn is_rounded(period: Period, columns: &[ChartColumn]) -> bool {
    period == Period::Month
        || columns
            .iter()
            .filter_map(|d| d.active)
            .any(|d| d >= ROUNDED_FROM)
}

/// La valeur écrite au-dessus d'une barre. Sous une minute, « < 1 min » : la
/// colonne n'a pas la place de « moins de 1 min » (la durée exacte est dans
/// l'infobulle et le texte lu).
fn value(
    column: &ChartColumn,
    active: Duration,
    rounded: bool,
    i18n: &I18n,
    colors: &Colors,
    index: usize,
) -> Div {
    let hot = column.current || column.selected;
    let weight = if hot {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    };
    let color = if hot {
        colors.text_primary
    } else {
        colors.text_secondary
    };
    let style = DurationStyle::caption(color, weight);
    let id = ("chart-value", index);
    let text = if rounded {
        rounded_hours(id, active, &style, i18n)
    } else {
        duration(id, active, &style, i18n)
    };
    div()
        .flex()
        .justify_center()
        .min_h(px(16.))
        .flex_none()
        .child(text)
}

/// Ce que lit un lecteur d'écran, et l'infobulle d'une barre.
fn column_text(
    column: &ChartColumn,
    period: Period,
    active: Duration,
    i18n: &I18n,
    spoken: bool,
) -> String {
    let date = column.name.as_str();
    let duration = if spoken {
        i18n.duration_spoken(active)
    } else {
        i18n.duration(active)
    };
    let duration = duration.as_str();
    let day = i18n.template(match (column.current, period) {
        (false, _) => Template::ChartDay { date, duration },
        (true, Period::Day) => Template::ChartDayToday { date, duration },
        (true, Period::Week) => Template::ChartWeekCurrent { date, duration },
        (true, Period::Month) => Template::ChartMonthCurrent { date, duration },
    });
    if column.parts.is_empty() {
        return day;
    }
    // Un seul morceau a le temps du jour : il n'est dit qu'une fois.
    if let [only] = column.parts.as_slice() {
        return i18n.template(Template::ChartDayOne {
            day: &day,
            name: &only.name,
        });
    }
    let parts: Vec<String> = column
        .parts
        .iter()
        .map(|part| part_text(part, i18n, spoken))
        .collect();
    let parts = i18n.list(&parts);
    i18n.template(Template::ChartDayParts {
        day: &day,
        parts: &parts,
    })
}

/// « Astérie : 2 h 46 », dans l'infobulle d'un morceau et le texte lu.
fn part_text(part: &BarPart, i18n: &I18n, spoken: bool) -> String {
    let duration = if spoken {
        i18n.duration_spoken(part.active)
    } else {
        i18n.duration(part.active)
    };
    i18n.template(Template::NamedDuration {
        name: &part.name,
        duration: &duration,
    })
}

/// La barre d'une valeur mesurée : un trait pour zéro, sinon sa hauteur ; le
/// jour affiché a 2 px de `text_primary` puis 1 px de fond autour d'elle,
/// comme une case du calendrier.
fn bar(slot: &ChartColumn, active: Duration, height: f32, colors: &Colors) -> Div {
    let fill = if slot.current {
        colors.accent
    } else if active.is_zero() {
        colors.data_bar_muted
    } else {
        colors.data_bar
    };
    if !slot.selected {
        return if active.is_zero() {
            // Zéro veut dire « mesuré, et rien joué » : un trait, pas une barre.
            div().h(px(2.)).bg(fill)
        } else {
            div()
                .h(px(height))
                .rounded_tl(radius::SM)
                .rounded_tr(radius::SM)
                .bg(fill)
        };
    }
    let inner = if active.is_zero() { 2. } else { height };
    div()
        .h(px(inner + 3.))
        .flex()
        .pt(px(1.))
        .px(px(1.))
        .border_t_2()
        .border_l_2()
        .border_r_2()
        .border_color(colors.text_primary)
        .rounded_tl(radius::SM + px(3.))
        .rounded_tr(radius::SM + px(3.))
        .child(
            div()
                .flex_1()
                .rounded_tl(radius::SM)
                .rounded_tr(radius::SM)
                .bg(fill),
        )
}

/// Une barre découpée par jeu, de bas en haut, chaque morceau à la couleur
/// de son jeu. Le morceau survolé garde sa couleur, les autres pâlissent, et
/// son infobulle se pose à `anchor` (sous la colonne, pour ne cacher aucune
/// valeur). Aujourd'hui, un trait d'accent sous l'axe.
fn split_bar(
    index: usize,
    slot: &ChartColumn,
    height: f32,
    anchor: &Anchor,
    tints: Option<&HashMap<GameId, Rgba>>,
    i18n: &I18n,
    colors: &Colors,
) -> Div {
    let heights = part_heights(&slot.parts, height);
    let top = slot.parts.len() - 1;
    let parts = slot
        .parts
        .iter()
        .zip(heights)
        .enumerate()
        .map(|(k, (part, h))| {
            let fill = part
                .game
                .and_then(|game| tints?.get(&game).copied())
                .unwrap_or(colors.data_bar);
            let tip = SharedString::from(part_text(part, i18n, false));
            let piece = div()
                .id(("chart-part", index * 64 + k))
                .flex_none()
                .h(px(h))
                .bg(fill)
                .group_hover(BAR_GROUP, |piece| piece.opacity(PART_DIMMED))
                .hover(|piece| piece.opacity(1.))
                .when(k == top, |piece| {
                    piece.rounded_tl(radius::SM).rounded_tr(radius::SM)
                });
            with_tooltip(piece, anchor.clone(), move |_, _| Some(tip.clone()))
        });
    div()
        .group(BAR_GROUP)
        .relative()
        .flex()
        .flex_col_reverse()
        .gap(px(PART_GAP))
        .children(parts)
        .when(slot.current, |bar| {
            bar.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(-(1. + TODAY_MARK_GAP + TODAY_MARK)))
                    .h(px(TODAY_MARK))
                    .bg(colors.accent),
            )
        })
}

/// Une colonne : sa barre et son nom, et l'infobulle de l'un et de l'autre.
/// Une colonne qui se choisit porte le clic ; son nom porte le focus et son
/// anneau.
fn column(
    index: usize,
    slot: &ChartColumn,
    chart: &Chart<'_>,
    scale: Duration,
    rounded: bool,
    i18n: &I18n,
    colors: &Colors,
) -> Stateful<Div> {
    let strong = slot.current || slot.selected;
    let height: f32 = size::CHART_HEIGHT.into();
    let mut label = div()
        .id(("chart-label", index))
        .px(px(4.))
        .py(px(2.))
        .rounded(radius::SM)
        .whitespace_nowrap()
        .text_size(type_size::CAPTION)
        .line_height(relative(1.35))
        .font_weight(if strong {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(if strong {
            colors.text_primary
        } else {
            colors.text_tertiary
        })
        .child(SharedString::from(slot.label.clone()));
    let mut plot = div()
        .w_full()
        .h(px(height + VALUE_ROOM))
        // Le trait de l'axe, posé par le graphique, prend 1 px sous la barre.
        .mb(px(1.))
        .flex()
        .flex_col()
        .justify_end()
        .items_center()
        .gap(space::S1);
    // Les infobulles des morceaux passent sous la colonne.
    let floor = BoundsCell::default();
    let mut column = div()
        .id(("chart-day", index))
        .debug_selector({
            let id = chart.id;
            move || format!("{id}-{index}")
        })
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(space::S1)
        .relative()
        .child(measure(&floor));
    if let Some(active) = slot.active {
        plot = plot
            .child(value(slot, active, rounded, i18n, colors, index))
            .child({
                let h = bar_height(active, scale, height);
                if slot.parts.is_empty() {
                    bar(slot, active, h, colors)
                } else {
                    // Sous la colonne, du côté du milieu du graphique pour
                    // ne pas en sortir.
                    let anchor = Anchor {
                        align: if 2 * index + 1 > chart.columns.len() {
                            Align::End
                        } else {
                            Align::Start
                        },
                        below: Some(Rc::clone(&floor)),
                        beside: None,
                    };
                    split_bar(index, slot, h, &anchor, chart.tints, i18n, colors)
                }
                .w_full()
                .max_w(chart.bar_max_width)
            });
        let tip = SharedString::from(column_text(slot, chart.period, active, i18n, false));
        column = with_tooltip(column, Anchor::start(), move |_, _| Some(tip.clone()));
        if let Some(select) = &chart.select {
            let focus = select.focus[index].clone().tab_stop(slot.selected);
            let ring = focus_ring(colors, colors.bg_app);
            let hover = colors.bg_hover;
            label = label
                .track_focus(&focus)
                .role(Role::Button)
                .aria_label(SharedString::from(column_text(
                    slot,
                    chart.period,
                    active,
                    i18n,
                    true,
                )))
                .aria_toggled(if slot.selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .focus_visible(move |style| style.shadow(ring));
            let on_select = Rc::clone(&select.on_select);
            column = column
                .cursor_pointer()
                .rounded_tl(radius::SM)
                .rounded_tr(radius::SM)
                .hover(move |style| style.bg(hover))
                .on_click(move |_, window, cx| {
                    window.focus(&focus, cx);
                    on_select(index, window, cx);
                });
        }
    }
    column.child(plot).child(label)
}

/// Les morceaux de la barre d'un jour de l'accueil : un par jeu de la
/// liste (`week[..shown]`, du plus joué de la semaine en bas), puis les
/// autres jeux du jour en un seul morceau, nommé par le jeu s'il est seul.
pub fn split_by_game(
    games: &[(GameId, Duration)],
    week: &[GameTotal],
    shown: usize,
    i18n: &I18n,
) -> Vec<BarPart> {
    let listed = &week[..shown.min(week.len())];
    let time = |id: GameId| games.iter().find(|(g, _)| *g == id).map(|(_, t)| *t);
    let mut parts: Vec<BarPart> = listed
        .iter()
        .filter_map(|game| {
            let active = time(game.id).filter(|t| !t.is_zero())?;
            Some(BarPart {
                game: Some(game.id),
                name: game.name.clone(),
                active,
            })
        })
        .collect();
    let folded: Vec<&(GameId, Duration)> = games
        .iter()
        .filter(|(id, t)| !t.is_zero() && !listed.iter().any(|g| g.id == *id))
        .collect();
    let name = match folded.as_slice() {
        [] => return parts,
        [(id, _)] => week
            .iter()
            .find(|g| g.id == *id)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| {
                let counted = if parts.is_empty() {
                    Counted::GamesCount
                } else {
                    Counted::ChartOthers
                };
                i18n.count(counted, 1)
            }),
        many if parts.is_empty() => i18n.count(Counted::GamesCount, many.len() as u64),
        many => i18n.count(Counted::ChartOthers, many.len() as u64),
    };
    parts.push(BarPart {
        game: None,
        name,
        active: folded.iter().map(|(_, t)| *t).sum(),
    });
    parts
}

/// Le graphique des sept jours de la semaine de l'accueil, chaque barre
/// découpée par jeu à la couleur de `tints`.
pub fn week_chart(
    days: &[ChartDay],
    week: &[GameTotal],
    shown: usize,
    tints: &HashMap<GameId, Rgba>,
    i18n: &I18n,
    colors: &Colors,
) -> Div {
    let columns: Vec<ChartColumn> = days
        .iter()
        .map(|day| ChartColumn {
            parts: split_by_game(&day.games, week, shown, i18n),
            ..ChartColumn::day(day.date, day.active, day.today, i18n)
        })
        .collect();
    bar_chart(
        &Chart {
            id: "week-chart",
            title: i18n.text(Text::HomeChart),
            period: Period::Day,
            columns: &columns,
            bar_max_width: size::CHART_BAR_MAX_WIDTH,
            select: None,
            tints: Some(tints),
        },
        i18n,
        colors,
    )
}

pub fn bar_chart(chart: &Chart<'_>, i18n: &I18n, colors: &Colors) -> Div {
    let columns = chart.columns;
    let scale = scale(columns);
    let rounded = is_rounded(chart.period, columns);
    let height: f32 = size::CHART_HEIGHT.into();
    let spoken: Vec<_> = columns
        .iter()
        .filter_map(|c| {
            c.active
                .map(|a| column_text(c, chart.period, a, i18n, true))
        })
        .collect();
    // Chaque jour a ses virgules : les jours se séparent d'un point-virgule.
    let description = format!("{}. {}", chart.title, i18n.list_semicolon(&spoken));
    // La ligne « en heures » prend la place de la marge au-dessus du
    // graphique : rien ne descend quand une colonne atteint 100 h (DESIGN.md,
    // règle 1).
    let caption = small(
        i18n.text(match chart.period {
            Period::Day => Text::ChartHoursCaption,
            Period::Week => Text::ChartWeeksHoursCaption,
            Period::Month => Text::HistoryMonthsCaption,
        }),
        colors.text_tertiary,
    )
    .text_size(type_size::CAPTION)
    .min_h(px(16.))
    .mb(space::S2);
    let gap = if chart.period == Period::Month {
        space::S1
    } else {
        space::S2
    };
    let plot = div()
        .id(chart.id)
        .aria_label(SharedString::from(description))
        .relative()
        .flex()
        .gap(gap)
        .children(
            columns
                .iter()
                .enumerate()
                .map(|(i, c)| column(i, c, chart, scale, rounded, i18n, colors)),
        )
        .child(
            // L'axe, sur toute la largeur, sous le tracé de chaque colonne.
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(height + VALUE_ROOM))
                .h(px(1.))
                .bg(colors.border_strong),
        );
    let plot = match &chart.select {
        None => plot.role(Role::Image),
        Some(select) => {
            // Les colonnes mesurées, dans l'ordre : les flèches y passent.
            let order: Vec<usize> = columns
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.active.map(|_| i))
                .collect();
            let current = columns.iter().position(|c| c.selected);
            let focus: Vec<FocusHandle> = select.focus.to_vec();
            let on_select = Rc::clone(&select.on_select);
            plot.role(Role::Group)
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let step: isize = match event.keystroke.key.as_str() {
                        "left" => -1,
                        "right" => 1,
                        _ => return,
                    };
                    let Some(at) = current.and_then(|c| order.iter().position(|i| *i == c)) else {
                        return;
                    };
                    let Some(next) = at.checked_add_signed(step).and_then(|n| order.get(n)) else {
                        return;
                    };
                    cx.stop_propagation();
                    window.focus(&focus[*next], cx);
                    on_select(*next, window, cx);
                })
        }
    };
    div()
        .mt(if rounded { px(0.) } else { space::S6 })
        .flex()
        .flex_col()
        .when(rounded, |c| c.child(caption))
        .child(plot)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use tdj_core::format::{Lang, NBSP};

    use super::*;

    fn day(active: Option<Duration>, today: bool) -> ChartColumn {
        let fr = I18n::new(Lang::Fr);
        ChartColumn {
            label: fr.weekday_short(date(2026, 12, 4)),
            name: fr.date_long(date(2026, 12, 4)),
            active,
            current: today,
            selected: false,
            parts: Vec::new(),
        }
    }

    fn minutes(m: u64) -> Option<Duration> {
        Some(ONE_MINUTE * m as u32)
    }

    #[test]
    fn the_scale_has_a_floor_of_one_hour() {
        assert_eq!(
            scale(&[day(minutes(1), false), day(None, false)]),
            60 * ONE_MINUTE
        );
        assert_eq!(
            scale(&[day(minutes(280), false), day(minutes(90), true)]),
            280 * ONE_MINUTE
        );
    }

    #[test]
    fn a_played_minute_is_always_visible_and_zero_has_no_bar() {
        let hour = 60 * ONE_MINUTE;
        assert_eq!(bar_height(Duration::ZERO, hour, 140.), 0.);
        assert_eq!(bar_height(ONE_MINUTE, hour, 140.), 3.);
        assert_eq!(bar_height(hour, hour, 140.), 140.);
        assert_eq!(bar_height(hour / 2, hour, 140.), 70.);
    }

    #[test]
    fn values_are_rounded_hours_from_a_day_of_100_hours() {
        assert!(!is_rounded(
            Period::Day,
            &[day(minutes(99 * 60 + 59), false)]
        ));
        assert!(is_rounded(
            Period::Day,
            &[day(minutes(60), false), day(minutes(100 * 60), true)]
        ));
        assert!(!is_rounded(Period::Day, &[day(None, false)]));
        // Les douze mois sont toujours en heures arrondies.
        assert!(is_rounded(Period::Month, &[day(minutes(60), false)]));
    }

    #[test]
    fn a_bar_is_described_with_its_day_and_marks_today() {
        let fr = I18n::new(Lang::Fr);
        let said = |d: &ChartColumn, active| {
            column_text(d, Period::Day, active, &fr, true).replace(NBSP, "~")
        };
        assert_eq!(
            said(&day(None, false), 280 * ONE_MINUTE),
            "vendredi 4~décembre~: 4~heures 40~minutes"
        );
        assert_eq!(
            said(&day(None, true), Duration::ZERO),
            "vendredi 4~décembre~: 0~minute (aujourd’hui)"
        );
        let shown = column_text(&day(None, false), Period::Day, 280 * ONE_MINUTE, &fr, false)
            .replace(NBSP, "~");
        assert_eq!(shown, "vendredi 4~décembre~: 4~h~40");
        let en = I18n::new(Lang::En);
        let today = ChartColumn {
            name: en.date_long(date(2026, 12, 4)),
            ..day(None, true)
        };
        assert_eq!(
            column_text(&today, Period::Day, Duration::from_secs(20), &en, true).replace(NBSP, "~"),
            "Friday, December 4: less than a minute (today)"
        );
    }

    fn part(game: Option<i64>, name: &str, m: u64) -> BarPart {
        BarPart {
            game: game.map(GameId),
            name: name.into(),
            active: ONE_MINUTE * m as u32,
        }
    }

    /// Les morceaux font la barre au pixel près, 3 px au moins chacun, avec
    /// 2 px entre eux ; une barre courte grandit pour les contenir.
    #[test]
    fn parts_fill_their_bar_to_the_pixel() {
        let parts = [
            part(Some(1), "A", 166),
            part(Some(2), "B", 85),
            part(None, "C", 29),
        ];
        let heights = part_heights(&parts, 140.);
        assert_eq!(heights.iter().sum::<f32>() + 2. * PART_GAP, 140.);
        assert!(heights.iter().all(|h| *h >= PART_MIN && h.fract() == 0.));
        assert_eq!(heights, [78., 42., 16.]);
        let short = part_heights(&parts, 5.);
        assert_eq!(short, [3., 3., 3.]);
    }

    /// Un morceau par jeu de la liste, du plus joué de la semaine en bas ;
    /// les autres réunis, nommés par le jeu s'il est seul.
    #[test]
    fn a_day_splits_into_listed_games_then_the_others() {
        let fr = I18n::new(Lang::Fr);
        let week = [
            GameTotal {
                id: GameId(1),
                name: "Astérie".into(),
                active: ONE_MINUTE * 300,
            },
            GameTotal {
                id: GameId(2),
                name: "Rouille & Braise".into(),
                active: ONE_MINUTE * 200,
            },
            GameTotal {
                id: GameId(3),
                name: "Orbite basse".into(),
                active: ONE_MINUTE * 100,
            },
            GameTotal {
                id: GameId(4),
                name: "Le Dernier Phare".into(),
                active: ONE_MINUTE * 50,
            },
        ];
        let m = |n: u32| ONE_MINUTE * n;
        let day = [(GameId(3), m(40)), (GameId(1), m(30)), (GameId(4), m(20))];
        let names = |shown| -> Vec<(String, u64)> {
            split_by_game(&day, &week, shown, &fr)
                .into_iter()
                .map(|p| (p.name.replace(NBSP, "~"), p.active.as_secs() / 60))
                .collect()
        };
        assert_eq!(
            names(3),
            [
                ("Astérie".into(), 30),
                ("Orbite basse".into(), 40),
                ("Le Dernier Phare".into(), 20)
            ]
        );
        assert_eq!(
            names(2),
            [("Astérie".into(), 30), ("2~autres jeux".into(), 60)]
        );
        assert_eq!(names(0), [("3~jeux".into(), 90)]);
        assert_eq!(
            split_by_game(&day, &week, 4, &fr)[2],
            part(Some(4), "Le Dernier Phare", 20)
        );
        assert!(split_by_game(&[], &week, 2, &fr).is_empty());
        // Un jeu replié absent de la semaine n'a pas de nom à lui.
        let unknown = [(GameId(1), m(30)), (GameId(9), m(5))];
        let last = |day: &[(GameId, Duration)]| {
            let part = split_by_game(day, &week, 1, &fr).pop().unwrap();
            part.name.replace(NBSP, "~")
        };
        assert_eq!(last(&unknown), "1~autre jeu");
        assert_eq!(last(&unknown[1..]), "1~jeu");
    }

    /// Lu : le jour et son total, puis chaque morceau.
    #[test]
    fn a_split_bar_is_read_with_each_game() {
        let fr = I18n::new(Lang::Fr);
        let column = ChartColumn {
            parts: vec![
                part(Some(1), "Astérie", 166),
                part(Some(2), "Rouille & Braise", 85),
                part(None, "Orbite basse", 29),
            ],
            ..day(None, true)
        };
        assert_eq!(
            column_text(&column, Period::Day, ONE_MINUTE * 280, &fr, false).replace(NBSP, "~"),
            "vendredi 4~décembre~: 4~h~40 (aujourd’hui), dont Astérie~: 2~h~46, \
             Rouille & Braise~: 1~h~25 et Orbite basse~: 29~min"
        );
    }

    /// Un jour d'un seul morceau ne dit pas deux fois son temps.
    #[test]
    fn a_bar_of_one_part_names_it_once() {
        let fr = I18n::new(Lang::Fr);
        let read = |part: BarPart| {
            let column = ChartColumn {
                parts: vec![part],
                ..day(None, false)
            };
            column_text(&column, Period::Day, ONE_MINUTE * 75, &fr, false).replace(NBSP, "~")
        };
        assert_eq!(
            read(part(Some(1), "Astérie", 75)),
            "vendredi 4~décembre~: 1~h~15, sur Astérie"
        );
        assert_eq!(
            read(part(None, "3 jeux", 75)),
            "vendredi 4~décembre~: 1~h~15, sur 3 jeux"
        );
    }

    /// Dans la description du graphique, les jours se séparent d'un
    /// point-virgule : chacun a déjà ses virgules.
    #[test]
    fn days_are_told_apart_by_a_semicolon() {
        let fr = [
            "lundi : 1 h, sur Astérie".to_owned(),
            "mardi : 20 min".to_owned(),
        ];
        assert_eq!(
            I18n::new(Lang::Fr).list_semicolon(&fr).replace(NBSP, "~"),
            "lundi : 1 h, sur Astérie~; mardi : 20 min"
        );
        let en = [
            "Monday, November 30: 1 h, on Astérie".to_owned(),
            "Tuesday, December 1: 20 min".to_owned(),
        ];
        assert_eq!(
            I18n::new(Lang::En).list_semicolon(&en),
            "Monday, November 30: 1 h, on Astérie; Tuesday, December 1: 20 min"
        );
    }
}
