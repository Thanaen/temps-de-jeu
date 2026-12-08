# Textes de Temps de Jeu en français. Les espaces insécables (U+00A0) s'écrivent
# ici et nulle part ailleurs (DESIGN.md, règle 22).

app-name = Temps de Jeu

nav-label = Navigation principale
tab-home = Accueil
tab-history = Historique
tab-games = Jeux
tab-settings = Réglages

# $count sert à choisir l'accord (0 et 1 au singulier), $number est le nombre
# déjà écrit avec ses milliers (tdj_core::format::number).
games-count =
    { $count ->
        [one] { $number } jeu
       *[other] { $number } jeux
    }
