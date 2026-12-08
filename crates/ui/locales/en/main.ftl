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
