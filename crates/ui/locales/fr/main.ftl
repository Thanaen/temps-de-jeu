# Textes de Temps de Jeu en français. Les accords (0 et 1 au singulier) sont
# écrits ici avec les sélecteurs de Fluent. L'espace entre un nombre et son
# mot est une U+00A0 écrite dans ce fichier (DESIGN.md, règle 22) ; le nombre
# arrive déjà écrit, milliers compris (tdj_core::format::number).

app-name = Temps de Jeu

nav-label = Navigation principale
tab-home = Accueil
tab-history = Historique
tab-games = Jeux
tab-settings = Réglages

# Durée lue par un lecteur d'écran ; l'écran, lui, affiche « 2 h 05 ».
duration-spoken-under-minute = moins d’une minute

# $count choisit l'accord, $number est le nombre écrit.
games-count =
    { $count ->
        [one] { $number } jeu
       *[other] { $number } jeux
    }

duration-spoken-hours =
    { $hours ->
        [one] { $number } heure
       *[other] { $number } heures
    }

duration-spoken-minutes =
    { $minutes ->
        [one] { $number } minute
       *[other] { $number } minutes
    }
