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
home-no-games = No game played this week yet.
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

# Gap with last week, stopped at the same day and hour.
compare-same = Same as last week at this point
compare-more = { $duration } more than last week at this point
compare-less = { $duration } less than last week at this point

# First launch : the same screen, at zero, and what will fill it.
ready-title = All set
ready-no-setup = No setup needed.
ready-play = Launch a game as usual.
ready-clock = Play time shows up here within a minute, with nothing to do.
ready-privacy = Play time stays on this computer.
ready-aria = First launch

unrecognized-waiting =
    { $count ->
        [one] { $number } unrecognized program is waiting for an answer
       *[other] { $number } unrecognized programs are waiting for an answer
    }

# The "Now playing" strip, always there.
live-now = Now playing
live-since = since { $time }
live-aria = Now playing: { $game }, { $duration }, since { $time }
live-idle-title = Tracking on
live-idle-detail = No game running
live-idle-aria = Tracking on: no game running
live-lost = Tracking stopped

# Written duration : "less than 1 min" is written "less than" 1 "min".
duration-less-than = less than

# Discreet signals in the window.
unrecognized-programs =
    { $count ->
        [one] { $number } unrecognized program
       *[other] { $number } unrecognized programs
    }
signal-degraded = Less precise measurement on this system
signal-degraded-tip = This system does not say which window is in the foreground. Time counts while the game runs, outside idle periods.
signal-autostart = Launch at startup turned off
signal-update = Version { $version } available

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
chart-under-minute = < 1 min
named-duration = { $name }: { $duration }

# Unrecognized programs screen, until it has its content.
unrecognized-title = Unrecognized programs
