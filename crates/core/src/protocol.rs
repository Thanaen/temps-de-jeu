//! Messages entre l'agent et l'interface (T014, contracts/ipc.md), et entre
//! deux interfaces sur le socket de la fenêtre, hors version.
//!
//! Un message JSON par ligne. [`encode`] et [`decode`] font la mise en forme ;
//! le transport vit dans l'agent et l'interface.

use serde::de::{self, DeserializeOwned};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::model::{GameId, Precision, ProgramId, SessionId};
use crate::platform::AutostartState;

/// Version du protocole, échangée dans `hello`. Elle change quand un message
/// change de forme de façon incompatible.
pub const PROTOCOL_VERSION: u32 = 1;

/// Premier message de chaque côté.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    pub app_version: String,
}

impl Hello {
    pub fn current(app_version: &str) -> Hello {
        Hello {
            protocol: PROTOCOL_VERSION,
            app_version: app_version.to_owned(),
        }
    }
}

// ------------------------------------------------------------ agent → interface

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentMessage {
    Hello(Hello),
    Live(Live),
    /// Une écriture a touché les stats : l'interface relit ce qu'elle affiche.
    DataChanged,
    Result(CommandResult),
}

/// État en direct, envoyé à la connexion, à chaque changement, et toutes les
/// 10 secondes pendant une session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Live {
    pub now: i64,
    pub current: Option<CurrentSession>,
    pub today_active_ms: i64,
    pub unrecognized_pending: u32,
    pub precision: Precision,
    /// État du démarrage automatique, que l'interface affiche (FR-016).
    pub autostart: AutostartState,
    /// Une version plus récente que l'app (FR-038).
    pub update_available: Option<String>,
    /// Cette version est téléchargée et aucune session de jeu n'est ouverte :
    /// `install_update` l'installe.
    #[serde(default)]
    pub update_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentSession {
    pub game_id: GameId,
    pub name: String,
    pub session_started_at: i64,
    pub active_ms: i64,
}

/// Réponse à une commande.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "RawResult", try_from = "RawResult")]
pub struct CommandResult {
    pub request_id: u64,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Fait ; `undo` est présent pour une commande annulable.
    Done {
        undo: Option<Undo>,
    },
    Failed(ErrorCode),
}

/// Jeton d'annulation, valable jusqu'à `until` (millisecondes UTC).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undo {
    pub token: String,
    pub until: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// L'objet visé n'existe pas ou plus.
    NotFound,
    /// La commande est mal formée ou contredit l'état (ex. jeton expiré).
    Invalid,
    /// Échec de l'agent (base, disque).
    Internal,
}

/// Forme sur le fil de [`CommandResult`] : `ok` et ses champs facultatifs.
#[derive(Serialize, Deserialize)]
struct RawResult {
    request_id: u64,
    ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    undo_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    undo_until: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<ErrorCode>,
}

impl From<CommandResult> for RawResult {
    fn from(result: CommandResult) -> RawResult {
        let (ok, undo, error) = match result.outcome {
            Outcome::Done { undo } => (true, undo, None),
            Outcome::Failed(code) => (false, None, Some(code)),
        };
        RawResult {
            request_id: result.request_id,
            ok,
            undo_token: undo.as_ref().map(|u| u.token.clone()),
            undo_until: undo.map(|u| u.until),
            error,
        }
    }
}

impl TryFrom<RawResult> for CommandResult {
    type Error = String;

    fn try_from(raw: RawResult) -> Result<CommandResult, String> {
        let outcome = match (raw.ok, raw.undo_token, raw.undo_until, raw.error) {
            (true, None, None, None) => Outcome::Done { undo: None },
            (true, Some(token), Some(until), None) => Outcome::Done {
                undo: Some(Undo { token, until }),
            },
            (false, None, None, Some(code)) => Outcome::Failed(code),
            _ => return Err(
                "résultat incohérent : ok, undo_token, undo_until et error ne vont pas ensemble"
                    .into(),
            ),
        };
        Ok(CommandResult {
            request_id: raw.request_id,
            outcome,
        })
    }
}

// ------------------------------------------------------------ interface → agent

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiMessage {
    Hello(Hello),
    /// FR-020, FR-021. Annulable.
    MarkNotGame {
        request_id: u64,
        #[serde(flatten)]
        target: NotGameTarget,
    },
    /// FR-021 : rattache le programme à `game_id`, ou à un nouveau jeu.
    MarkGame {
        request_id: u64,
        program_id: ProgramId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        game_id: Option<GameId>,
    },
    /// FR-022 : un nom vide rend le nom officiel, sinon le nom détecté.
    RenameGame {
        request_id: u64,
        game_id: GameId,
        name: String,
    },
    /// FR-025.
    MergeGames {
        request_id: u64,
        source_id: GameId,
        target_id: GameId,
    },
    /// FR-025 : défait une fusion.
    SplitGame {
        request_id: u64,
        game_id: GameId,
    },
    /// FR-023. Annulable.
    DeleteSession {
        request_id: u64,
        session_id: SessionId,
    },
    /// FR-026. Annulable.
    DeleteGame {
        request_id: u64,
        game_id: GameId,
    },
    Undo {
        request_id: u64,
        undo_token: String,
    },
    /// FR-024.
    RestoreDismissed {
        request_id: u64,
        program_id: ProgramId,
    },
    /// FR-026 : définitif, confirmé dans l'interface.
    WipeAll {
        request_id: u64,
        confirmed: Confirmed,
    },
    /// FR-036.
    SetSetting {
        request_id: u64,
        key: String,
        value: String,
    },
    /// FR-035.
    RefreshMetadata {
        request_id: u64,
        game_id: GameId,
    },
    /// FR-038 : installe la version téléchargée et relance l'app.
    InstallUpdate {
        request_id: u64,
    },
    /// « Quitter et arrêter le suivi ».
    Quit {
        request_id: u64,
    },
}

impl UiMessage {
    /// Le numéro de la requête, que la réponse reprend ; `hello` n'en a pas.
    pub fn request_id(&self) -> Option<u64> {
        match self {
            UiMessage::Hello(_) => None,
            UiMessage::MarkNotGame { request_id, .. }
            | UiMessage::MarkGame { request_id, .. }
            | UiMessage::RenameGame { request_id, .. }
            | UiMessage::MergeGames { request_id, .. }
            | UiMessage::SplitGame { request_id, .. }
            | UiMessage::DeleteSession { request_id, .. }
            | UiMessage::DeleteGame { request_id, .. }
            | UiMessage::Undo { request_id, .. }
            | UiMessage::RestoreDismissed { request_id, .. }
            | UiMessage::WipeAll { request_id, .. }
            | UiMessage::SetSetting { request_id, .. }
            | UiMessage::RefreshMetadata { request_id, .. }
            | UiMessage::InstallUpdate { request_id }
            | UiMessage::Quit { request_id } => Some(*request_id),
        }
    }

    /// Une correction d'un programme ou d'un jeu, annulation comprise : le
    /// moteur de l'agent la sert, pas le gestionnaire des autres commandes.
    pub fn is_correction(&self) -> bool {
        match self {
            UiMessage::MarkNotGame { .. }
            | UiMessage::MarkGame { .. }
            | UiMessage::RenameGame { .. }
            | UiMessage::MergeGames { .. }
            | UiMessage::SplitGame { .. }
            | UiMessage::DeleteSession { .. }
            | UiMessage::DeleteGame { .. }
            | UiMessage::Undo { .. }
            | UiMessage::RestoreDismissed { .. } => true,
            UiMessage::Hello(_)
            | UiMessage::WipeAll { .. }
            | UiMessage::SetSetting { .. }
            | UiMessage::RefreshMetadata { .. }
            | UiMessage::InstallUpdate { .. }
            | UiMessage::Quit { .. } => false,
        }
    }
}

/// Un réglage que `set_setting` sait écrire (contracts/ipc.md). Sur le fil,
/// une clé et une valeur ; [`Setting::parse`] les lit, [`Setting::message`]
/// les écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// « Accès à Internet » (FR-036) : `internet_access`, `1` ou `0`.
    InternetAccess(bool),
}

const INTERNET_ACCESS: &str = "internet_access";

impl Setting {
    pub fn parse(key: &str, value: &str) -> Option<Setting> {
        match (key, value) {
            (INTERNET_ACCESS, "1") => Some(Setting::InternetAccess(true)),
            (INTERNET_ACCESS, "0") => Some(Setting::InternetAccess(false)),
            _ => None,
        }
    }

    pub fn message(self, request_id: u64) -> UiMessage {
        let (key, value) = match self {
            Setting::InternetAccess(on) => (INTERNET_ACCESS, if on { "1" } else { "0" }),
        };
        UiMessage::SetSetting {
            request_id,
            key: key.to_owned(),
            value: value.to_owned(),
        }
    }
}

/// Cible de « Ce n'est pas un jeu » : un jeu entier ou un programme, jamais
/// les deux ni aucun.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "RawTarget", try_from = "RawTarget")]
pub enum NotGameTarget {
    Game { game_id: GameId },
    Program { program_id: ProgramId },
}

/// Forme sur le fil de [`NotGameTarget`].
#[derive(Serialize, Deserialize)]
struct RawTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    game_id: Option<GameId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    program_id: Option<ProgramId>,
}

impl From<NotGameTarget> for RawTarget {
    fn from(target: NotGameTarget) -> RawTarget {
        match target {
            NotGameTarget::Game { game_id } => RawTarget {
                game_id: Some(game_id),
                program_id: None,
            },
            NotGameTarget::Program { program_id } => RawTarget {
                game_id: None,
                program_id: Some(program_id),
            },
        }
    }
}

impl TryFrom<RawTarget> for NotGameTarget {
    type Error = &'static str;

    fn try_from(raw: RawTarget) -> Result<NotGameTarget, &'static str> {
        match (raw.game_id, raw.program_id) {
            (Some(game_id), None) => Ok(NotGameTarget::Game { game_id }),
            (None, Some(program_id)) => Ok(NotGameTarget::Program { program_id }),
            _ => Err("mark_not_game vise soit game_id, soit program_id"),
        }
    }
}

/// `confirmed: true`, la seule valeur acceptée : une demande d'effacement
/// total sans confirmation ne se décode pas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Confirmed;

impl Serialize for Confirmed {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(true)
    }
}

impl<'de> Deserialize<'de> for Confirmed {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Confirmed, D::Error> {
        if bool::deserialize(deserializer)? {
            Ok(Confirmed)
        } else {
            Err(de::Error::custom("wipe_all exige confirmed: true"))
        }
    }
}

// ------------------------------------------------------------ interface → interface

/// Ce qu'une interface lancée ensuite envoie à celle qui tient déjà la
/// fenêtre principale, sur le socket de la fenêtre (contracts/ipc.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WindowMessage {
    /// Ramener la fenêtre au premier plan, ou la rouvrir.
    Show,
    /// Réponse : la fenêtre est montrée.
    Shown,
}

// ------------------------------------------------------------ mise en forme

/// Une ligne JSON terminée par `\n`.
pub fn encode<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).expect("les messages se sérialisent toujours");
    line.push('\n');
    line
}

/// Décode une ligne, avec ou sans son `\n`.
pub fn decode<T: DeserializeOwned>(line: &str) -> serde_json::Result<T> {
    serde_json::from_str(line.trim_end_matches(['\n', '\r']))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// Le message se décode depuis `wire`, et se réencode en un JSON égal.
    fn round_trip<T>(wire: Value) -> T
    where
        T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let message: T = decode(&wire.to_string()).unwrap_or_else(|e| panic!("{wire}: {e}"));
        let line = encode(&message);
        assert!(line.ends_with('\n') && !line[..line.len() - 1].contains('\n'));
        let back: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(back, wire);
        assert_eq!(decode::<T>(&line).unwrap(), message);
        message
    }

    #[test]
    fn window_messages_have_no_field() {
        assert_eq!(
            round_trip::<WindowMessage>(json!({"type": "show"})),
            WindowMessage::Show
        );
        assert_eq!(
            round_trip::<WindowMessage>(json!({"type": "shown"})),
            WindowMessage::Shown
        );
    }

    #[test]
    fn a_setting_reads_back_from_its_message() {
        for setting in [
            Setting::InternetAccess(true),
            Setting::InternetAccess(false),
        ] {
            let UiMessage::SetSetting { key, value, .. } = setting.message(7) else {
                panic!("set_setting attendu");
            };
            assert_eq!(Setting::parse(&key, &value), Some(setting));
        }
        let wire = round_trip::<UiMessage>(json!({
            "type": "set_setting", "request_id": 3, "key": "internet_access", "value": "0"
        }));
        assert_eq!(wire, Setting::InternetAccess(false).message(3));
        assert_eq!(Setting::parse("internet_access", "oui"), None);
        assert_eq!(Setting::parse("theme", "1"), None);
    }

    #[test]
    fn hello_both_ways() {
        let wire = json!({"type": "hello", "protocol": 1, "app_version": "0.1.0"});
        let expected = Hello::current("0.1.0");
        assert_eq!(
            round_trip::<AgentMessage>(wire.clone()),
            AgentMessage::Hello(expected.clone())
        );
        assert_eq!(round_trip::<UiMessage>(wire), UiMessage::Hello(expected));
    }

    /// Exemple de contracts/ipc.md.
    #[test]
    fn live_with_and_without_a_session() {
        let playing = json!({
            "type": "live", "now": 1733500000000_i64,
            "current": {"game_id": 12, "name": "Hades II",
                        "session_started_at": 1733496400000_i64, "active_ms": 3540000},
            "today_active_ms": 7260000, "unrecognized_pending": 2,
            "precision": "full", "autostart": "enabled", "update_available": "1.2.0", "update_ready": true
        });
        let AgentMessage::Live(live) = round_trip::<AgentMessage>(playing) else {
            panic!("live attendu")
        };
        assert_eq!(live.current.unwrap().game_id, GameId(12));

        let idle = json!({
            "type": "live", "now": 1733500000000_i64, "current": null,
            "today_active_ms": 0, "unrecognized_pending": 0,
            "precision": "degraded", "autostart": "disabled_by_user", "update_available": null, "update_ready": false
        });
        round_trip::<AgentMessage>(idle);
        let autostart = json!({
            "type": "live", "now": 0, "current": null, "today_active_ms": 0,
            "unrecognized_pending": 0, "precision": "full",
            "autostart": "not_registered", "update_available": null, "update_ready": false
        });
        round_trip::<AgentMessage>(autostart);
    }

    #[test]
    fn data_changed() {
        let message = round_trip::<AgentMessage>(json!({"type": "data_changed"}));
        assert_eq!(message, AgentMessage::DataChanged);
    }

    /// Exemples de contracts/ipc.md.
    #[test]
    fn results() {
        let undoable = round_trip::<AgentMessage>(json!({
            "type": "result", "request_id": 7, "ok": true,
            "undo_token": "u-81", "undo_until": 1733500008000_i64
        }));
        assert_eq!(
            undoable,
            AgentMessage::Result(CommandResult {
                request_id: 7,
                outcome: Outcome::Done {
                    undo: Some(Undo {
                        token: "u-81".into(),
                        until: 1_733_500_008_000
                    })
                },
            })
        );
        round_trip::<AgentMessage>(json!({"type": "result", "request_id": 8, "ok": true}));
        let failed = round_trip::<AgentMessage>(json!({
            "type": "result", "request_id": 7, "ok": false, "error": "not_found"
        }));
        assert!(matches!(
            failed,
            AgentMessage::Result(CommandResult {
                outcome: Outcome::Failed(ErrorCode::NotFound),
                ..
            })
        ));
    }

    #[test]
    fn incoherent_results_are_refused() {
        for wire in [
            json!({"type": "result", "request_id": 1, "ok": false}),
            json!({"type": "result", "request_id": 1, "ok": true, "error": "internal"}),
            json!({"type": "result", "request_id": 1, "ok": true, "undo_token": "u"}),
            json!({"type": "result", "request_id": 1, "ok": false, "error": "not_found",
                   "undo_token": "u", "undo_until": 1}),
        ] {
            assert!(decode::<AgentMessage>(&wire.to_string()).is_err(), "{wire}");
        }
    }

    /// Une commande de chaque sorte du tableau de contracts/ipc.md.
    #[test]
    fn every_command() {
        let commands = [
            json!({"type": "mark_not_game", "request_id": 1, "game_id": 12}),
            json!({"type": "mark_not_game", "request_id": 2, "program_id": 30}),
            json!({"type": "mark_game", "request_id": 3, "program_id": 30}),
            json!({"type": "mark_game", "request_id": 4, "program_id": 30, "game_id": 12}),
            json!({"type": "rename_game", "request_id": 5, "game_id": 12, "name": "Hades II"}),
            json!({"type": "rename_game", "request_id": 6, "game_id": 12, "name": ""}),
            json!({"type": "merge_games", "request_id": 7, "source_id": 13, "target_id": 12}),
            json!({"type": "split_game", "request_id": 8, "game_id": 13}),
            json!({"type": "delete_session", "request_id": 9, "session_id": 400}),
            json!({"type": "delete_game", "request_id": 10, "game_id": 12}),
            json!({"type": "undo", "request_id": 11, "undo_token": "u-81"}),
            json!({"type": "restore_dismissed", "request_id": 12, "program_id": 30}),
            json!({"type": "wipe_all", "request_id": 13, "confirmed": true}),
            json!({"type": "set_setting", "request_id": 14, "key": "internet_access", "value": "0"}),
            json!({"type": "refresh_metadata", "request_id": 15, "game_id": 12}),
            json!({"type": "install_update", "request_id": 17}),
            json!({"type": "quit", "request_id": 16}),
        ];
        for wire in commands {
            round_trip::<UiMessage>(wire);
        }
    }

    #[test]
    fn not_game_target_is_told_apart() {
        let game = decode::<UiMessage>(r#"{"type":"mark_not_game","request_id":1,"game_id":12}"#);
        assert_eq!(
            game.unwrap(),
            UiMessage::MarkNotGame {
                request_id: 1,
                target: NotGameTarget::Game {
                    game_id: GameId(12)
                }
            }
        );
        let program =
            decode::<UiMessage>(r#"{"type":"mark_not_game","request_id":1,"program_id":30}"#);
        assert_eq!(
            program.unwrap(),
            UiMessage::MarkNotGame {
                request_id: 1,
                target: NotGameTarget::Program {
                    program_id: ProgramId(30)
                }
            }
        );
    }

    #[test]
    fn not_game_target_is_exactly_one() {
        for wire in [
            r#"{"type":"mark_not_game","request_id":1,"game_id":12,"program_id":30}"#,
            r#"{"type":"mark_not_game","request_id":1}"#,
        ] {
            assert!(decode::<UiMessage>(wire).is_err(), "{wire}");
        }
    }

    #[test]
    fn wipe_all_needs_confirmation() {
        for wire in [
            r#"{"type":"wipe_all","request_id":1,"confirmed":false}"#,
            r#"{"type":"wipe_all","request_id":1}"#,
        ] {
            assert!(decode::<UiMessage>(wire).is_err(), "{wire}");
        }
    }

    #[test]
    fn unknown_message_is_refused() {
        assert!(decode::<UiMessage>(r#"{"type":"format_disk","request_id":1}"#).is_err());
        assert!(decode::<AgentMessage>("pas du JSON").is_err());
    }
}
