//! « Exporter l'historique » (FR-031, T071, planche « Réglages ») : « CSV »
//! et « JSON » demandent un dossier au système, puis y écrivent l'export
//! (contracts/export.md). Un fichier déjà là n'est jamais remplacé : l'export
//! prend le nom suivant, « (2) », « (3) »… Un message dit où il est, ou
//! pourquoi il n'y est pas. Sans sélecteur (Linux sans portail), l'export va
//! dans le dossier des téléchargements, et le message le nomme. Sans jeu,
//! les deux boutons sont désactivés.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, ClickEvent, Context, FocusHandle, IntoElement, ParentElement as _,
    PathPromptOptions, Styled as _, div,
};
use jiff::ZonedDateTime;
use tdj_store::{JSON_FILE, PRIOR_TIME_CSV_FILE, SESSIONS_CSV_FILE};

use super::{CONTROL_OVERHANG, Settings};
use crate::button::secondary;
use crate::clock::Clock;
use crate::data::Database;
use crate::i18n::{I18n, Template, Text};
use crate::icon::Icon;
use crate::message::{Notice, Subject};
use crate::theme::{Colors, space};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Csv,
    Json,
}

pub struct Exporter {
    /// Au moins un jeu, à la dernière lecture réussie de la base.
    available: bool,
    /// Le bouton d'un export en route, du choix du dossier jusqu'au
    /// message : il reste enfoncé.
    busy: Option<Format>,
    csv_focus: FocusHandle,
    json_focus: FocusHandle,
}

impl Exporter {
    pub fn new(cx: &mut Context<Settings>) -> Exporter {
        let mut exporter = Exporter {
            available: false,
            busy: None,
            csv_focus: cx.focus_handle(),
            json_focus: cx.focus_handle(),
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

    #[cfg(test)]
    pub fn available(&self) -> bool {
        self.available
    }

    #[cfg(test)]
    pub fn busy(&self) -> Option<Format> {
        self.busy
    }

    #[cfg(test)]
    pub fn focus(&self, format: Format) -> &FocusHandle {
        match format {
            Format::Csv => &self.csv_focus,
            Format::Json => &self.json_focus,
        }
    }

    /// « CSV » et « JSON ».
    pub fn control(&self, colors: &Colors, cx: &mut Context<Settings>) -> AnyElement {
        let i18n = cx.global::<I18n>();
        let buttons = [
            (
                Format::Csv,
                "CSV",
                Text::SettingsExportCsvAria,
                &self.csv_focus,
            ),
            (
                Format::Json,
                "JSON",
                Text::SettingsExportJsonAria,
                &self.json_focus,
            ),
        ]
        .map(|(format, label, aria, focus)| {
            let id = match format {
                Format::Csv => "settings-export-csv",
                Format::Json => "settings-export-json",
            };
            let button = secondary(id, label.to_owned(), focus, colors.bg_app)
                .icon(Icon::Download)
                .aria(i18n.text(aria))
                .pressed(self.busy == Some(format));
            if self.available {
                button.on_click(cx.listener(move |settings, _: &ClickEvent, _, cx| {
                    start(settings, format, cx);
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
}

/// Demande un dossier, puis y écrit l'export ; un second clic pendant ce
/// temps ne fait rien.
fn start(settings: &mut Settings, format: Format, cx: &mut Context<Settings>) {
    if settings.export.busy.is_some() {
        return;
    }
    settings.export.busy = Some(format);
    cx.notify();
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(cx.global::<I18n>().text(Text::SettingsExportPick).into()),
    });
    cx.spawn(async move |settings, cx| {
        let folder = match chosen.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Ok(None)) | Err(_) => None,
            Ok(Err(e)) => {
                eprintln!("temps-de-jeu : sélecteur de dossier : {e}");
                let Some(folder) = dirs::download_dir().or_else(dirs::home_dir) else {
                    let _ = settings.update(cx, |settings, cx| {
                        settings.export.said(Said::NoPicker, cx);
                    });
                    return;
                };
                Some(folder)
            }
        };
        let Some(folder) = folder else {
            let _ = settings.update(cx, |settings, cx| {
                settings.export.busy = None;
                cx.notify();
            });
            return;
        };
        let Ok(read) = settings.update(cx, |_, cx| {
            let export = cx.global::<Database>().read(|store| store.export());
            export.map(|export| (export, cx.global::<Clock>().zoned()))
        }) else {
            return;
        };
        let said = match read {
            None => Said::Unreadable,
            Some((export, now)) => {
                let files = files(format, &export, &now);
                let written = cx
                    .background_executor()
                    .spawn({
                        let folder = folder.clone();
                        async move { write_new(&folder, &files) }
                    })
                    .await;
                match written {
                    Ok(names) => Said::Done { folder, names },
                    Err(e) => {
                        eprintln!("temps-de-jeu : export dans {} : {e}", folder.display());
                        Said::Failed { folder }
                    }
                }
            }
        };
        let _ = settings.update(cx, |settings, cx| settings.export.said(said, cx));
    })
    .detach();
}

/// Ce que dit le message, à la fin d'un export.
enum Said {
    Done { folder: PathBuf, names: Vec<String> },
    Failed { folder: PathBuf },
    Unreadable,
    NoPicker,
}

impl Exporter {
    fn said(&mut self, said: Said, cx: &mut Context<Settings>) {
        self.busy = None;
        cx.notify();
        let i18n = cx.global::<I18n>();
        let text = match said {
            Said::Done { folder, names } => {
                let folder = folder_name(&folder);
                match names.as_slice() {
                    [_, _] => i18n.template(Template::SettingsExportDoneCsv { folder: &folder }),
                    [file] => i18n.template(Template::SettingsExportDoneJson {
                        folder: &folder,
                        file,
                    }),
                    _ => unreachable!("un export écrit un ou deux fichiers"),
                }
            }
            Said::Failed { folder } => i18n.template(Template::SettingsExportFailed {
                folder: &folder_name(&folder),
            }),
            Said::Unreadable => i18n.text(Text::SettingsExportUnreadable),
            Said::NoPicker => i18n.text(Text::SettingsExportNoPicker),
        };
        cx.emit(Notice::show(Subject::Export, text));
    }
}

/// Les fichiers d'un export, nom et contenu.
fn files(
    format: Format,
    export: &tdj_store::Export,
    now: &ZonedDateTime,
) -> Vec<(&'static str, String)> {
    match format {
        Format::Csv => vec![
            (SESSIONS_CSV_FILE, export.sessions_csv()),
            (PRIOR_TIME_CSV_FILE, export.prior_time_csv(now.time_zone())),
        ],
        Format::Json => vec![(JSON_FILE, export.json(now))],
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
/// export restent ensemble. Un fichier à moitié écrit est retiré. Renvoie
/// les noms écrits.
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
