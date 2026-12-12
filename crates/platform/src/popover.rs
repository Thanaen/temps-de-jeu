//! Le contrat entre l'agent et le popover de la zone de notification (T049,
//! research.md R2) : les arguments de `temps-de-jeu --popover`, et la ligne
//! que le popover écrit sur sa sortie quand il est à l'écran.

/// Argument qui fait de l'exécutable de l'app le popover.
pub const POPOVER_ARG: &str = "--popover";
const ANCHOR_ARG: &str = "--anchor";
const DISPLAY_ARG: &str = "--display";
const PLAYING_ARG: &str = "--playing";

/// Ce que le popover écrit, seul sur sa ligne, à sa première image : l'agent
/// mesure ainsi son délai d'apparition.
pub const SHOWN: &str = "shown";

/// Un rectangle en pixels logiques.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// L'icône de la zone de notification, en pixels logiques.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// Dans le repère du bureau entier (Windows).
    Desktop(Rect),
    /// Dans le repère de son écran, tel que le système le nomme
    /// (`CGDirectDisplayID`, macOS).
    OnDisplay { display: u32, icon: Rect },
}

/// Ce que l'agent dit au popover en le lançant.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PopoverArgs {
    /// Sans ancre, le popover s'ouvre dans le coin de la zone de
    /// notification.
    pub anchor: Option<Anchor>,
    /// Une session de jeu est ouverte : le popover prend la hauteur du
    /// panneau en jeu.
    pub playing: bool,
}

impl PopoverArgs {
    pub fn to_args(&self) -> Vec<String> {
        let mut args = vec![POPOVER_ARG.to_owned()];
        let rect = |r: Rect| format!("{},{},{},{}", r.x, r.y, r.width, r.height);
        match self.anchor {
            None => {}
            Some(Anchor::Desktop(icon)) => args.extend([ANCHOR_ARG.to_owned(), rect(icon)]),
            Some(Anchor::OnDisplay { display, icon }) => args.extend([
                ANCHOR_ARG.to_owned(),
                rect(icon),
                DISPLAY_ARG.to_owned(),
                display.to_string(),
            ]),
        }
        if self.playing {
            args.push(PLAYING_ARG.to_owned());
        }
        args
    }

    /// `None` sans `--popover`. Une valeur illisible fait perdre l'ancre :
    /// le popover s'ouvre quand même, dans le coin de la zone de
    /// notification.
    pub fn parse(args: &[String]) -> Option<PopoverArgs> {
        if !args.iter().any(|arg| arg == POPOVER_ARG) {
            return None;
        }
        let value = |name: &str| {
            args.iter()
                .position(|arg| arg == name)
                .and_then(|i| args.get(i + 1))
        };
        let icon = value(ANCHOR_ARG).and_then(|text| rect(text));
        let anchor = match value(DISPLAY_ARG) {
            None => icon.map(Anchor::Desktop),
            Some(text) => {
                let display = text.parse().ok();
                icon.zip(display)
                    .map(|(icon, display)| Anchor::OnDisplay { display, icon })
            }
        };
        let playing = args.iter().any(|arg| arg == PLAYING_ARG);
        Some(PopoverArgs { anchor, playing })
    }
}

/// `x,y,largeur,hauteur`, des nombres finis, taille positive.
fn rect(text: &str) -> Option<Rect> {
    let mut numbers = text.split(',').map(|n| n.trim().parse::<f64>().ok());
    let mut next = || numbers.next().flatten().filter(|n| n.is_finite());
    let (x, y, width, height) = (next()?, next()?, next()?, next()?);
    if numbers.next().is_some() || width < 0. || height < 0. {
        return None;
    }
    Some(Rect {
        x,
        y,
        width,
        height,
    })
}

#[cfg(test)]
mod tests;
