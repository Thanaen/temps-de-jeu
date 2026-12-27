//! « Exporter l'historique » (FR-031, T071, planche « Réglages ») : « CSV »
//! et « JSON » demandent un dossier au système, puis y écrivent l'export
//! (contracts/export.md). Un fichier déjà là n'est jamais remplacé : l'export
//! prend le nom suivant, « (2) », « (3) »… Un message dit où il est, ou
//! pourquoi il n'y est pas. Sous Linux sans sélecteur (pas de portail),
//! l'export va dans le dossier des téléchargements, et le message le nomme.
//! Sans jeu, les deux boutons sont désactivés.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, AsyncApp, ClickEvent, Context, FocusHandle, IntoElement, ParentElement as _,
    PathPromptOptions, Styled as _, WeakEntity, div,
};
use tdj_store::Format;

use super::{CONTROL_OVERHANG, Settings};
use crate::button::secondary_button;
use crate::clock::Clock;
use crate::data::Database;
use crate::i18n::{I18n, Template, Text};
use crate::icon::Icon;
use crate::message::{Notice, Subject};
use crate::theme::{Colors, space};

/// Les deux boutons, dans l'ordre de la ligne.
const FORMATS: [Format; 2] = [Format::Csv, Format::Json];

pub struct Exporter {
    /// Au moins un jeu, à la dernière lecture réussie de la base.
    available: bool,
    /// Le bouton d'un export en route, du choix du dossier jusqu'au
    /// message : il reste enfoncé.
    busy: Option<Format>,
    /// Une poignée par bouton, dans l'ordre de [`FORMATS`].
    focus: [FocusHandle; 2],
}

impl Exporter {
    pub fn new(cx: &mut Context<Settings>) -> Exporter {
        let mut exporter = Exporter {
            available: false,
            busy: None,
            focus: [cx.focus_handle(), cx.focus_handle()],
        };
        exporter.refresh(cx);
        exporter
    }

    /// Une base absente ou illisible laisse l'état d'avant.
    pub fn refresh(&mut self, cx: &mut Context<Settings>) {
        if let Some(available) = cx.global::<Database>().read(|store| store.has_export())
            && available != self.available
        {
            self.available = available;
            cx.notify();
        }
    }

    pub fn description(&self, i18n: &I18n) -> String {
        i18n.text(if self.available {
            Text::SettingsExportUse
        } else {
            Text::SettingsExportNothing
        })
    }

    pub fn focus(&self, format: Format) -> &FocusHandle {
        &self.focus[match format {
            Format::Csv => 0,
            Format::Json => 1,
        }]
    }

    /// « CSV » et « JSON ».
    pub fn control(&self, colors: &Colors, cx: &mut Context<Settings>) -> AnyElement {
        let i18n = cx.global::<I18n>();
        let buttons = FORMATS.map(|format| {
            let (id, label, aria) = match format {
                Format::Csv => ("settings-export-csv", "CSV", Text::SettingsExportCsvAria),
                Format::Json => ("settings-export-json", "JSON", Text::SettingsExportJsonAria),
            };
            let button = secondary_button(id, label.to_owned(), self.focus(format), colors.bg_app)
                .icon(Icon::Download)
                .aria(i18n.text(aria))
                .open(self.busy == Some(format));
            if self.available {
                button.on_click(cx.listener(move |settings, _: &ClickEvent, _, cx| {
                    settings.export.start(format, cx);
                }))
            } else {
                button
            }
            .element(colors)
        });
        div()
            .mr(CONTROL_OVERHANG)
            .flex()
            .gap(space::S2)
            .children(buttons)
            .into_any_element()
    }

    /// Demande un dossier, puis y écrit l'export ; un second clic pendant ce
    /// temps ne fait rien.
    fn start(&mut self, format: Format, cx: &mut Context<Settings>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(format);
        cx.notify();
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(cx.global::<I18n>().text(Text::SettingsExportPick).into()),
        });
        cx.spawn(async move |settings, cx| {
            let folder = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next().map(Some),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(e)) => {
                    eprintln!("temps-de-jeu : sélecteur de dossier : {e}");
                    Some(without_picker())
                }
            };
            let said = match folder {
                None => None,
                Some(None) => Some(Said::NoPicker),
                Some(Some(folder)) => Some(export(&settings, format, folder, cx).await),
            };
            let _ = settings.update(cx, |settings, cx| settings.export.finish(said, cx));
        })
        .detach();
    }

    /// Fin d'un export : le bouton se relâche, et le message dit le
    /// résultat. Sans résultat, le sélecteur a été fermé sans choix.
    fn finish(&mut self, said: Option<Said>, cx: &mut Context<Settings>) {
        self.busy = None;
        cx.notify();
        let Some(said) = said else {
            return;
        };
        let i18n = cx.global::<I18n>();
        let text = match said {
            Said::Csv { folder, files } => i18n.template(Template::SettingsExportDoneCsv {
                folder: &folder_name(&folder),
                count: &files.to_string(),
            }),
            Said::Json { folder, file } => i18n.template(Template::SettingsExportDoneJson {
                folder: &folder_name(&folder),
                file: &file,
            }),
            Said::Failed { folder } => i18n.template(Template::SettingsExportFailed {
                folder: &folder_name(&folder),
            }),
            Said::Nothing => i18n.text(Text::SettingsExportNothing),
            Said::Unreadable => i18n.text(Text::SettingsExportUnreadable),
            Said::NoPicker => i18n.text(Text::SettingsExportNoPicker),
        };
        cx.emit(Notice::show(Subject::Export, text));
    }
}

/// Ce que dit le message, à la fin d'un export.
enum Said {
    Csv {
        folder: PathBuf,
        /// Combien ont été écrits.
        files: usize,
    },
    Json {
        folder: PathBuf,
        file: String,
    },
    Failed {
        folder: PathBuf,
    },
    /// Plus aucun jeu quand l'export a été lu (tout effacé entre-temps).
    Nothing,
    Unreadable,
    NoPicker,
}

/// Le dossier d'un export sans sélecteur : sous Linux sans portail, les
/// téléchargements, sinon le dossier personnel. Ailleurs, le sélecteur du
/// système ne manque pas : son échec reste un échec.
fn without_picker() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        dirs::download_dir().or_else(dirs::home_dir)
    } else {
        None
    }
}

/// Lit l'export, puis le met en forme et l'écrit hors du fil de l'interface.
async fn export(
    settings: &WeakEntity<Settings>,
    format: Format,
    folder: PathBuf,
    cx: &mut AsyncApp,
) -> Said {
    let Ok(read) = settings.update(cx, |_, cx| {
        let export = cx.global::<Database>().read(|store| store.export());
        export.map(|export| (export, cx.global::<Clock>().zoned()))
    }) else {
        return Said::Unreadable;
    };
    let Some((export, now)) = read else {
        return Said::Unreadable;
    };
    if export.is_empty() {
        return Said::Nothing;
    }
    let written = cx
        .background_executor()
        .spawn({
            let folder = folder.clone();
            async move { write_new(&folder, &export.files(format, &now)) }
        })
        .await;
    match written {
        Ok(mut names) => match format {
            Format::Csv => Said::Csv {
                folder,
                files: names.len(),
            },
            Format::Json => Said::Json {
                folder,
                file: names.remove(0),
            },
        },
        Err(e) => {
            eprintln!("temps-de-jeu : export dans {} : {e}", folder.display());
            Said::Failed { folder }
        }
    }
}

/// Le nom du dossier tel que le sélecteur le montre, coupé par la fin
/// au-delà de [`FOLDER_NAME_MAX`] caractères pour que le message tienne en
/// deux lignes ; la racine d'un disque n'a pas de nom, elle garde son chemin.
fn folder_name(folder: &Path) -> String {
    let name = folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    if name.chars().count() <= FOLDER_NAME_MAX {
        return name;
    }
    let kept: String = name.chars().take(FOLDER_NAME_MAX - 1).collect();
    format!("{}…", kept.trim_end())
}

const FOLDER_NAME_MAX: usize = 32;

/// Écrit `files` dans `folder` sans rien remplacer : si l'un des noms est
/// pris, tous prennent le numéro suivant, pour que les fichiers d'un même
/// export restent ensemble. Un échec retire ce que cet export a créé.
/// Renvoie les noms écrits.
fn write_new(folder: &Path, files: &[(&str, String)]) -> io::Result<Vec<String>> {
    for number in 1..=MAX_NUMBER {
        let names: Vec<String> = files
            .iter()
            .map(|(name, _)| numbered(name, number))
            .collect();
        if names.iter().any(|name| folder.join(name).exists()) {
            continue;
        }
        let mut created = Vec::new();
        let outcome = files
            .iter()
            .zip(&names)
            .try_for_each(|((_, content), name)| {
                let path = folder.join(name);
                let mut file = File::create_new(&path)?;
                created.push(path);
                file.write_all(content.as_bytes())?;
                // Certaines erreurs d'écriture n'arrivent qu'ici (disque
                // plein, partage réseau) : sans elles, le message dirait
                // exporté un fichier tronqué.
                file.sync_all()
            });
        match outcome {
            Ok(()) => return Ok(names),
            Err(e) => {
                for path in created {
                    let _ = std::fs::remove_file(path);
                }
                // Un nom pris entre le test et la création : le suivant.
                if e.kind() != io::ErrorKind::AlreadyExists {
                    return Err(e);
                }
            }
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "tous les noms d'export sont pris",
    ))
}

const MAX_NUMBER: u32 = 999;

/// `temps-de-jeu.json`, puis `temps-de-jeu (2).json`…
fn numbered(name: &str, number: u32) -> String {
    if number == 1 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem} ({number}).{extension}"),
        None => format!("{name} ({number})"),
    }
}

#[cfg(test)]
mod tests;
