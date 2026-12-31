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

# Accueil
home-today = Aujourd’hui
home-week = Cette semaine
home-top = Les plus joués
home-chart = Temps de jeu par jour cette semaine
chart-hours-caption = Par jour, en heures
home-today-games = Jeux joués aujourd’hui
home-no-games = Aucun jeu lancé cette semaine pour l’instant.
home-collapse = Réduire la liste

others-today =
    { $count ->
        [one] et { $number } autre jeu
       *[other] et { $number } autres jeux
    }

others-week =
    { $count ->
        [one] et { $number } autre jeu cette semaine
       *[other] et { $number } autres jeux cette semaine
    }

others-year =
    { $count ->
        [one] et { $number } autre jeu en { $year }
       *[other] et { $number } autres jeux en { $year }
    }

# Écart avec la période d’avant ; $period : week, month ou year ; $current :
# yes si la période comparée est en cours, arrêtée au même jour et à la même
# heure ; $month (1 à 12) et $year nomment la période d’avant.
compare-same =
    { $period ->
        [week] { $current ->
            [yes] Autant que la semaine dernière à ce stade
           *[no] Autant que la semaine précédente
        }
        [month] { $current ->
            [yes] Autant qu’en { month-name } à ce stade
           *[no] Autant qu’en { month-name }
        }
       *[year] { $current ->
            [yes] Autant qu’en { $year } à ce stade
           *[no] Autant qu’en { $year }
        }
    }
compare-more =
    { $period ->
        [week] { $current ->
            [yes] { $duration } de plus que la semaine dernière à ce stade
           *[no] { $duration } de plus que la semaine précédente
        }
        [month] { $current ->
            [yes] { $duration } de plus qu’en { month-name } à ce stade
           *[no] { $duration } de plus qu’en { month-name }
        }
       *[year] { $current ->
            [yes] { $duration } de plus qu’en { $year } à ce stade
           *[no] { $duration } de plus qu’en { $year }
        }
    }
compare-less =
    { $period ->
        [week] { $current ->
            [yes] { $duration } de moins que la semaine dernière à ce stade
           *[no] { $duration } de moins que la semaine précédente
        }
        [month] { $current ->
            [yes] { $duration } de moins qu’en { month-name } à ce stade
           *[no] { $duration } de moins qu’en { month-name }
        }
       *[year] { $current ->
            [yes] { $duration } de moins qu’en { $year } à ce stade
           *[no] { $duration } de moins qu’en { $year }
        }
    }

# Premier lancement : le même écran, à zéro, et ce qui le remplira.
ready-title = Tout est prêt
ready-no-setup = Aucun réglage nécessaire.
ready-play = Lancer un jeu, comme d’habitude.
ready-clock = Le temps de jeu s’affiche ici dans la minute, sans rien faire.
ready-privacy = Les temps de jeu restent sur cet ordinateur.

unrecognized-waiting =
    { $count ->
        [one] { $number } programme non reconnu attend une réponse
       *[other] { $number } programmes non reconnus attendent une réponse
    }

# Bandeau « En cours », toujours présent.
live-now = En cours
live-since = depuis { $time }
live-since-date = depuis le { $date }, { $time }
live-aria = En cours : { $game }, { $duration }, { $since }
live-idle-title = Suivi actif
live-idle-detail = Aucun jeu en cours
live-idle-aria = Suivi actif : aucun jeu en cours
live-lost-title = Suivi à l’arrêt
live-lost-detail = Le temps de jeu n’est pas mesuré
live-lost-aria = Suivi à l’arrêt : le temps de jeu n’est pas mesuré
# L'agent continue de suivre, mais pas de le dire ici : protocole différent.
live-mismatch-detail = Redémarrer Temps de Jeu pour l’afficher ici
live-mismatch-aria = Suivi actif : redémarrer Temps de Jeu pour l’afficher ici
popover-lost-detail = Temps non mesuré
popover-mismatch-detail = Redémarrer Temps de Jeu
popover-today-unknown = non disponible

# Durée écrite : « moins de 1 min » s'écrit « moins de » 1 « min ».
duration-less-than = moins de

# Signaux discrets dans la fenêtre.
unrecognized-programs =
    { $count ->
        [one] { $number } programme non reconnu
       *[other] { $number } programmes non reconnus
    }
signal-degraded = Mesure moins fine sur ce système
signal-degraded-tip = Ce système n’indique pas quelle fenêtre est au premier plan. Le temps compte tant que le jeu tourne, hors périodes d’inactivité.
signal-autostart = Lancement au démarrage désactivé
signal-update = Version { $version } disponible
# Le bouton qui prend sa place une fois la version téléchargée.
update-install = Installer la version { $version }
update-refused = La mise à jour n’a pas pu s’installer. La version actuelle continue de fonctionner.

# Dates : $weekday de 1 (lundi) à 7, $day, $month de 1 à 12.
weekday-short =
    { $weekday ->
        [1] lun.
        [2] mar.
        [3] mer.
        [4] jeu.
        [5] ven.
        [6] sam.
       *[7] dim.
    }
date-short =
    { $day ->
        [1] 1er
       *[other] { $day }
    } { $month ->
        [1] janv.
        [2] févr.
        [3] mars
        [4] avr.
        [5] mai
        [6] juin
        [7] juil.
        [8] août
        [9] sept.
        [10] oct.
        [11] nov.
       *[12] déc.
    }
date-long =
    { $weekday ->
        [1] lundi
        [2] mardi
        [3] mercredi
        [4] jeudi
        [5] vendredi
        [6] samedi
       *[7] dimanche
    } { $day ->
        [1] 1er
       *[other] { $day }
    } { $month ->
        [1] janvier
        [2] février
        [3] mars
        [4] avril
        [5] mai
        [6] juin
        [7] juillet
        [8] août
        [9] septembre
        [10] octobre
        [11] novembre
       *[12] décembre
    }

# Graphique de la semaine : « vendredi 4 décembre : 4 h 40 ».
chart-day = { $date } : { $duration }
chart-day-today = { $date } : { $duration } (aujourd’hui)
# Le signe de « moins de 1 min » dans le graphique, où « moins de » ne tient pas.
chart-less-than = <
named-duration = { $name } : { $duration }
# Barre découpée par jeu : « vendredi 4 décembre : 4 h 40, dont Astérie : 2 h 46 et
# Orbite basse : 1 h 54 » ; « 3 autres jeux » pour le morceau gris.
chart-day-parts = { $day }, dont { $parts }
chart-day-one = { $day }, sur { $name }
list-and = { $items } et { $last }
list-semicolon = { $items } ; { $next }
chart-others =
    { $count ->
        [one] { $number } autre jeu
       *[other] { $number } autres jeux
    }

# Écran des programmes non reconnus (FR-021).
unrecognized-title = Programmes non reconnus
unrecognized-intro = Un programme non reconnu ne compte dans aucune statistique. « C’est un jeu » ajoute son temps observé aux statistiques. « Ce n’est pas un jeu » l’efface, et le programme n’est plus proposé.
unrecognized-empty = Aucun programme non reconnu pour l’instant.
program-observed = Temps observé : { $duration }
# Première session d’un programme : $date est écrite court (« 28 nov. »), avec son année si ce n’est pas celle d’aujourd’hui.
program-seen =
    { $count ->
        [one] vu une fois, le { $date }
       *[other] vu { $number } fois depuis le { $date }
    }
program-is-game = C’est un jeu
program-not-game = Ce n’est pas un jeu
program-is-game-aria = C’est un jeu : { $name }
program-not-game-aria = Ce n’est pas un jeu : { $name }
# Messages après une décision ; $name est coupé au milieu.
program-dismissed = { $name } ne sera plus proposé. Temps observé effacé.
programs-dismissed =
    { $count ->
        [one] { $number } programme ne sera plus proposé. Temps observé effacé.
       *[other] { $number } programmes ne seront plus proposés. Temps observé effacé.
    }
program-marked-game = { $name } est maintenant un jeu. Temps observé ajouté aux statistiques.
program-refused = { $name } est resté dans la liste : la décision n’a pas pu être enregistrée.
# Après une annulation : ce qui n’est pas revenu dans la liste.
program-still-dismissed = { $name } est resté écarté : l’annulation n’a pas abouti.
programs-still-dismissed =
    { $count ->
        [one] { $number } programme est resté écarté : l’annulation n’a pas abouti.
       *[other] { $number } programmes sont restés écartés : l’annulation n’a pas abouti.
    }
# Le bouton du message : « Tout annuler » dès que plusieurs actions sont dans le délai.
message-undo = Annuler
message-undo-all = Tout annuler

# Écran des programmes écartés (FR-024), sous Réglages.
dismissed-title = Programmes écartés
dismissed-intro = Ces programmes ne sont plus proposés et rien n’est mesuré à leur sujet. Seul leur nom est gardé. « Proposer de nouveau » les fait revenir dans les programmes non reconnus à leur prochain lancement.
dismissed-empty = Aucun programme écarté. Un programme marqué « Ce n’est pas un jeu » apparaîtra ici.
program-restore = Proposer de nouveau
program-restore-aria = Proposer de nouveau : { $name }
# Après « Proposer de nouveau » : $name est coupé au milieu. Rien ne se défait : l’agent le rend aux programmes non reconnus, où il paraîtra à son prochain lancement.
program-restored = { $name } sera de nouveau proposé à son prochain lancement.
program-restore-refused = { $name } est resté écarté : la demande n’a pas pu être enregistrée.

# Zone de notification : menu de l'icône (lu aussi par l'agent) et popover.
tray-open = Ouvrir Temps de Jeu
tray-quit = Quitter et arrêter le suivi
tray-idle = Suivi actif : aucun jeu en cours
tray-playing = En cours : { $name }, { $duration }

# Onglet Jeux (FR-013).
games-sort-label = Trier par
games-sort-time = Temps de jeu
games-sort-last = Dernière session
games-column-game = Jeu
games-empty = Aucun jeu pour l’instant. Le premier jeu reconnu apparaîtra ici. Aucun réglage nécessaire.
games-never = aucune
# « 118 h avant le suivi » : temps importé des launchers, à part.
games-before = { $duration } avant le suivi
# Ce que lit un lecteur d’écran pour une ligne.
games-row-aria = { $name }, { $duration }, dernière session : { $last }
games-row-aria-before = { $name }, { $duration }, dernière session : { $last }, { $before } avant le suivi
# Champ de recherche de l'onglet Jeux : texte indicatif et nom accessible.
games-search-label = Rechercher un jeu
# La croix du champ (« effacer » est réservé aux données).
search-clear = Vider la recherche
# « 2 sur 9 jeux » : $total est déjà accordé (games-count).
games-found = { $shown } sur { $total }
# Recherche sans résultat ; $query est coupée à 24 caractères.
games-no-match = Aucun jeu ne correspond à « { $query } ».
games-show-all = Afficher tous les jeux

# Jour d’une dernière session : aujourd’hui, hier, le jour de la semaine
# dans les six derniers jours, sinon la date.
day-today = aujourd’hui
day-yesterday = hier
weekday-long =
    { $weekday ->
        [1] lundi
        [2] mardi
        [3] mercredi
        [4] jeudi
        [5] vendredi
        [6] samedi
       *[7] dimanche
    }
date-with-year = { $date } { $year }

# Fiche d'un jeu.
game-play-time = Temps de jeu
game-play-time-tip = Temps actif : jeu au premier plan, avec une action dans les 5 dernières minutes.
game-play-time-tip-degraded = Temps actif : le jeu tourne, avec une action dans les 5 dernières minutes. Ce système n’indique pas quelle fenêtre est au premier plan.
game-sessions = Sessions
game-average = Session moyenne
game-open = Jeu ouvert
game-open-tip = Temps pendant lequel le jeu est resté ouvert, pauses comprises.
game-before = Avant le suivi ({ $launcher })
game-before-tip = Temps compté par { $launcher } avant le début du suivi.
game-no-session = Aucune session depuis le début du suivi. Les prochaines apparaîtront ici.
game-chart-weeks = Temps de jeu par semaine
game-chart-days = Temps de jeu par jour cette semaine
game-group-label = Regrouper par
game-group-days = Jours
game-group-weeks = Semaines
game-ongoing = en cours
# Ligne sous le nom : « Steam · suivi depuis le 12 oct. 2026 · dernière session aujourd’hui ».
game-since = suivi depuis le { $date }
game-last = dernière session { $when }
game-one-session = une session, { $when }
# Un jour écrit en date (« 22 nov. ») prend « le » après un nom : « dernière session le 22 nov. ».
day-on = le { $date }
# Jour d’une session de la fiche : « Ven. 4 déc. ».
session-day = { $weekday } { $date }
session-aria = { $day }, de { $from } à { $to } : { $duration }
session-aria-ongoing = { $day }, depuis { $from }, en cours : { $duration }
# Les amis vus dans le même salon ou sur le même serveur, après les heures : « avec Ada et Noé ».
session-with = avec { $names }
# Au-delà de trois amis ; leurs noms sont dans l'infobulle.
session-with-friends =
    { $count ->
        [one] avec { $number } ami
       *[other] avec { $number } amis
    }
# Les amis sur le jeu en même temps, quand rien ne dit s'ils étaient dans la partie : « aussi en jeu : Ada et Noé ».
session-also-playing = aussi en jeu : { $names }
# Au-delà de trois amis ; leurs noms sont dans l'infobulle.
session-also-playing-friends =
    { $count ->
        [one] aussi en jeu : { $number } ami
       *[other] aussi en jeu : { $number } amis
    }
session-with-aria = { $session }, { $with }
# Les amis vus sur ce jeu.
game-friends = Amis
friend-sessions =
    { $count ->
        [one] { $number } session ensemble
       *[other] { $number } sessions ensemble
    }
# Déplie les amis d'un jeu.
game-all-friends =
    { $count ->
        [one] L’ami
       *[other] Les { $number } amis
    }
friend-possible = sur le jeu en même temps
friend-possible-tip = Le jeu ne dit pas si vous étiez dans la même partie.
friend-aria = { $name }, { $detail } : { $duration }
game-all-sessions =
    { $count ->
        [one] La session
       *[other] Les { $number } sessions
    }
game-more-sessions =
    { $count ->
        [one] { $number } session de plus
       *[other] { $number } sessions de plus
    }

# Menu Corriger de la fiche d'un jeu (FR-022, FR-023, FR-025, FR-026).
game-rename = Renommer
game-rename-aria = Renommer { $name }
game-correct = Corriger
game-correct-aria = Corriger { $name }
game-merge = Fusionner avec…
game-split = Séparer { $name }
# Plus de trois jeux absorbés : une seule entrée ouvre leur liste.
game-split-many = Séparer…
game-split-title = Jeux fusionnés avec { $name }
game-not-game-tip = Erreur de détection : efface ses sessions ; il ne sera plus suivi.
game-delete = Supprimer le jeu
game-delete-tip = Efface son historique ; il sera de nouveau suivi s’il est relancé.
game-name-label = Nom du jeu
game-merge-title = Fusionner { $name } avec
game-merge-caption = Le jeu choisi garde son nom et sa jaquette.
game-merge-aria = Fusionner { $name } avec un autre jeu
merge-list = Jeux
session-actions = Actions sur la session
session-actions-aria = Actions sur la session : { $session }
session-delete = Supprimer la session
# Messages après une correction ; un nom de jeu y est coupé à 32 caractères.
session-deleted = Session supprimée.
sessions-deleted =
    { $count ->
        [one] { $number } session supprimée.
       *[other] { $number } sessions supprimées.
    }
game-deleted = { $name } supprimé avec son historique. Il sera de nouveau suivi s’il est relancé.
game-deleted-playing = { $name } supprimé avec son historique. Sa session en cours repart de zéro.
games-deleted =
    { $count ->
        [one] { $number } jeu supprimé avec son historique. Il sera de nouveau suivi s’il est relancé.
       *[other] { $number } jeux supprimés avec leur historique. Ils seront de nouveau suivis s’ils sont relancés.
    }
# Plusieurs jeux supprimés dans le délai, dont celui qui tourne.
games-deleted-playing =
    { $count ->
        [one] { $number } jeu supprimé avec son historique. Sa session en cours repart de zéro.
       *[other] { $number } jeux supprimés avec leur historique. Celui qui tourne repart de zéro ; les autres seront de nouveau suivis s’ils sont relancés.
    }
game-dismissed = { $name } n’est plus suivi. Sessions effacées.
games-dismissed =
    { $count ->
        [one] { $number } jeu n’est plus suivi. Sessions effacées.
       *[other] { $number } jeux ne sont plus suivis. Sessions effacées.
    }
changes-done =
    { $count ->
        [one] { $number } modification effectuée.
       *[other] { $number } modifications effectuées.
    }
game-merged = { $source } fusionné avec { $target }.
# Fusion d’un jeu qui en avait déjà absorbé d’autres : « Annuler » ne la déferait pas exactement.
game-merged-for-good = { $source } fusionné avec { $target }. « Séparer », dans Corriger, le défait.
games-merged =
    { $count ->
        [one] { $number } jeu fusionné.
       *[other] { $number } jeux fusionnés.
    }
game-split-done = { $name } et { $target } sont de nouveau séparés.
games-split-done =
    { $count ->
        [one] { $number } jeu séparé.
       *[other] { $number } jeux séparés.
    }
# Ce qui n’a pas eu lieu.
game-rename-refused = { $name } garde son nom : le changement n’a pas pu être enregistré.
game-merge-refused = { $source } n’a pas été fusionné avec { $target } : la demande n’a pas pu être enregistrée.
game-split-refused = { $name } est resté fusionné avec { $target } : la demande n’a pas pu être enregistrée.
session-delete-refused = La session n’a pas été supprimée : la demande n’a pas pu être enregistrée.
game-delete-refused = { $name } n’a pas été supprimé : la demande n’a pas pu être enregistrée.
game-dismiss-refused = { $name } est toujours suivi : la demande n’a pas pu être enregistrée.
session-still-deleted = La session est restée supprimée : l’annulation n’a pas abouti.
game-still-deleted = { $name } est resté supprimé : l’annulation n’a pas abouti.
game-still-dismissed = { $name } est resté écarté : l’annulation n’a pas abouti.
game-still-merged = { $name } est resté fusionné avec { $target } : l’annulation n’a pas abouti.
game-still-split = { $name } est resté séparé de { $target } : l’annulation n’a pas abouti.
sessions-still-deleted =
    { $count ->
        [one] { $number } session est restée supprimée : l’annulation n’a pas abouti.
       *[other] { $number } sessions sont restées supprimées : l’annulation n’a pas abouti.
    }
games-still-deleted =
    { $count ->
        [one] { $number } jeu est resté supprimé : l’annulation n’a pas abouti.
       *[other] { $number } jeux sont restés supprimés : l’annulation n’a pas abouti.
    }
games-still-dismissed =
    { $count ->
        [one] { $number } jeu est resté écarté : l’annulation n’a pas abouti.
       *[other] { $number } jeux sont restés écartés : l’annulation n’a pas abouti.
    }
games-still-merged =
    { $count ->
        [one] { $number } jeu est resté fusionné : l’annulation n’a pas abouti.
       *[other] { $number } jeux sont restés fusionnés : l’annulation n’a pas abouti.
    }
games-still-split =
    { $count ->
        [one] { $number } jeu est resté séparé : l’annulation n’a pas abouti.
       *[other] { $number } jeux sont restés séparés : l’annulation n’a pas abouti.
    }
changes-not-undone =
    { $count ->
        [one] { $number } modification est restée en place : l’annulation n’a pas abouti.
       *[other] { $number } modifications sont restées en place : l’annulation n’a pas abouti.
    }
week-of = semaine du { $date }
chart-week-current = { $date } : { $duration } (cette semaine)
chart-weeks-hours-caption = En heures
date-month =
    { $day ->
        [1] 1er
       *[other] { $day }
    } { $month ->
        [1] janvier
        [2] février
        [3] mars
        [4] avril
        [5] mai
        [6] juin
        [7] juillet
        [8] août
        [9] septembre
        [10] octobre
        [11] novembre
       *[12] décembre
    }
day-today-phrase = aujourd’hui
day-yesterday-phrase = hier

# Réglages.
settings-internet = Accès à Internet
settings-internet-use = Sert à récupérer les jaquettes et les noms officiels, sans les redemander une fois reçus, et à trouver et télécharger les mises à jour. Accès coupé, suivi et statistiques fonctionnent comme avant ; les jaquettes et noms déjà reçus restent, les nouveaux jeux n’en reçoivent pas et aucune mise à jour n’est signalée.
# FR-034 : ce que voient les services interrogés.
settings-internet-privacy = Aucune requête ne contient de temps de jeu ni d’identifiant personnel ; les demandes de jaquettes et de noms ne contiennent que de quoi identifier le jeu. Toutes passent par le relais de Temps de Jeu : Steam et GOG ne voient pas l’adresse IP de cet ordinateur. GitHub la voit seulement quand une mise à jour se télécharge, sans rien savoir des jeux. Le relais voit cette adresse et le jeu demandé, sans rien en garder ; son hébergeur garde les deux au plus un jour dans ses journaux techniques.
settings-internet-still-on = L’accès à Internet est resté actif : le changement n’a pas pu être enregistré.
settings-internet-still-off = L’accès à Internet est resté coupé : le changement n’a pas pu être enregistré.
settings-export = Exporter l’historique
settings-export-use = Toutes les sessions (jeu, début, fin, temps de jeu, jeu ouvert) et les temps d’avant le suivi.
settings-export-nothing = Rien à exporter pour l’instant.
settings-export-csv-aria = Exporter l’historique en CSV
settings-export-json-aria = Exporter l’historique en JSON
# Le bouton qui valide le dossier choisi, dans le sélecteur du système.
settings-export-pick = Exporter ici
settings-export-done-json = Historique exporté dans { $folder } : { $file }.
settings-export-done-csv = Historique exporté dans { $folder } : { $count } fichiers CSV.
settings-export-failed = L’historique n’a pas pu être écrit dans { $folder } : rien n’a été exporté.
settings-export-unreadable = L’historique n’a pas pu être lu : rien n’a été exporté.
settings-export-no-picker = La fenêtre de choix du dossier n’a pas pu s’ouvrir : rien n’a été exporté.
settings-wipe = Effacer toutes les données
settings-wipe-what = Jeux et historique, temps d’avant le suivi, corrections, programmes non reconnus et écartés.
settings-wipe-kept = Les réglages sont conservés.
settings-wipe-nothing = Rien à effacer pour l’instant.
settings-wipe-button = Tout effacer…
# La seule fenêtre de confirmation de l’app (FR-026).
wipe-title = Effacer toutes les données ?
wipe-what = Seront effacés : tous les jeux avec leur historique (temps d’avant le suivi compris) et leurs corrections, les programmes non reconnus et la liste des programmes écartés.
wipe-kept = Les réglages sont conservés. Le suivi continue ; la session d’un jeu en cours repart de zéro.
wipe-final = Cet effacement est définitif.
wipe-cancel = Annuler
wipe-confirm = Tout effacer
wipe-done = Toutes les données ont été effacées.
wipe-refused = Rien n’a été effacé : la demande n’a pas pu être enregistrée.
settings-dismissed = Les programmes marqués « Ce n’est pas un jeu ».
settings-dismissed-none = Aucun
settings-dismissed-aria = Programmes écartés : { $count }
dismissed-programs =
    { $count ->
        [one] { $number } programme
       *[other] { $number } programmes
    }

# Historique (FR-012).
history-period-label = Période
history-week = Semaine
history-month = Mois
history-year = Année
history-prev-week = Semaine précédente
history-next-week = Semaine suivante
history-prev-month = Mois précédent
history-next-month = Mois suivant
history-prev-year = Année précédente
history-next-year = Année suivante
history-total = Temps de jeu
history-chart-days = Temps de jeu par jour
history-chart-months = Temps de jeu par mois
history-months-caption = Par mois, en heures
# La légende des teintes du calendrier, lue d’un bloc.
history-scale = Échelle : de moins à plus de temps de jeu
history-less = Moins
history-more = Plus
history-no-session-today = Aucune session aujourd’hui pour l’instant.
history-no-session-day = Aucune session ce jour-là.
# $month : « novembre 2026 ».
history-calendar = Calendrier, { $month }
# Un jour du calendrier sans valeur.
history-day-future = { $date }, à venir
history-day-untracked = { $date }, avant le début du suivi
chart-month-current = { $date } : { $duration } (ce mois-ci)
# Une session du jour choisi, pour un lecteur d’écran.
history-session-aria = { $name }, de { $from } à { $to } : { $duration }
history-session-aria-ongoing = { $name }, depuis { $from }, en cours : { $duration }
history-no-games-year = Aucun jeu lancé en { $year }.
history-no-games-year-current = Aucun jeu lancé en { $year } pour l’instant.
# $date : « 12 octobre 2026 ».
history-tracking-since = Le suivi a commencé le { $date }.
month-name =
    { $month ->
        [1] janvier
        [2] février
        [3] mars
        [4] avril
        [5] mai
        [6] juin
        [7] juillet
        [8] août
        [9] septembre
        [10] octobre
        [11] novembre
       *[12] décembre
    }
month-year = { month-name } { $year }
# Sous la barre d’un mois, dans les douze barres de l’année.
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
# Sous la barre d’un jour de la semaine : « lun. 30 », « mar. 1er ».
weekday-day =
    { weekday-short } { $day ->
        [1] 1er
       *[other] { $day }
    }
