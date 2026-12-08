//! Le thème actif, en global GPUI.
//!
//! Les écrans lisent leurs couleurs ici et non dans un champ : changer de
//! thème plus tard, c'est `set_global` puis un rafraîchissement. Tant que le
//! réglage n'existe pas, le thème est le sombre.

use std::rc::Rc;

use gpui::{App, Global};

use crate::theme::Colors;

pub struct Appearance(Rc<Colors>);

impl Global for Appearance {}

impl Appearance {
    pub fn dark() -> Appearance {
        Appearance(Rc::new(Colors::dark()))
    }

    pub fn light() -> Appearance {
        Appearance(Rc::new(Colors::light()))
    }

    /// Les couleurs du thème actif, détachées de `cx` pour qu'un écran puisse
    /// ensuite se servir de `cx`.
    pub fn colors(cx: &App) -> Rc<Colors> {
        Rc::clone(&cx.global::<Appearance>().0)
    }
}
