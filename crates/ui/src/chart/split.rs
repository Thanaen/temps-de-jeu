//! Les barres de l'accueil découpées par jeu (#115, design-system.md,
//! section 4, « Barres par jeu »).

use std::collections::HashMap;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement, ParentElement, Pixels, Point, Rgba, SharedString, Styled, div, px,
};
use tdj_store::{GameId, GameTotal};

use super::ChartColumn;
use crate::i18n::{Counted, I18n, Template};
use crate::theme::{Colors, radius};
use crate::tooltip::{BoundsCell, measure};

/// Un morceau de barre : un jeu de la liste, ou les autres jeux du jour
/// réunis, en gris.
#[derive(Debug, Clone, PartialEq)]
pub struct BarPart {
    pub fill: Rgba,
    /// Dans l'infobulle et le texte lu : le nom du jeu, ou « 3 autres
    /// jeux ».
    pub name: String,
    pub active: Duration,
}

/// L'écart entre deux morceaux d'une barre.
const PART_GAP: f32 = 2.;
/// La hauteur d'un morceau, au moins, pour qu'il se voie.
const PART_MIN: f32 = 3.;
/// L'axe, 1 px sous la barre.
const AXIS: f32 = 1.;
/// L'épaisseur du trait d'aujourd'hui sous une barre découpée…
const TODAY_MARK: f32 = 3.;
/// … et son écart avec l'axe.
const TODAY_MARK_GAP: f32 = 2.;
/// L'opacité du morceau survolé.
const PART_HOVERED: f32 = 0.7;

/// Les morceaux d'un jour : un par jeu de la liste (`week[..shown]`, du plus
/// joué de la semaine en bas), puis les autres jeux du jour en un seul
/// morceau gris, nommé par le jeu s'il est seul.
pub fn split_by_game(
    games: &[(GameId, Duration)],
    week: &[GameTotal],
    shown: usize,
    tints: &HashMap<GameId, Rgba>,
    i18n: &I18n,
    colors: &Colors,
) -> Vec<BarPart> {
    let listed = &week[..shown.min(week.len())];
    let time = |id: GameId| games.iter().find(|(g, _)| *g == id).map(|(_, t)| *t);
    let mut parts: Vec<BarPart> = listed
        .iter()
        .filter_map(|game| {
            let active = time(game.id).filter(|t| !t.is_zero())?;
            Some(BarPart {
                fill: tints.get(&game.id).copied().unwrap_or(colors.data_bar),
                name: game.name.clone(),
                active,
            })
        })
        .collect();
    let folded: Vec<&(GameId, Duration)> = games
        .iter()
        .filter(|(id, t)| !t.is_zero() && !listed.iter().any(|g| g.id == *id))
        .collect();
    let counted = if parts.is_empty() {
        Counted::GamesCount
    } else {
        Counted::ChartOthers
    };
    let name = match folded.as_slice() {
        [] => return parts,
        // Un jeu du jour est toujours un jeu de la semaine.
        [(id, _)] => week
            .iter()
            .find(|g| g.id == *id)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| i18n.count(counted, 1)),
        many => i18n.count(counted, many.len() as u64),
    };
    parts.push(BarPart {
        fill: colors.data_bar,
        name,
        active: folded.iter().map(|(_, t)| *t).sum(),
    });
    parts
}

/// « Astérie : 2 h 46 », dans l'infobulle d'un morceau et le texte lu.
pub(super) fn part_text(part: &BarPart, i18n: &I18n, spoken: bool) -> String {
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

/// Un morceau tel qu'il se dessine ; `tip` vide : celui qui réunit ce qui
/// ne tenait pas, sans texte à lui (celui du jour dit tout).
#[derive(Debug, PartialEq)]
struct Piece {
    fill: Rgba,
    tip: Option<String>,
    active: Duration,
}

/// Les morceaux qui tiennent dans `height` px, [`PART_MIN`] chacun au moins :
/// une barre courte garde ses premiers jeux et réunit les suivants en un
/// morceau gris, plutôt que de grandir au-delà de sa valeur.
fn pieces(parts: &[BarPart], height: f32, i18n: &I18n, grey: Rgba) -> Vec<Piece> {
    let room = ((height + PART_GAP) / (PART_MIN + PART_GAP))
        .floor()
        .max(1.) as usize;
    let mut pieces: Vec<Piece> = parts
        .iter()
        .map(|part| Piece {
            fill: part.fill,
            tip: Some(part_text(part, i18n, false)),
            active: part.active,
        })
        .collect();
    if pieces.len() > room {
        let rest = pieces.drain(room - 1..).map(|piece| piece.active).sum();
        pieces.push(Piece {
            fill: grey,
            tip: None,
            active: rest,
        });
    }
    pieces
}

/// La hauteur de chaque morceau d'une barre de `height` px : [`PART_MIN`]
/// chacun, le reste au prorata, arrondi au plus fort reste pour que les
/// morceaux et leurs écarts fassent la barre au pixel près.
fn heights(actives: &[Duration], height: f32) -> Vec<f32> {
    let n = actives.len() as f32;
    let free = (height - PART_GAP * (n - 1.) - PART_MIN * n).max(0.);
    let total: f64 = actives.iter().map(Duration::as_secs_f64).sum();
    let shares: Vec<f32> = actives
        .iter()
        .map(|a| (a.as_secs_f64() / total.max(f64::MIN_POSITIVE)) as f32 * free)
        .collect();
    let mut heights: Vec<f32> = shares.iter().map(|share| share.floor()).collect();
    let mut order: Vec<usize> = (0..actives.len()).collect();
    order.sort_by(|&a, &b| (shares[b] - heights[b]).total_cmp(&(shares[a] - heights[a])));
    let left = (free - heights.iter().sum::<f32>()).round() as usize;
    for &i in order.iter().take(left) {
        heights[i] += 1.;
    }
    heights.iter().map(|h| h + PART_MIN).collect()
}

/// Le texte de chaque morceau d'une barre, et où il se pointe.
pub(super) struct PartTips(Vec<(BoundsCell, SharedString)>);

impl PartTips {
    /// Le texte du morceau sous `pointer`.
    pub(super) fn at(&self, pointer: Point<Pixels>) -> Option<SharedString> {
        self.0.iter().find_map(|(cell, tip)| {
            cell.get()
                .is_some_and(|part| part.contains(&pointer))
                .then(|| tip.clone())
        })
    }
}

/// Une barre découpée par jeu, de bas en haut, chaque morceau à la couleur
/// de son jeu, et leurs textes pour l'infobulle de la colonne. Le morceau
/// survolé s'estompe. Aujourd'hui, un trait d'accent sous l'axe.
pub(super) fn split_bar(
    slot: &ChartColumn,
    height: f32,
    i18n: &I18n,
    colors: &Colors,
) -> (Div, PartTips) {
    let pieces = pieces(&slot.parts, height, i18n, colors.data_bar);
    let actives: Vec<Duration> = pieces.iter().map(|piece| piece.active).collect();
    let top = pieces.len() - 1;
    let mut tips = Vec::new();
    let bars: Vec<_> = pieces
        .into_iter()
        .zip(heights(&actives, height))
        .enumerate()
        .map(|(k, (piece, h))| {
            let measuring = piece.tip.map(|tip| {
                let bounds = BoundsCell::default();
                let measuring = measure(&bounds);
                tips.push((bounds, SharedString::from(tip)));
                measuring
            });
            // L'écart au-dessus d'un morceau, sauf du dernier, fait partie de
            // sa zone : rien d'autre ne se pointe entre deux morceaux. Le
            // survol redessine, donc l'infobulle change de texte avec lui.
            let gap = if k == top { 0. } else { PART_GAP };
            div()
                .id(("chart-part", k))
                .debug_selector(move || format!("chart-part-{k}"))
                .relative()
                .flex_none()
                .h(px(h + gap))
                .pt(px(gap))
                .children(measuring)
                .hover(|part| part.opacity(PART_HOVERED))
                .child(div().size_full().bg(piece.fill).when(k == top, |bar| {
                    bar.rounded_tl(radius::SM).rounded_tr(radius::SM)
                }))
        })
        .collect();
    let bar = div()
        .relative()
        .flex()
        .flex_col_reverse()
        .children(bars)
        .when(slot.current, |bar| {
            bar.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(-(AXIS + TODAY_MARK_GAP + TODAY_MARK)))
                    .h(px(TODAY_MARK))
                    .bg(colors.accent),
            )
        });
    (bar, PartTips(tips))
}

#[cfg(test)]
mod tests;
