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

/// Ce que l'agent dit au popover en le lançant.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PopoverArgs {
    /// L'icône, en pixels logiques : relatifs à l'écran `display` quand il
    /// est donné (macOS, où chaque écran a son repère), au bureau entier
    /// sinon (Windows).
    pub anchor: Option<Rect>,
    /// L'écran de l'icône, tel que le système le nomme (`CGDirectDisplayID`).
    pub display: Option<u32>,
    /// Une session est en cours au clic.
    pub playing: bool,
}

impl PopoverArgs {
    pub fn to_args(&self) -> Vec<String> {
        let mut args = vec![POPOVER_ARG.to_owned()];
        if let Some(r) = self.anchor {
            args.push(ANCHOR_ARG.to_owned());
            args.push(format!("{},{},{},{}", r.x, r.y, r.width, r.height));
        }
        if let Some(display) = self.display {
            args.push(DISPLAY_ARG.to_owned());
            args.push(display.to_string());
        }
        if self.playing {
            args.push(PLAYING_ARG.to_owned());
        }
        args
    }

    /// `None` sans `--popover`. Une valeur illisible est ignorée : le
    /// popover s'ouvre quand même, dans le coin de la zone de notification.
    pub fn parse(args: &[String]) -> Option<PopoverArgs> {
        if !args.iter().any(|arg| arg == POPOVER_ARG) {
            return None;
        }
        let value = |name: &str| {
            args.iter()
                .position(|arg| arg == name)
                .and_then(|i| args.get(i + 1))
        };
        Some(PopoverArgs {
            anchor: value(ANCHOR_ARG).and_then(|text| rect(text)),
            display: value(DISPLAY_ARG).and_then(|text| text.parse().ok()),
            playing: args.iter().any(|arg| arg == PLAYING_ARG),
        })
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
