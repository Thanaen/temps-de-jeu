#!/usr/bin/env bash
# Mémoire résidente de l'interface, onglet Jeux ouvert, une jaquette par
# image d'un dossier (docs/perf/jaquettes.md). Linux, avec Xvfb, xdotool et
# python3.
#
# Usage : scripts/bench-covers-ui.sh BINAIRE DOSSIER_IMAGES MODE [EXÉCUTIONS]
#   orig  : jaquettes à leur taille d'origine (comme avant leur réduction)
#   small : jaquettes réduites par l'agent à son démarrage
#   none  : aucune jaquette (plancher de l'interface)
set -euo pipefail

usage() { echo "usage : $0 BINAIRE DOSSIER_IMAGES orig|small|none [EXÉCUTIONS]" >&2; exit 2; }
[ $# -ge 3 ] || usage
case $3 in orig | small | none) ;; *) usage ;; esac
BIN=$(realpath "$1") IMAGES=$(realpath "$2") MODE=$3 RUNS=${4:-1}
SAVED_WIDTH=192 # tdj_store::COVER_SAVED_WIDTH

# Attend que `$@` réussisse, 10 s au plus.
wait_for() {
    for _ in $(seq 100); do "$@" 2>/dev/null && return 0; sleep 0.1; done
    echo "délai dépassé : $*" >&2
    return 1
}

# Largeurs des jaquettes du dossier, une par ligne.
widths() {
    python3 -I -c 'import struct, sys, os
from pathlib import Path
for f in sorted(Path(sys.argv[1]).iterdir()):
    b = f.read_bytes()
    if b[:8] == b"\x89PNG\r\n\x1a\n": print(struct.unpack(">I", b[16:20])[0]); continue
    if b[:4] == b"RIFF":  # VP8 avec perte seulement (images du banc)
        print(struct.unpack("<H", b[26:28])[0] & 0x3FFF); continue
    i = 2
    while i < len(b):
        m, n = b[i + 1], struct.unpack(">H", b[i + 2:i + 4])[0]
        if m in (0xC0, 0xC1, 0xC2): print(struct.unpack(">H", b[i + 7:i + 9])[0]); break
        i += 2 + n' "$1"
}

run() {
    T=$(mktemp -d)
    UI= AG= XV=
    trap 'kill $UI $AG $XV 2>/dev/null || true; wait 2>/dev/null || true; rm -rf "$T"' RETURN
    export TDJ_DATA_DIR=$T/data XDG_RUNTIME_DIR=$T/data HOME=$T/home \
        XDG_CONFIG_HOME=$T/home/.config XDG_DATA_HOME=$T/home/.local/share \
        LANG=fr_FR.UTF-8 TZ=Europe/Paris
    local covers=$TDJ_DATA_DIR/covers db=$TDJ_DATA_DIR/temps-de-jeu.db
    mkdir -p "$covers" "$XDG_CONFIG_HOME"
    Xvfb -displayfd 3 -screen 0 1280x1100x24 3>"$T/display" >/dev/null 2>&1 & XV=$!
    wait_for test -s "$T/display"
    export DISPLAY=:$(cat "$T/display"); unset WAYLAND_DISPLAY

    # Premier démarrage : l'agent crée la base ; une ligne par image.
    "$BIN" --agent 2>>"$T/agent.log" & AG=$!
    wait_for python3 -I -c 'import sqlite3, sys; sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True).execute("SELECT 1 FROM game")' "$db"
    python3 -I - "$db" "$IMAGES" <<'PY'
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
    db.execute("""INSERT INTO game_metadata (game_id, official_name, cover_file, status, last_attempt_at)
                  VALUES (?, NULL, ?, 'fetched', 0)""", (i, name))
db.commit()
PY

    # Second démarrage : l'agent réduit les jaquettes déjà en base. En mode
    # orig, elles arrivent une fois son passage fini et gardent leur taille.
    kill $AG; wait $AG 2>/dev/null || true
    [ "$MODE" = small ] && cp "$IMAGES"/* "$covers/"
    "$BIN" --agent 2>>"$T/agent.log" & AG=$!
    if [ "$MODE" = small ]; then
        wait_for bash -c "! widths '$covers' | awk '\$1 > $SAVED_WIDTH {f = 1} END {exit !f}'" ||
            { echo "jaquettes non réduites" >&2; return 1; }
    else
        sleep 3
    fi
    [ "$MODE" = orig ] && cp "$IMAGES"/* "$covers/"
    if [ "$MODE" = orig ] && [ "$(widths "$covers")" != "$(widths "$IMAGES")" ]; then
        echo "jaquettes d'origine modifiées" >&2; return 1
    fi

    "$BIN" 2>>"$T/ui.log" & UI=$!
    WID=$(wait_for xdotool search --onlyvisible --name "Temps de Jeu" && xdotool search --onlyvisible --name "Temps de Jeu" | head -1)
    xdotool windowsize "$WID" 1200 1080; xdotool windowmove "$WID" 0 0; sleep 1
    xdotool mousemove 212 26 click 1 # onglet Jeux
    sleep 3
    echo "$MODE : disque $(du -sb "$covers" | cut -f1) o, interface $(awk '/VmRSS/ {print $2, $3}' /proc/$UI/status)"
}
export -f widths

for _ in $(seq "$RUNS"); do run; done
