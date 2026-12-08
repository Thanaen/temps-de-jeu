//! Chemins d'exécutables tels que les voient le classement et l'identité des
//! programmes, lus une seule fois et comparés de la même façon partout.

/// Un chemin découpé. Les séparateurs `/` et `\` comptent tous deux, quel
/// que soit l'OS : les chemins Windows d'un préfixe Wine arrivent aussi sous
/// Linux. Le préfixe `\\?\` des chemins Windows longs est retiré ; un
/// partage réseau (`\\serveur\partage`) se compare comme un chemin Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExePath<'a> {
    parts: Vec<&'a str>,
    /// Indice du paquet `.app` le plus extérieur, sous macOS.
    bundle: Option<usize>,
    insensitive: bool,
    /// Partage réseau Windows : `//serveur/partage/…`.
    unc: bool,
}

impl<'a> ExePath<'a> {
    pub fn parse(path: &'a str) -> ExePath<'a> {
        let (path, unc) = if let Some(rest) = path
            .strip_prefix(r"\\?\UNC\")
            .or_else(|| path.strip_prefix("//?/UNC/"))
        {
            (rest, true)
        } else if let Some(rest) = path
            .strip_prefix(r"\\?\")
            .or_else(|| path.strip_prefix("//?/"))
        {
            (rest, false)
        } else {
            (path, path.starts_with(r"\\") || path.starts_with("//"))
        };
        let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        let bundle = parts.iter().position(|p| ends_with_app(p));
        let drive = parts
            .first()
            .is_some_and(|first| first.len() == 2 && first.ends_with(':'));
        let mac_home = matches!(parts.first(), Some(&("Applications" | "Users" | "Volumes")));
        ExePath {
            // Windows et macOS ne distinguent pas la casse par défaut.
            insensitive: drive || unc || bundle.is_some() || mac_home,
            parts,
            bundle,
            unc,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn parts(&self) -> &[&'a str] {
        &self.parts
    }

    /// Clé dans les listes embarquées : le paquet `.app` le plus extérieur
    /// sous macOS, sinon le nom de fichier.
    pub fn key(&self) -> &'a str {
        self.bundle
            .or(self.parts.len().checked_sub(1))
            .map_or("", |i| self.parts[i])
    }

    /// Nom de fichier sans extension, en minuscules.
    pub fn stem(&self) -> String {
        let file = self.parts.last().copied().unwrap_or_default();
        file.rsplit_once('.')
            .map_or(file, |(stem, _)| stem)
            .to_lowercase()
    }

    /// Forme stable du chemin, jusqu'au paquet `.app` sous macOS : séparateurs
    /// en `/`, minuscules quand le système ignore la casse.
    pub fn identity(&self) -> String {
        let end = self.bundle.map_or(self.parts.len(), |i| i + 1);
        let joined = self.parts[..end].join("/");
        let rooted = if self.is_windows() {
            joined
        } else if self.unc {
            format!("//{joined}")
        } else {
            format!("/{joined}")
        };
        if self.insensitive {
            rooted.to_lowercase()
        } else {
            rooted
        }
    }

    /// `self` est-il dans le dossier `dir` ? Un dossier d'un seul morceau
    /// (racine d'un lecteur) ne contient rien : il désignerait tout le disque.
    pub fn is_under(&self, dir: &ExePath<'_>) -> bool {
        dir.parts.len() >= 2
            && self.parts.len() > dir.parts.len()
            && self.same_parts(&self.parts[..dir.parts.len()], &dir.parts, dir.insensitive)
    }

    /// Même chemin ?
    pub fn same_as(&self, other: &ExePath<'_>) -> bool {
        self.parts.len() == other.parts.len()
            && self.same_parts(&self.parts, &other.parts, other.insensitive)
    }

    fn same_parts(&self, a: &[&str], b: &[&str], other_insensitive: bool) -> bool {
        if self.insensitive || other_insensitive {
            a.iter().zip(b).all(|(x, y)| fold(x).eq(fold(y)))
        } else {
            a == b
        }
    }

    fn is_windows(&self) -> bool {
        self.parts
            .first()
            .is_some_and(|first| first.len() == 2 && first.ends_with(':'))
    }
}

/// Lettres en minuscules, comme `identity`, pour comparer sans casse.
fn fold(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().flat_map(char::to_lowercase)
}

fn ends_with_app(part: &str) -> bool {
    let bytes = part.as_bytes();
    bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".app")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_identities_and_prefixes() {
        let mac = ExePath::parse(
            "/Applications/Google Chrome.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper",
        );
        assert_eq!(mac.key(), "Google Chrome.app");
        assert_eq!(mac.identity(), "/applications/google chrome.app");

        let win = ExePath::parse(r"\\?\C:\Games\Hades\x64\Hades.exe");
        assert_eq!(win.key(), "Hades.exe");
        assert_eq!(win.stem(), "hades");
        assert_eq!(win.identity(), "c:/games/hades/x64/hades.exe");
        assert!(win.is_under(&ExePath::parse("c:/games/HADES")));
        assert!(!win.is_under(&ExePath::parse("C:/Games/Hade")));
        assert!(!win.is_under(&ExePath::parse("C:/")));

        let linux = ExePath::parse("/home/a/Games/WoW/Wow.exe");
        assert_eq!(linux.identity(), "/home/a/Games/WoW/Wow.exe");
        assert!(!linux.is_under(&ExePath::parse("/home/a/Games/wow")));
        assert!(linux.is_under(&ExePath::parse("/home/a/Games/WoW/")));

        // Lettres hors ASCII : ni plantage, ni casse qui sépare deux chemins.
        let accented = ExePath::parse("C:/Users/François/Jeux/Pokémon/ゲーム.exe");
        assert_eq!(accented.key(), "ゲーム.exe");
        assert!(accented.is_under(&ExePath::parse("c:/users/FRANÇOIS/jeux")));
        assert_eq!(
            accented.identity(),
            "c:/users/françois/jeux/pokémon/ゲーム.exe"
        );
        assert_eq!(ExePath::parse("/opt/é.app/x").key(), "é.app");

        let share = ExePath::parse(r"\\Serveur\Jeux\Hades\Hades.exe");
        assert_eq!(share.identity(), "//serveur/jeux/hades/hades.exe");
        assert!(share.is_under(&ExePath::parse(r"\\?\UNC\serveur\jeux\hades")));

        let empty = ExePath::parse("");
        assert!(empty.is_empty());
        assert_eq!(empty.key(), "");
    }
}
