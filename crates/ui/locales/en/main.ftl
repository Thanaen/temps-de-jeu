# Temps de Jeu texts in English.

app-name = Temps de Jeu

nav-label = Main navigation
tab-home = Home
tab-history = History
tab-games = Games
tab-settings = Settings

# $count picks the plural form, $number is the number already written with its
# thousands separators (tdj_core::format::number).
games-count =
    { $count ->
        [one] { $number } game
       *[other] { $number } games
    }
