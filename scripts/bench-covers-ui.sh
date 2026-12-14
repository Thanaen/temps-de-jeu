#!/bin/bash
# Mémoire résidente de l'interface, onglet Jeux, avec une jaquette par image
# d'un dossier (docs/perf/jaquettes.md).
#
# Usage : scripts/bench-covers-ui.sh BINAIRE DOSSIER_IMAGES orig|small|none
#   orig  : jaquettes à leur taille d'origine (comme avant la réduction)
#   small : jaquettes réduites par l'agent au démarrage
#   none  : aucune jaquette (plancher de l'interface)
# Demande Xvfb, xdotool et python3. Linux seulement.
set -eu
BIN=$(realpath "$1"); IMAGES=$(realpath "$2"); MODE=$3
T=$(mktemp -d)
trap 'kill $UI $AG $XV 2>/dev/null; wait 2>/dev/null; rm -rf "$T"' EXIT
UI= AG= XV=
export TDJ_DATA_DIR=$T/data XDG_RUNTIME_DIR=$T/data HOME=$T/home \
    XDG_CONFIG_HOME=$T/home/.config XDG_DATA_HOME=$T/home/.local/share \
    LANG=fr_FR.UTF-8 TZ=Europe/Paris
mkdir -p "$TDJ_DATA_DIR/covers" "$XDG_CONFIG_HOME"
Xvfb :79 -screen 0 1280x1100x24 >/dev/null 2>&1 & XV=$!
export DISPLAY=:79; unset WAYLAND_DISPLAY; sleep 1

# Premier démarrage : l'agent crée la base, puis une ligne par image.
"$BIN" --agent 2>/dev/null & AG=$!
sleep 3
python3 -I - "$TDJ_DATA_DIR/temps-de-jeu.db" "$IMAGES" <<'PY'
import sqlite3, sys, os, datetime as dt
db = sqlite3.connect(sys.argv[1])
today = dt.date.today()
for i, name in enumerate(sorted(os.listdir(sys.argv[2])), 1):
    title = f"Jeu {i:02d}"
    db.execute("INSERT INTO game (id, detected_name, created_at) VALUES (?, ?, 0)", (i, title))
    db.execute("INSERT INTO program (id, identity, display_name, state, game_id) VALUES (?, ?, ?, 'game', ?)",
               (i, f"exe-{i}", title, i))
    day = today - dt.timedelta(days=i)
    start = int(dt.datetime(day.year, day.month, day.day, 9, tzinfo=dt.timezone.utc).timestamp() * 1000)
    ms = (100 - i) * 60000
    db.execute("""INSERT INTO session (program_id, origin_game_id, started_at, ended_at, local_date,
                  utc_offset_min, active_ms, launched_ms, detection, precision, is_open)
                  VALUES (?, ?, ?, ?, ?, 60, ?, ?, 'catalog', 'full', 0)""",
               (i, i, start, start + ms, day.isoformat(), ms, ms))
    db.execute("INSERT INTO game_metadata VALUES (?, NULL, ?, 'fetched', 0)", (i, name))
db.commit()
PY

# Second démarrage : l'agent réduit les jaquettes déjà en base. En mode orig,
# elles arrivent après son passage et gardent leur taille.
kill $AG; wait $AG 2>/dev/null || true
[ "$MODE" = small ] && cp "$IMAGES"/* "$TDJ_DATA_DIR/covers/"
"$BIN" --agent 2>/dev/null & AG=$!
sleep 4
[ "$MODE" = orig ] && cp "$IMAGES"/* "$TDJ_DATA_DIR/covers/"
echo "disque $(du -sb "$TDJ_DATA_DIR/covers" | cut -f1) o"

"$BIN" 2>/dev/null & UI=$!
sleep 5
WID=$(xdotool search --onlyvisible --name "Temps de Jeu" | head -1)
xdotool windowsize "$WID" 1200 1080; xdotool windowmove "$WID" 0 0; sleep 1
xdotool mousemove 212 26 click 1; sleep 3
echo "interface $(awk '/VmRSS/ {print $2, $3}' /proc/$UI/status)"
