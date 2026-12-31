//! Textes de l'interface (FR-015, research.md R13).
//!
//! Un catalogue Fluent par langue, embarqué dans l'exécutable. Les phrases,
//! les mots et leurs accords vivent dans les catalogues ; les durées et les
//! nombres écrits viennent de `tdj_core::format`. [`I18n`] est un global
//! GPUI : changer de langue, c'est `set_global` puis rafraîchir les fenêtres.

use std::time::Duration;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use gpui::Global;
use jiff::civil::{Date, DateTime};
use tdj_core::format::{DurationParts, Lang, NBSP, duration_text, number};
use tdj_core::platform::HourCycle;
use tdj_core::stats::{Compare, Gap, PeriodKind};
use unic_langid::LanguageIdentifier;

const FR: &str = include_str!("../locales/fr/main.ftl");
const EN: &str = include_str!("../locales/en/main.ftl");

/// Déclare l'énumération des identifiants d'un genre de message, avec leur
/// liste complète : un message ajouté ici est testé dans les deux catalogues,
/// et un message du catalogue qu'aucune énumération ne déclare fait échouer
/// le même test.
macro_rules! message_ids {
    ($(#[$meta:meta])* $vis:vis $name:ident { $($variant:ident => $id:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        $vis enum $name {
            $($variant,)+
        }

        impl $name {
            #[cfg(test)]
            const ALL: &[$name] = &[$($name::$variant,)+];

            const fn id(self) -> &'static str {
                match self {
                    $($name::$variant => $id,)+
                }
            }
        }
    };
}

/// Déclare l'énumération des textes à paramètres nommés depuis une seule
/// table : chaque paramètre est un texte déjà écrit, passé au catalogue sous
/// le nom de son champ. Le même test que pour [`message_ids!`] compare les
/// identifiants au catalogue.
macro_rules! templates {
    (
        $(#[$meta:meta])* $vis:vis $name:ident<$lt:lifetime> {
            $($(#[$vmeta:meta])* $variant:ident { $($field:ident),* } => $id:literal,)+
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        $vis enum $name<$lt> {
            $($(#[$vmeta])* $variant { $($field: &$lt str,)* },)+
        }

        impl<$lt> $name<$lt> {
            /// Tous les identifiants, dans l'ordre des variantes.
            #[cfg(test)]
            const IDS: &'static [&'static str] = &[$($id,)+];

            const fn id(self) -> &'static str {
                match self {
                    $($name::$variant { .. } => $id,)+
                }
            }

            fn args(self) -> FluentArgs<$lt> {
                let mut args = FluentArgs::new();
                match self {
                    $($name::$variant { $($field),* } => {
                        $(args.set(stringify!($field), $field);)*
                    })+
                }
                args
            }
        }
    };
}

message_ids! {
    /// Un texte sans paramètre.
    pub Text {
        AppName => "app-name",
        NavLabel => "nav-label",
        TabHome => "tab-home",
        TabHistory => "tab-history",
        TabGames => "tab-games",
        TabSettings => "tab-settings",
        UnrecognizedTitle => "unrecognized-title",
        UnrecognizedIntro => "unrecognized-intro",
        UnrecognizedEmpty => "unrecognized-empty",
        ProgramIsGame => "program-is-game",
        ProgramNotGame => "program-not-game",
        DismissedTitle => "dismissed-title",
        DismissedIntro => "dismissed-intro",
        DismissedEmpty => "dismissed-empty",
        ProgramRestore => "program-restore",
        MessageUndo => "message-undo",
        MessageUndoAll => "message-undo-all",
        DurationUnderMinute => "duration-spoken-under-minute",
        HomeToday => "home-today",
        HomeTodayGames => "home-today-games",
        HomeWeek => "home-week",
        HomeTop => "home-top",
        HomeChart => "home-chart",
        ChartHoursCaption => "chart-hours-caption",
        HomeNoGames => "home-no-games",
        HomeCollapse => "home-collapse",
        ReadyTitle => "ready-title",
        ReadyNoSetup => "ready-no-setup",
        ReadyPlay => "ready-play",
        ReadyClock => "ready-clock",
        ReadyPrivacy => "ready-privacy",
        LiveNow => "live-now",
        LiveIdleTitle => "live-idle-title",
        LiveIdleDetail => "live-idle-detail",
        LiveIdleAria => "live-idle-aria",
        LiveLostTitle => "live-lost-title",
        LiveLostDetail => "live-lost-detail",
        LiveLostAria => "live-lost-aria",
        LiveMismatchDetail => "live-mismatch-detail",
        LiveMismatchAria => "live-mismatch-aria",
        PopoverLostDetail => "popover-lost-detail",
        PopoverMismatchDetail => "popover-mismatch-detail",
        PopoverTodayUnknown => "popover-today-unknown",
        DurationLessThan => "duration-less-than",
        ChartLessThan => "chart-less-than",
        SignalDegraded => "signal-degraded",
        SignalDegradedTip => "signal-degraded-tip",
        SignalAutostart => "signal-autostart",
        TrayOpen => "tray-open",
        TrayQuit => "tray-quit",
        TrayIdle => "tray-idle",
        GamesSortLabel => "games-sort-label",
        GamesSortTime => "games-sort-time",
        GamesSortLast => "games-sort-last",
        GamesColumnGame => "games-column-game",
        GamesEmpty => "games-empty",
        GamesNever => "games-never",
        GamesSearchLabel => "games-search-label",
        SearchClear => "search-clear",
        GamesShowAll => "games-show-all",
        DayToday => "day-today",
        DayYesterday => "day-yesterday",
        DayTodayPhrase => "day-today-phrase",
        DayYesterdayPhrase => "day-yesterday-phrase",
        ChartWeeksHoursCaption => "chart-weeks-hours-caption",
        GamePlayTime => "game-play-time",
        GamePlayTimeTip => "game-play-time-tip",
        GamePlayTimeTipDegraded => "game-play-time-tip-degraded",
        GameSessions => "game-sessions",
        GameAverage => "game-average",
        GameOpen => "game-open",
        GameOpenTip => "game-open-tip",
        GameNoSession => "game-no-session",
        GameFriends => "game-friends",
        FriendPossible => "friend-possible",
        FriendPossibleTip => "friend-possible-tip",
        GameChartWeeks => "game-chart-weeks",
        GameChartDays => "game-chart-days",
        GameGroupLabel => "game-group-label",
        GameGroupDays => "game-group-days",
        GameGroupWeeks => "game-group-weeks",
        GameOngoing => "game-ongoing",
        GameRename => "game-rename",
        GameCorrect => "game-correct",
        GameMerge => "game-merge",
        GameSplitMany => "game-split-many",
        GameNotGameTip => "game-not-game-tip",
        GameDelete => "game-delete",
        GameDeleteTip => "game-delete-tip",
        GameNameLabel => "game-name-label",
        GameMergeCaption => "game-merge-caption",
        SessionActions => "session-actions",
        SessionDelete => "session-delete",
        SessionDeleted => "session-deleted",
        SessionDeleteRefused => "session-delete-refused",
        SessionStillDeleted => "session-still-deleted",
        MergeList => "merge-list",
        SettingsInternet => "settings-internet",
        SettingsInternetUse => "settings-internet-use",
        SettingsInternetPrivacy => "settings-internet-privacy",
        SettingsInternetStillOn => "settings-internet-still-on",
        SettingsInternetStillOff => "settings-internet-still-off",
        SettingsExport => "settings-export",
        SettingsExportUse => "settings-export-use",
        SettingsExportNothing => "settings-export-nothing",
        SettingsExportCsvAria => "settings-export-csv-aria",
        SettingsExportJsonAria => "settings-export-json-aria",
        SettingsExportPick => "settings-export-pick",
        SettingsExportUnreadable => "settings-export-unreadable",
        SettingsExportNoPicker => "settings-export-no-picker",
        SettingsWipe => "settings-wipe",
        SettingsWipeWhat => "settings-wipe-what",
        SettingsWipeKept => "settings-wipe-kept",
        SettingsWipeNothing => "settings-wipe-nothing",
        SettingsWipeButton => "settings-wipe-button",
        WipeTitle => "wipe-title",
        WipeWhat => "wipe-what",
        WipeKept => "wipe-kept",
        WipeFinal => "wipe-final",
        WipeCancel => "wipe-cancel",
        WipeConfirm => "wipe-confirm",
        WipeDone => "wipe-done",
        WipeRefused => "wipe-refused",
        UpdateRefused => "update-refused",
        SettingsDismissed => "settings-dismissed",
        SettingsDismissedNone => "settings-dismissed-none",
        HistoryPeriodLabel => "history-period-label",
        HistoryWeek => "history-week",
        HistoryMonth => "history-month",
        HistoryYear => "history-year",
        HistoryPrevWeek => "history-prev-week",
        HistoryNextWeek => "history-next-week",
        HistoryPrevMonth => "history-prev-month",
        HistoryNextMonth => "history-next-month",
        HistoryPrevYear => "history-prev-year",
        HistoryNextYear => "history-next-year",
        HistoryTotal => "history-total",
        HistoryChartDays => "history-chart-days",
        HistoryChartMonths => "history-chart-months",
        HistoryMonthsCaption => "history-months-caption",
        HistoryScale => "history-scale",
        HistoryLess => "history-less",
        HistoryMore => "history-more",
        HistoryNoSessionToday => "history-no-session-today",
        HistoryNoSessionDay => "history-no-session-day",
    }
}

message_ids! {
    /// Un texte accordé avec un nombre : le catalogue choisit la forme selon
    /// la variable de [`Counted::variable`] et écrit `$number`.
    pub Counted {
        GamesCount => "games-count",
        OthersToday => "others-today",
        OthersWeek => "others-week",
        ChartOthers => "chart-others",
        UnrecognizedPrograms => "unrecognized-programs",
        UnrecognizedWaiting => "unrecognized-waiting",
        SpokenHours => "duration-spoken-hours",
        SpokenMinutes => "duration-spoken-minutes",
        GameAllSessions => "game-all-sessions",
        GameMoreSessions => "game-more-sessions",
        FriendSessions => "friend-sessions",
        SessionWithFriends => "session-with-friends",
        SessionAlsoPlayingFriends => "session-also-playing-friends",
        GameAllFriends => "game-all-friends",
        ProgramsDismissed => "programs-dismissed",
        ProgramsStillDismissed => "programs-still-dismissed",
        DismissedPrograms => "dismissed-programs",
        SessionsDeleted => "sessions-deleted",
        GamesDeleted => "games-deleted",
        GamesDismissed => "games-dismissed",
        GamesDeletedPlaying => "games-deleted-playing",
        GamesMerged => "games-merged",
        GamesSplit => "games-split-done",
        ChangesDone => "changes-done",
        SessionsStillDeleted => "sessions-still-deleted",
        GamesStillDeleted => "games-still-deleted",
        GamesStillDismissed => "games-still-dismissed",
        GamesStillMerged => "games-still-merged",
        GamesStillSplit => "games-still-split",
        ChangesNotUndone => "changes-not-undone",
    }
}

message_ids! {
    /// Un texte accordé avec un nombre et qui nomme une année : seule
    /// [`I18n::count_in_year`] les appelle.
    CountedYear {
        OthersYear => "others-year",
    }
}

message_ids! {
    /// Un texte accordé avec un nombre et qui nomme un jour : seule
    /// [`I18n::program_seen`] les appelle.
    CountedDate {
        ProgramSeen => "program-seen",
    }
}

message_ids! {
    /// L'écart d'une période avec celle d'avant, qu'ils nomment : seule
    /// [`I18n::compare`] les appelle.
    CompareMessage {
        Same => "compare-same",
        More => "compare-more",
        Less => "compare-less",
    }
}

message_ids! {
    /// Les jours du calendrier : numéros en paramètres, mots dans le
    /// catalogue. Seules les méthodes de dates de [`I18n`] les appellent.
    Calendar {
        DateLong => "date-long",
        DateShort => "date-short",
        WeekdayShort => "weekday-short",
        WeekdayLong => "weekday-long",
        DateMonth => "date-month",
        MonthName => "month-name",
        MonthYear => "month-year",
        MonthInitial => "month-initial",
        WeekdayDay => "weekday-day",
    }
}

impl Counted {
    /// Nom de la variable que le sélecteur du message lit.
    const fn variable(self) -> &'static str {
        match self {
            Counted::GamesCount
            | Counted::ChartOthers
            | Counted::OthersToday
            | Counted::OthersWeek
            | Counted::UnrecognizedPrograms
            | Counted::UnrecognizedWaiting
            | Counted::GameAllSessions
            | Counted::GameMoreSessions
            | Counted::FriendSessions
            | Counted::SessionWithFriends
            | Counted::SessionAlsoPlayingFriends
            | Counted::GameAllFriends
            | Counted::ProgramsDismissed
            | Counted::ProgramsStillDismissed
            | Counted::DismissedPrograms
            | Counted::SessionsDeleted
            | Counted::GamesDeleted
            | Counted::GamesDismissed
            | Counted::GamesDeletedPlaying
            | Counted::GamesMerged
            | Counted::GamesSplit
            | Counted::ChangesDone
            | Counted::SessionsStillDeleted
            | Counted::GamesStillDeleted
            | Counted::GamesStillDismissed
            | Counted::GamesStillMerged
            | Counted::GamesStillSplit
            | Counted::ChangesNotUndone => "count",
            Counted::SpokenHours => "hours",
            Counted::SpokenMinutes => "minutes",
        }
    }
}

templates! {
    /// Un texte à paramètres nommés : les paramètres font partie du type, donc un
    /// message du catalogue ne peut pas être appelé avec un paramètre en moins. Les
    /// valeurs arrivent déjà écrites (durée, heure, nom).
    pub Template<'a> {
        /// « depuis 20:12 », pour une session commencée aujourd'hui.
        LiveSince { time } => "live-since",
        /// « depuis le 13 oct., 10:16 », pour une session d'un autre jour.
        LiveSinceDate { date, time } => "live-since-date",
        /// `since` est le texte de [`Template::LiveSince`] ou de
        /// [`Template::LiveSinceDate`].
        LiveAria { game, duration, since } => "live-aria",
        UpdateAvailable { version } => "signal-update",
        UpdateInstall { version } => "update-install",
        ChartDay { date, duration } => "chart-day",
        ChartDayToday { date, duration } => "chart-day-today",
        /// Une barre découpée par jeu (#115) : `day` vient de
        /// [`Template::ChartDay`], `parts` de [`I18n::list`].
        ChartDayParts { day, parts } => "chart-day-parts",
        /// Une barre d'un seul morceau : « …, sur Astérie ».
        ChartDayOne { day, name } => "chart-day-one",
        /// Les deux derniers éléments d'une liste : « A et B ».
        ListAnd { items, last } => "list-and",
        /// Deux éléments qui ont chacun leurs virgules : « A ; B ».
        ListSemicolon { items, next } => "list-semicolon",
        NamedDuration { name, duration } => "named-duration",
        /// Le jeu en cours dans le menu de la zone de notification (lu aussi par
        /// l'agent) et le popover.
        TrayPlaying { name, duration } => "tray-playing",
        /// « 118 h avant le suivi ».
        GamesBefore { duration } => "games-before",
        /// Une ligne de l'onglet Jeux, pour un lecteur d'écran.
        GamesRowAria { name, duration, last } => "games-row-aria",
        GamesRowAriaBefore { name, duration, last, before } => "games-row-aria-before",
        /// « 2 sur 9 jeux » : `total` vient de [`Counted::GamesCount`], déjà
        /// accordé.
        GamesFound { shown, total } => "games-found",
        /// « Aucun jeu ne correspond à « donjon ». » : `query` arrive coupée.
        GamesNoMatch { query } => "games-no-match",
        /// « 13 oct. 2025 » : `date` vient de [`I18n::date_short`].
        DateWithYear { date, year } => "date-with-year",
        ChartWeekCurrent { date, duration } => "chart-week-current",
        /// « semaine du 30 novembre » : `date` vient de [`I18n::date_month`].
        WeekOf { date } => "week-of",
        /// « le 22 nov. », après un nom.
        DayOn { date } => "day-on",
        GameSince { date } => "game-since",
        /// `when` : « aujourd'hui », « jeudi », « le 22 nov. ».
        GameLast { when } => "game-last",
        GameOneSession { when } => "game-one-session",
        /// « Avant le suivi (Steam) ».
        GameBefore { launcher } => "game-before",
        GameBeforeTip { launcher } => "game-before-tip",
        /// « Ven. 4 déc. » avant la majuscule.
        SessionDay { weekday, date } => "session-day",
        /// `day` : « aujourd'hui », « vendredi 4 décembre » : le texte lu
        /// n'abrège rien.
        SessionAria { day, from, to, duration } => "session-aria",
        SessionAriaOngoing { day, from, duration } => "session-aria-ongoing",
        /// « avec Ada et Noé », après les heures d'une session : `names` vient
        /// de [`I18n::list`].
        SessionWith { names } => "session-with",
        SessionAlsoPlaying { names } => "session-also-playing",
        /// La même session, lue : `session` vient de [`Template::SessionAria`]
        /// ou de ses semblables, `with` de [`Template::SessionWith`] ou de
        /// [`Template::SessionAlsoPlaying`].
        SessionWithAria { session, with } => "session-with-aria",
        /// Un ami de la fiche, lu : « Ada, 4 sessions ensemble : 3 heures ».
        FriendAria { name, detail, duration } => "friend-aria",
        ChartMonthCurrent { date, duration } => "chart-month-current",
        /// « Calendrier, novembre 2026 » : `month` vient de
        /// [`I18n::month_year`].
        HistoryCalendar { month } => "history-calendar",
        HistoryDayFuture { date } => "history-day-future",
        HistoryDayUntracked { date } => "history-day-untracked",
        HistorySessionAria { name, from, to, duration } => "history-session-aria",
        HistorySessionAriaOngoing { name, from, duration } => "history-session-aria-ongoing",
        HistoryNoGamesYear { year } => "history-no-games-year",
        HistoryNoGamesYearCurrent { year } => "history-no-games-year-current",
        /// `date` : « 12 octobre 2026 ».
        HistoryTrackingSince { date } => "history-tracking-since",
        /// « Temps observé : 2 h 05 ».
        ProgramObserved { duration } => "program-observed",
        ProgramIsGameAria { name } => "program-is-game-aria",
        ProgramNotGameAria { name } => "program-not-game-aria",
        /// Les messages d'après une décision : `name` arrive coupé au milieu.
        ProgramDismissed { name } => "program-dismissed",
        ProgramMarkedGame { name } => "program-marked-game",
        ProgramRefused { name } => "program-refused",
        ProgramStillDismissed { name } => "program-still-dismissed",
        ProgramRestoreAria { name } => "program-restore-aria",
        /// Les messages d'après « Proposer de nouveau » : `name` arrive coupé
        /// au milieu.
        ProgramRestored { name } => "program-restored",
        ProgramRestoreRefused { name } => "program-restore-refused",
        /// Le lien du réglage « Programmes écartés », lu : `count` est son
        /// texte, « 3 programmes ».
        SettingsDismissedAria { count } => "settings-dismissed-aria",
        /// Après un export : `folder` est le nom du dossier choisi, `file`
        /// celui du fichier écrit.
        SettingsExportDoneJson { folder, file } => "settings-export-done-json",
        /// `count` : le nombre de fichiers écrits, deux au moins.
        SettingsExportDoneCsv { folder, count } => "settings-export-done-csv",
        SettingsExportFailed { folder } => "settings-export-failed",
        /// « Corriger Astérie » : le « … » de la fiche, lu (DESIGN.md, règle 21).
        GameCorrectAria { name } => "game-correct-aria",
        GameRenameAria { name } => "game-rename-aria",
        /// « Séparer Prototype Lumen » : `name` est le jeu absorbé.
        GameSplit { name } => "game-split",
        /// « Jeux fusionnés avec Astérie », au-dessus de la liste de « Séparer… ».
        GameSplitTitle { name } => "game-split-title",
        GameMergeTitle { name } => "game-merge-title",
        GameMergeAria { name } => "game-merge-aria",
        /// Le « … » d'une session, lu : `session` est la ligne telle qu'elle se lit.
        SessionActionsAria { session } => "session-actions-aria",
        /// Les messages d'après une correction : un nom de jeu y arrive coupé à 32
        /// caractères.
        GameDeleted { name } => "game-deleted",
        GameDeletedPlaying { name } => "game-deleted-playing",
        GameDismissed { name } => "game-dismissed",
        GameMerged { source, target } => "game-merged",
        GameSplitDone { name, target } => "game-split-done",
        GameRenameRefused { name } => "game-rename-refused",
        GameMergeRefused { source, target } => "game-merge-refused",
        GameSplitRefused { name, target } => "game-split-refused",
        GameDeleteRefused { name } => "game-delete-refused",
        GameDismissRefused { name } => "game-dismiss-refused",
        GameStillDeleted { name } => "game-still-deleted",
        GameStillDismissed { name } => "game-still-dismissed",
        /// Une fusion qu'« Annuler » ne défait pas exactement : « Séparer » le
        /// fait.
        GameMergedForGood { source, target } => "game-merged-for-good",
        GameStillMerged { name, target } => "game-still-merged",
        GameStillSplit { name, target } => "game-still-split",
    }
}

pub struct I18n {
    lang: Lang,
    hour_cycle: HourCycle,
    bundle: FluentBundle<FluentResource>,
}

impl Global for I18n {}

impl I18n {
    pub fn new(lang: Lang) -> I18n {
        let (tag, source) = match lang {
            Lang::Fr => ("fr", FR),
            Lang::En => ("en", EN),
        };
        let id: LanguageIdentifier = tag.parse().expect("code de langue valide");
        let mut bundle = FluentBundle::new(vec![id]);
        // Sans les marques d'isolation bidirectionnelle : elles s'afficheraient
        // comme des carrés dans une fonte qui ne les connaît pas.
        bundle.set_use_isolating(false);
        bundle
            .add_resource(parse(tag, source))
            .expect("identifiants de textes uniques");
        I18n {
            lang,
            hour_cycle: HourCycle::H24,
            bundle,
        }
    }

    pub fn text(&self, message: Text) -> String {
        self.format(message.id(), None)
    }

    pub fn template(&self, message: Template) -> String {
        self.format(message.id(), Some(&message.args()))
    }

    /// Une liste écrite : « A, B et C ».
    pub fn list(&self, items: &[String]) -> String {
        match items {
            [] => String::new(),
            [only] => only.clone(),
            [first @ .., last] => self.template(Template::ListAnd {
                items: &first.join(", "),
                last,
            }),
        }
    }

    /// Une suite d'éléments qui ont chacun leurs virgules : « A ; B ; C ».
    pub fn list_semicolon(&self, items: &[String]) -> String {
        let mut items = items.iter();
        let first = items.next().cloned().unwrap_or_default();
        items.fold(first, |done, next| {
            self.template(Template::ListSemicolon { items: &done, next })
        })
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// Un jour du calendrier, en toutes lettres : « vendredi 4 décembre ».
    pub fn date_long(&self, day: Date) -> String {
        self.calendar(Calendar::DateLong, day, true)
    }

    /// Les heures d'horloge au format du système, 24 heures à défaut.
    pub fn with_hour_cycle(self, hour_cycle: HourCycle) -> I18n {
        I18n { hour_cycle, ..self }
    }

    /// Heure d'horloge : « 20:12 », ou « 8:12 PM » quand le système compte
    /// sur 12 heures, avec une espace insécable avant AM et PM (la fine
    /// U+202F manque aux fontes, voir `NBSP`).
    pub fn clock_time(&self, at: DateTime) -> String {
        match self.hour_cycle {
            HourCycle::H24 => format!("{:02}:{:02}", at.hour(), at.minute()),
            HourCycle::H12 => {
                let hour = match at.hour() % 12 {
                    0 => 12,
                    hour => hour,
                };
                let period = if at.hour() < 12 { "AM" } else { "PM" };
                format!("{hour}:{:02}{NBSP}{period}", at.minute())
            }
        }
    }

    /// Un jour du calendrier, abrégé : « 13 oct. », « Oct 13 ».
    pub fn date_short(&self, day: Date) -> String {
        self.calendar(Calendar::DateShort, day, false)
    }

    /// Un jour abrégé, avec son année si ce n'est pas celle de `today` :
    /// « 22 nov. », « 24 oct. 2025 ».
    pub fn date_short_from(&self, day: Date, today: Date) -> String {
        if day.year() == today.year() {
            self.date_short(day)
        } else {
            self.template(Template::DateWithYear {
                date: &self.date_short(day),
                year: &day.year().to_string(),
            })
        }
    }

    /// Le jour d'une dernière session, vu de `today` : « aujourd'hui »,
    /// « hier », « jeudi » dans les six derniers jours, sinon « 22 nov. », et
    /// « 24 oct. 2025 » une autre année.
    pub fn day_from(&self, day: Date, today: Date) -> String {
        let days_ago = (today - day).get_days();
        match days_ago {
            0 => self.text(Text::DayToday),
            1 => self.text(Text::DayYesterday),
            2..=6 => {
                let mut args = FluentArgs::new();
                args.set("weekday", i64::from(day.weekday().to_monday_one_offset()));
                self.format(Calendar::WeekdayLong.id(), Some(&args))
            }
            _ => self.date_short_from(day, today),
        }
    }

    /// Un jour du mois, sans jour de la semaine : « 30 novembre ».
    pub fn date_month(&self, day: Date) -> String {
        self.calendar(Calendar::DateMonth, day, false)
    }

    /// Le jour d'une dernière session dans une phrase : « dernière session
    /// aujourd'hui », « … jeudi », « … le 22 nov. ».
    pub fn day_phrase(&self, day: Date, today: Date) -> String {
        match (today - day).get_days() {
            0 => self.text(Text::DayTodayPhrase),
            1 => self.text(Text::DayYesterdayPhrase),
            2..=6 => self.day_from(day, today),
            _ => self.template(Template::DayOn {
                date: &self.day_from(day, today),
            }),
        }
    }

    /// Le jour de la semaine, abrégé : « lun. », « Mon ».
    pub fn weekday_short(&self, day: Date) -> String {
        let mut args = FluentArgs::new();
        args.set("weekday", i64::from(day.weekday().to_monday_one_offset()));
        self.format(Calendar::WeekdayShort.id(), Some(&args))
    }

    /// Le mois et l'année : « novembre 2026 », « November 2026 ».
    pub fn month_year(&self, day: Date) -> String {
        let mut args = FluentArgs::new();
        args.set("month", i64::from(day.month()));
        args.set("year", day.year().to_string());
        self.format(Calendar::MonthYear.id(), Some(&args))
    }

    /// Le nom du mois : « novembre », « November ».
    pub fn month_name(&self, day: Date) -> String {
        self.calendar(Calendar::MonthName, day, false)
    }

    /// L'initiale du mois, sous sa barre : « N ».
    pub fn month_initial(&self, day: Date) -> String {
        self.calendar(Calendar::MonthInitial, day, false)
    }

    /// Le jour de la semaine abrégé et son numéro : « lun. 30 », « Mon 30 ».
    pub fn weekday_day(&self, day: Date) -> String {
        self.calendar(Calendar::WeekdayDay, day, true)
    }

    fn calendar(&self, message: Calendar, day: Date, with_weekday: bool) -> String {
        let mut args = FluentArgs::new();
        if with_weekday {
            args.set("weekday", i64::from(day.weekday().to_monday_one_offset()));
        }
        args.set("day", i64::from(day.day()));
        args.set("month", i64::from(day.month()));
        self.format(message.id(), Some(&args))
    }

    /// Un texte accordé : « 0 jeu », « 1 jeu », « 2 jeux ».
    pub fn count(&self, message: Counted, n: u64) -> String {
        let mut args = FluentArgs::new();
        args.set(message.variable(), n);
        args.set("number", number(n, self.lang));
        self.format(message.id(), Some(&args))
    }

    /// Un écart, qui nomme la période d'avant : « 2 h 25 de plus que la
    /// semaine dernière à ce stade », « Autant qu'en octobre ». `spoken`
    /// écrit la durée pour un lecteur d'écran.
    pub fn compare(&self, gap: Gap, spoken: bool) -> String {
        let previous = gap.against.period;
        let (message, duration) = match gap.compare {
            Compare::Same => (CompareMessage::Same, None),
            Compare::More(d) => (CompareMessage::More, Some(d)),
            Compare::Less(d) => (CompareMessage::Less, Some(d)),
        };
        let mut args = FluentArgs::new();
        let period = match previous.kind {
            PeriodKind::Week => "week",
            PeriodKind::Month => "month",
            PeriodKind::Year => "year",
        };
        args.set("period", period);
        args.set("current", if gap.against.is_stage() { "yes" } else { "no" });
        args.set("month", i64::from(previous.first.month()));
        args.set("year", previous.first.year().to_string());
        if let Some(d) = duration {
            let written = if spoken {
                self.duration_spoken(d)
            } else {
                self.duration(d)
            };
            args.set("duration", written);
        }
        self.format(message.id(), Some(&args))
    }

    /// « et 3 autres jeux en 2026 » : les jeux de l'année sous les cinq
    /// premiers.
    pub fn count_in_year(&self, n: u64, year: i16) -> String {
        let mut args = FluentArgs::new();
        args.set("count", n);
        args.set("number", number(n, self.lang));
        args.set("year", year.to_string());
        self.format(CountedYear::OthersYear.id(), Some(&args))
    }

    /// « vu 4 fois depuis le 28 nov. » : la première session d'un
    /// programme, écrite court, avec son année si ce n'est pas celle de
    /// `today`.
    pub fn program_seen(&self, sightings: u32, first: Date, today: Date) -> String {
        let date = self.date_short_from(first, today);
        let mut args = FluentArgs::new();
        args.set("count", sightings);
        args.set("number", number(u64::from(sightings), self.lang));
        args.set("date", date);
        self.format(CountedDate::ProgramSeen.id(), Some(&args))
    }

    /// Durée écrite, comme l'écran l'affiche : « 2 h 05 », « 41 min », « moins
    /// de 1 min », « 0 min ». Seul « moins de » est un mot de catalogue : une
    /// durée n'a pas d'autre texte.
    pub fn duration(&self, duration: Duration) -> String {
        duration_text(duration, self.lang, &self.text(Text::DurationLessThan))
    }

    /// Durée lue par un lecteur d'écran : « 1 heure 24 minutes », « moins
    /// d'une minute ». Le choix du message suit la durée, les mots et les
    /// accords viennent du catalogue.
    pub fn duration_spoken(&self, duration: Duration) -> String {
        match DurationParts::of(duration) {
            DurationParts::Zero => self.count(Counted::SpokenMinutes, 0),
            DurationParts::UnderMinute => self.text(Text::DurationUnderMinute),
            DurationParts::Minutes(minutes) => self.count(Counted::SpokenMinutes, minutes),
            DurationParts::HoursMinutes { hours, minutes: 0 } => {
                self.count(Counted::SpokenHours, hours)
            }
            DurationParts::HoursMinutes { hours, minutes } => format!(
                "{} {}",
                self.count(Counted::SpokenHours, hours),
                self.count(Counted::SpokenMinutes, minutes)
            ),
        }
    }

    fn format(&self, id: &str, args: Option<&FluentArgs>) -> String {
        let pattern = self
            .bundle
            .get_message(id)
            .and_then(|message| message.value());
        let Some(pattern) = pattern else {
            debug_assert!(false, "message {id} absent du catalogue");
            return id.to_owned();
        };
        let mut errors = Vec::new();
        let text = self.bundle.format_pattern(pattern, args, &mut errors);
        debug_assert!(errors.is_empty(), "{id} : {errors:?}");
        text.into_owned()
    }
}

fn parse(tag: &str, source: &str) -> FluentResource {
    FluentResource::try_new(source.to_owned())
        .unwrap_or_else(|(_, errors)| panic!("catalogue {tag} invalide : {errors:?}"))
}

#[cfg(test)]
mod tests;
