# Temps de Jeu texts in English. Plural forms are written here with Fluent
# selectors. The space between a number and its word is a U+00A0 written in
# this file (DESIGN.md, rule 22) ; the number arrives already written,
# thousands included (tdj_core::format::number).

app-name = Temps de Jeu

nav-label = Main navigation
tab-home = Home
tab-history = History
tab-games = Games
tab-settings = Settings

# Duration read by a screen reader ; the screen itself shows "2 h 05".
duration-spoken-under-minute = less than a minute

# $count picks the plural form, $number is the number as written.
games-count =
    { $count ->
        [one] { $number } game
       *[other] { $number } games
    }

duration-spoken-hours =
    { $hours ->
        [one] { $number } hour
       *[other] { $number } hours
    }

duration-spoken-minutes =
    { $minutes ->
        [one] { $number } minute
       *[other] { $number } minutes
    }

# Home
home-today = Today
home-week = This week
home-top = Most played
home-chart = Play time per day this week
chart-hours-caption = Per day, in hours
home-today-games = Games played today
home-no-games = No games played this week yet.
home-collapse = Show fewer

others-today =
    { $count ->
        [one] and { $number } other game
       *[other] and { $number } other games
    }

others-week =
    { $count ->
        [one] and { $number } other game this week
       *[other] and { $number } other games this week
    }

others-year =
    { $count ->
        [one] and { $number } other game in { $year }
       *[other] and { $number } other games in { $year }
    }

# Gap with the period before; $period: week, month or year; $current: yes when
# the period compared is under way, stopped at the same day and hour; $month
# (1 to 12) and $year name the period before.
compare-same =
    { $period ->
        [week] { $current ->
            [yes] Same as last week at this point
           *[no] Same as the week before
        }
        [month] { $current ->
            [yes] Same as in { month-name } at this point
           *[no] Same as in { month-name }
        }
       *[year] { $current ->
            [yes] Same as in { $year } at this point
           *[no] Same as in { $year }
        }
    }
compare-more =
    { $period ->
        [week] { $current ->
            [yes] { $duration } more than last week at this point
           *[no] { $duration } more than the week before
        }
        [month] { $current ->
            [yes] { $duration } more than in { month-name } at this point
           *[no] { $duration } more than in { month-name }
        }
       *[year] { $current ->
            [yes] { $duration } more than in { $year } at this point
           *[no] { $duration } more than in { $year }
        }
    }
compare-less =
    { $period ->
        [week] { $current ->
            [yes] { $duration } less than last week at this point
           *[no] { $duration } less than the week before
        }
        [month] { $current ->
            [yes] { $duration } less than in { month-name } at this point
           *[no] { $duration } less than in { month-name }
        }
       *[year] { $current ->
            [yes] { $duration } less than in { $year } at this point
           *[no] { $duration } less than in { $year }
        }
    }

# First launch : the same screen, at zero, and what will fill it.
ready-title = All set
ready-no-setup = No setup needed.
ready-play = Launch a game as usual.
ready-clock = Play time shows up here within a minute, on its own.
ready-privacy = Play time stays on this computer.

unrecognized-waiting =
    { $count ->
        [one] { $number } unrecognized program needs an answer
       *[other] { $number } unrecognized programs need an answer
    }

# The "Now playing" strip, always there.
live-now = Now playing
live-since = since { $time }
live-since-date = since { $date }, { $time }
live-aria = Now playing: { $game }, { $duration }, { $since }
live-idle-title = Tracking on
live-idle-detail = No game running
live-idle-aria = Tracking on: no game running
live-lost-title = Tracking stopped
live-lost-detail = Play time isn't being measured
live-lost-aria = Tracking stopped: play time isn't being measured
# The agent keeps tracking, but this window can't show it: different protocol.
live-mismatch-detail = Restart Temps de Jeu to show it here
live-mismatch-aria = Tracking on: restart Temps de Jeu to show it here
popover-lost-detail = Time not measured
popover-mismatch-detail = Restart Temps de Jeu
popover-today-unknown = unavailable

# Written duration : "less than 1 min" is written "less than" 1 "min".
duration-less-than = less than

# Discreet signals in the window.
unrecognized-programs =
    { $count ->
        [one] { $number } unrecognized program
       *[other] { $number } unrecognized programs
    }
signal-degraded = Less precise measurement on this system
signal-degraded-tip = This system doesn't report which window is in front. Time counts while the game is running, except when idle.
signal-autostart = Launch at startup turned off
signal-update = Version { $version } available
# The button that takes its place once the version is downloaded.
update-install = Install version { $version }
update-refused = The update couldn’t be installed. The current version still works.

# Dates : $weekday from 1 (Monday) to 7, $day, $month from 1 to 12.
weekday-short =
    { $weekday ->
        [1] Mon
        [2] Tue
        [3] Wed
        [4] Thu
        [5] Fri
        [6] Sat
       *[7] Sun
    }
date-short =
    { $month ->
        [1] Jan
        [2] Feb
        [3] Mar
        [4] Apr
        [5] May
        [6] Jun
        [7] Jul
        [8] Aug
        [9] Sep
        [10] Oct
        [11] Nov
       *[12] Dec
    } { $day }
date-long =
    { $weekday ->
        [1] Monday
        [2] Tuesday
        [3] Wednesday
        [4] Thursday
        [5] Friday
        [6] Saturday
       *[7] Sunday
    }, { $month ->
        [1] January
        [2] February
        [3] March
        [4] April
        [5] May
        [6] June
        [7] July
        [8] August
        [9] September
        [10] October
        [11] November
       *[12] December
    } { $day }

# Week chart : "Friday, December 4: 4 h 40".
chart-day = { $date }: { $duration }
chart-day-today = { $date }: { $duration } (today)
# The sign of "less than 1 min" in the chart, where "less than" does not fit.
chart-less-than = <
named-duration = { $name }: { $duration }
# Bar split by game: “Friday, December 4: 4 h 40, including Astérie: 2 h 46 and
# Orbite basse: 1 h 54”; “3 other games” for the grey part.
chart-day-parts = { $day }, including { $parts }
chart-day-one = { $day }, on { $name }
list-and = { $items } and { $last }
list-semicolon = { $items }; { $next }
chart-others =
    { $count ->
        [one] { $number } other game
       *[other] { $number } other games
    }

# Unrecognized programs screen (FR-021).
unrecognized-title = Unrecognized programs
unrecognized-intro = An unrecognized program doesn’t count in any statistics. “It’s a game” adds its observed time to the statistics. “Not a game” erases that time, and the program is no longer suggested.
unrecognized-empty = No unrecognized programs for now.
program-observed = Observed time: { $duration }
# First session of a program: $date is written short ("Nov 28"), with its year when it is not this year.
program-seen =
    { $count ->
        [one] seen once, on { $date }
       *[other] seen { $number } times since { $date }
    }
program-is-game = It’s a game
program-not-game = Not a game
program-is-game-aria = It’s a game: { $name }
program-not-game-aria = Not a game: { $name }
# Messages after a decision; $name is cut in the middle.
program-dismissed = { $name } won’t be suggested again. Observed time erased.
programs-dismissed =
    { $count ->
        [one] { $number } program won’t be suggested again. Observed time erased.
       *[other] { $number } programs won’t be suggested again. Observed time erased.
    }
program-marked-game = { $name } is now a game. Observed time added to the statistics.
program-refused = { $name } is still in the list: the decision couldn’t be saved.
# After an undo: what didn’t come back to the list.
program-still-dismissed = { $name } is still dismissed: the undo didn’t go through.
programs-still-dismissed =
    { $count ->
        [one] { $number } program is still dismissed: the undo didn’t go through.
       *[other] { $number } programs are still dismissed: the undo didn’t go through.
    }
# The message's button: "Undo all" as soon as several actions are within the delay.
message-undo = Undo
message-undo-all = Undo all

# Dismissed programs screen (FR-024), under Settings.
dismissed-title = Dismissed programs
dismissed-intro = These programs are no longer suggested and nothing is measured about them. Only their name is kept. “Suggest again” brings them back to the unrecognized programs the next time they run.
dismissed-empty = No dismissed programs. A program marked “Not a game” will appear here.
program-restore = Suggest again
program-restore-aria = Suggest again: { $name }
# After “Suggest again”: $name is cut in the middle. Nothing can be undone: the agent hands it back to the unrecognized programs, where it shows up the next time it runs.
program-restored = { $name } will be suggested again the next time it runs.
program-restore-refused = { $name } is still dismissed: the request couldn’t be saved.

# Notification area: the icon's menu (also read by the agent) and the popover.
tray-open = Open Temps de Jeu
tray-quit = Quit and stop tracking
tray-idle = Tracking on: no game running
tray-playing = Now playing: { $name }, { $duration }

# Games tab (FR-013).
games-sort-label = Sort by
games-sort-time = Play time
games-sort-last = Last session
games-column-game = Game
games-empty = No games yet. The first recognized game will appear here. No setup needed.
games-never = None
# "118 h before tracking": time imported from launchers, kept apart.
games-before = { $duration } before tracking
# What a screen reader reads for a row.
games-row-aria = { $name }, { $duration }, last session: { $last }
games-row-aria-before = { $name }, { $duration }, last session: { $last }, { $before } before tracking
# Search field of the Games tab: placeholder and accessible name.
games-search-label = Search games
# The cross in the field.
search-clear = Clear search
# "2 of 9 games": $total already agrees in number (games-count).
games-found = { $shown } of { $total }
# Search without results; $query is cut at 24 characters.
games-no-match = No games match "{ $query }".
games-show-all = Show all games

# Day of a last session: today, yesterday, the weekday within the last six
# days, otherwise the date.
day-today = Today
day-yesterday = Yesterday
weekday-long =
    { $weekday ->
        [1] Monday
        [2] Tuesday
        [3] Wednesday
        [4] Thursday
        [5] Friday
        [6] Saturday
       *[7] Sunday
    }
date-with-year = { $date }, { $year }

# Game page.
game-play-time = Play time
game-play-time-tip = Active time: game in the foreground, with input in the last 5 minutes.
game-play-time-tip-degraded = Active time: game running, with input in the last 5 minutes. This system does not report which window is in the foreground.
game-sessions = Sessions
game-average = Average session
game-open = Game open
game-open-tip = Time the game stayed open, breaks included.
game-before = Before tracking ({ $launcher })
game-before-tip = Time counted by { $launcher } before tracking started.
game-no-session = No sessions since tracking started. New ones will appear here.
game-chart-weeks = Play time per week
game-chart-days = Play time per day this week
game-group-label = Group by
game-group-days = Days
game-group-weeks = Weeks
game-ongoing = ongoing
# Line under the name: "Steam · tracked since Oct 12, 2026 · last session today".
game-since = tracked since { $date }
game-last = last session { $when }
game-one-session = one session, { $when }
# A day written as a date ("Nov 22") takes "on" after a noun: "last session on Nov 22".
day-on = on { $date }
# Day of a session on the game page: "Fri, Dec 4".
session-day = { $weekday }, { $date }
session-aria = { $day }, { $from } to { $to }: { $duration }
session-aria-ongoing = { $day }, since { $from }, ongoing: { $duration }
# Friends seen in the same lobby or on the same server, after the hours: “with Ada and Noé”.
session-with = with { $names }
# Past three friends; the tooltip names them.
session-with-friends =
    { $count ->
        [one] with { $number } friend
       *[other] with { $number } friends
    }
# Friends on the game at the same time, when nothing says whether they were in the same match: “also playing: Ada and Noé”.
session-also-playing = also playing: { $names }
# Past three friends; the tooltip names them.
session-also-playing-friends =
    { $count ->
        [one] also playing: { $number } friend
       *[other] also playing: { $number } friends
    }
session-with-aria = { $session }, { $with }
# Friends seen on this game.
game-friends = Friends
friend-sessions =
    { $count ->
        [one] { $number } session together
       *[other] { $number } sessions together
    }
# Expands a game's friends.
game-all-friends =
    { $count ->
        [one] The friend
       *[other] All { $number } friends
    }
friend-possible = playing at the same time
friend-possible-tip = The game doesn’t say whether you were in the same match.
friend-aria = { $name }, { $detail }: { $duration }
game-all-sessions =
    { $count ->
        [one] The session
       *[other] All { $number } sessions
    }
game-more-sessions =
    { $count ->
        [one] { $number } more session
       *[other] { $number } more sessions
    }

# Fix menu of a game's page (FR-022, FR-023, FR-025, FR-026).
game-rename = Rename
game-rename-aria = Rename { $name }
game-correct = Fix
game-correct-aria = Fix { $name }
game-merge = Merge into…
game-split = Split { $name }
# More than three merged games: one entry opens their list.
game-split-many = Split…
game-split-title = Games merged into { $name }
game-not-game-tip = Detected by mistake: erases its sessions; it won’t be tracked anymore.
game-delete = Delete game
game-delete-tip = Erases its history; it will be tracked again the next time it runs.
game-name-label = Game name
game-merge-title = Merge { $name } into
game-merge-caption = The chosen game keeps its name and cover.
game-merge-aria = Merge { $name } into another game
merge-list = Games
session-actions = Session actions
session-actions-aria = Session actions: { $session }
session-delete = Delete session
# Messages after a fix; a game name is cut at 32 characters.
session-deleted = Session deleted.
sessions-deleted =
    { $count ->
        [one] { $number } session deleted.
       *[other] { $number } sessions deleted.
    }
game-deleted = { $name } deleted with its history. It will be tracked again the next time it runs.
game-deleted-playing = { $name } deleted with its history. Its current session restarts from zero.
games-deleted =
    { $count ->
        [one] { $number } game deleted with its history. It will be tracked again the next time it runs.
       *[other] { $number } games deleted with their history. They will be tracked again the next time they run.
    }
# Several games deleted within the window, the running one among them.
games-deleted-playing =
    { $count ->
        [one] { $number } game deleted with its history. Its current session restarts from zero.
       *[other] { $number } games deleted with their history. The running one restarts from zero; the others will be tracked again the next time they run.
    }
game-dismissed = { $name } is no longer tracked. Sessions erased.
games-dismissed =
    { $count ->
        [one] { $number } game is no longer tracked. Sessions erased.
       *[other] { $number } games are no longer tracked. Sessions erased.
    }
changes-done =
    { $count ->
        [one] { $number } change made.
       *[other] { $number } changes made.
    }
game-merged = { $source } merged into { $target }.
# Merging a game that had already absorbed others: “Undo” wouldn’t undo it exactly.
game-merged-for-good = { $source } merged into { $target }. “Split”, in Fix, undoes it.
games-merged =
    { $count ->
        [one] { $number } game merged.
       *[other] { $number } games merged.
    }
game-split-done = { $name } and { $target } are separate again.
games-split-done =
    { $count ->
        [one] { $number } game split off.
       *[other] { $number } games split off.
    }
# What didn’t happen.
game-rename-refused = { $name } keeps its name: the change couldn’t be saved.
game-merge-refused = { $source } wasn’t merged into { $target }: the request couldn’t be saved.
game-split-refused = { $name } is still merged into { $target }: the request couldn’t be saved.
session-delete-refused = The session wasn’t deleted: the request couldn’t be saved.
game-delete-refused = { $name } wasn’t deleted: the request couldn’t be saved.
game-dismiss-refused = { $name } is still tracked: the request couldn’t be saved.
session-still-deleted = The session is still deleted: the undo didn’t go through.
game-still-deleted = { $name } is still deleted: the undo didn’t go through.
game-still-dismissed = { $name } is still dismissed: the undo didn’t go through.
game-still-merged = { $name } is still merged into { $target }: the undo didn’t go through.
game-still-split = { $name } is still separate from { $target }: the undo didn’t go through.
sessions-still-deleted =
    { $count ->
        [one] { $number } session is still deleted: the undo didn’t go through.
       *[other] { $number } sessions are still deleted: the undo didn’t go through.
    }
games-still-deleted =
    { $count ->
        [one] { $number } game is still deleted: the undo didn’t go through.
       *[other] { $number } games are still deleted: the undo didn’t go through.
    }
games-still-dismissed =
    { $count ->
        [one] { $number } game is still dismissed: the undo didn’t go through.
       *[other] { $number } games are still dismissed: the undo didn’t go through.
    }
games-still-merged =
    { $count ->
        [one] { $number } game is still merged: the undo didn’t go through.
       *[other] { $number } games are still merged: the undo didn’t go through.
    }
games-still-split =
    { $count ->
        [one] { $number } game is still separate: the undo didn’t go through.
       *[other] { $number } games are still separate: the undo didn’t go through.
    }
changes-not-undone =
    { $count ->
        [one] { $number } change is still in place: the undo didn’t go through.
       *[other] { $number } changes are still in place: the undo didn’t go through.
    }
week-of = week of { $date }
chart-week-current = { $date }: { $duration } (this week)
chart-weeks-hours-caption = In hours
date-month =
    { $month ->
        [1] January
        [2] February
        [3] March
        [4] April
        [5] May
        [6] June
        [7] July
        [8] August
        [9] September
        [10] October
        [11] November
       *[12] December
    } { $day }
day-today-phrase = today
day-yesterday-phrase = yesterday

# Settings.
settings-internet = Internet access
settings-internet-use = Used to fetch covers and official names, without asking for them again once received, and to find and download updates. With access off, tracking and statistics work as before; covers and names already received are kept, new games don’t get any, and no update is shown.
# FR-034: what the services queried see.
settings-internet-privacy = No request contains play time or any personal identifier; requests for covers and names contain only what identifies the game. All requests go through the Temps de Jeu relay, so Steam and GOG never see this computer’s IP address. GitHub sees it only when an update is downloaded, and learns nothing about games. The relay sees that address and the requested game but keeps nothing; its host keeps both in its technical logs for at most a day.
settings-internet-still-on = Internet access is still on: the change couldn’t be saved.
settings-internet-still-off = Internet access is still off: the change couldn’t be saved.
settings-export = Export history
settings-export-use = All sessions (game, start, end, play time, game open) and time from before tracking.
settings-export-nothing = Nothing to export yet.
settings-export-csv-aria = Export history as CSV
settings-export-json-aria = Export history as JSON
# The button that confirms the chosen folder, in the system picker.
settings-export-pick = Export here
settings-export-done-json = History exported to { $folder }: { $file }.
settings-export-done-csv = History exported to { $folder }: { $count } CSV files.
settings-export-failed = The history couldn’t be written to { $folder }: nothing was exported.
settings-export-unreadable = The history couldn’t be read: nothing was exported.
settings-export-no-picker = The folder picker couldn’t open: nothing was exported.
settings-wipe = Erase all data
settings-wipe-what = Games and history, time from before tracking, corrections, unrecognized and dismissed programs.
settings-wipe-kept = Settings are kept.
settings-wipe-nothing = Nothing to erase yet.
settings-wipe-button = Erase all…
# The app’s only confirmation dialog (FR-026).
wipe-title = Erase all data?
wipe-what = This erases every game with its history (including time from before tracking) and its corrections, plus unrecognized programs and the list of dismissed programs.
wipe-kept = Settings are kept. Tracking continues; a running game’s session restarts from zero.
wipe-final = This can’t be undone.
wipe-cancel = Cancel
wipe-confirm = Erase all
wipe-done = All data has been erased.
wipe-refused = Nothing was erased: the request couldn’t be saved.
settings-dismissed = Programs marked “Not a game”.
settings-dismissed-none = None
settings-dismissed-aria = Dismissed programs: { $count }
dismissed-programs =
    { $count ->
        [one] { $number } program
       *[other] { $number } programs
    }

# History (FR-012).
history-period-label = Period
history-week = Week
history-month = Month
history-year = Year
history-prev-week = Previous week
history-next-week = Next week
history-prev-month = Previous month
history-next-month = Next month
history-prev-year = Previous year
history-next-year = Next year
history-total = Play time
history-chart-days = Play time per day
history-chart-months = Play time per month
history-months-caption = Per month, in hours
# The legend of the calendar shades, read as one.
history-scale = Scale: from less to more play time
history-less = Less
history-more = More
history-no-session-today = No sessions today yet.
history-no-session-day = No sessions that day.
# $month: "November 2026".
history-calendar = Calendar, { $month }
# A calendar day without a value.
history-day-future = { $date }, upcoming
history-day-untracked = { $date }, before tracking started
chart-month-current = { $date }: { $duration } (this month)
# A session of the chosen day, for a screen reader.
history-session-aria = { $name }, { $from } to { $to }: { $duration }
history-session-aria-ongoing = { $name }, since { $from }, ongoing: { $duration }
history-no-games-year = No games played in { $year }.
history-no-games-year-current = No games played in { $year } yet.
# $date: "October 12, 2026".
history-tracking-since = Tracking started on { $date }.
month-name =
    { $month ->
        [1] January
        [2] February
        [3] March
        [4] April
        [5] May
        [6] June
        [7] July
        [8] August
        [9] September
        [10] October
        [11] November
       *[12] December
    }
month-year = { month-name } { $year }
# Under the bar of a month, in the twelve bars of the year.
month-initial =
    { $month ->
        [1] J
        [2] F
        [3] M
        [4] A
        [5] M
        [6] J
        [7] J
        [8] A
        [9] S
        [10] O
        [11] N
       *[12] D
    }
# Under the bar of a weekday: "Mon 30".
weekday-day = { weekday-short } { $day }
