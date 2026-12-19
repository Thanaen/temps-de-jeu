#!/usr/bin/env bash
# Délai d'apparition du popover de la zone de notification,
# docs/perf/popover.md. Linux, avec Xvfb et python3.
#
# Usage : scripts/bench-popover.sh BINAIRE BASE|vide repos|jeu [OUVERTURES] [SÉRIES]
#   BASE  : base copiée dans un dossier de données neuf à chaque série,
#           son historique décalé pour finir aujourd'hui ; « vide » laisse
#           l'agent la créer.
#   repos : popover sans partie en cours ; jeu : un jeu Steam factice tourne
#           et le popover prend la hauteur du panneau en jeu (`--playing`).
#
# Chaque série lance l'agent, puis ouvre et ferme le popover OUVERTURES fois
# (10 par défaut), comme l'agent au clic sur l'icône : `BINAIRE --popover`,
# l'entrée standard tenue ouverte, fermée pour le refermer. Le délai est
# celui que l'agent mesure : du lancement à la ligne `shown`, écrite à la
# première image (seuil de 300 ms, research.md R2). Rend la première ouverture
# de chaque série à part, puis la médiane, le minimum et le maximum des
# suivantes.
set -euo pipefail

usage() { echo "usage : $0 BINAIRE BASE|vide repos|jeu [OUVERTURES] [SÉRIES]" >&2; exit 2; }
[ $# -ge 3 ] || usage
case $3 in repos | jeu) ;; *) usage ;; esac
BIN=$(realpath "$1")
BASE=$2
[ "$BASE" = vide ] || BASE=$(realpath "$BASE")

exec python3 -I - "$(dirname "$(realpath "$0")")" "$BIN" "$BASE" "$3" "${4:-10}" "${5:-3}" <<'PY'
import os, statistics, subprocess, sys, tempfile, threading, time

sys.dont_write_bytecode = True  # rien à écrire dans scripts/
sys.path.insert(0, sys.argv.pop(1))
from bench_commun import fake_steam_game, prepare, start_agent, start_xvfb, stop  # noqa: E402

BIN, BASE, MODE, OPENS, SERIES = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5])
os.environ["TZ"] = "Europe/Paris"  # le jour de l'app, pour décaler l'historique
time.tzset()
ARGS = [BIN, "--popover"] + (["--playing"] if MODE == "jeu" else [])
SEUIL = 0.3  # SLOW, crates/agent/src/popover.rs
LIMITE = 10  # secondes : un popover qui n'écrit jamais `shown` est arrêté


def open_once(env):
    """Le délai jusqu'à `shown`, puis le popover refermé."""
    start = time.monotonic()
    popover = subprocess.Popen(ARGS, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                               stderr=subprocess.DEVNULL, text=True)
    watchdog = threading.Timer(LIMITE, popover.kill)
    watchdog.start()
    try:
        line = popover.stdout.readline()
        after = time.monotonic() - start
        if line.strip() != "shown":
            raise SystemExit(f"pas de « shown » en {LIMITE} s : {line!r}")
        time.sleep(0.3)  # quelques images à l'écran, comme un vrai coup d'œil
        popover.stdin.close()
        popover.wait(timeout=LIMITE)
    finally:
        watchdog.cancel()
        popover.kill()
    time.sleep(0.5)  # le processus et Xvfb au repos avant l'ouverture suivante
    return after


def series():
    tmp = tempfile.mkdtemp(prefix="tdj-popover-")
    data = f"{tmp}/data"
    procs = []
    try:
        data, env = prepare(tmp, BASE)
        procs.append(start_xvfb(env))
        if MODE == "jeu":
            procs.append(fake_steam_game(env))
        procs.append(start_agent(BIN, env, data))
        return [open_once(env) for _ in range(OPENS)]
    finally:
        stop(procs, tmp, data)


ms = lambda seconds: f"{seconds * 1000:.0f}"
firsts, rest = [], []
for n in range(SERIES):
    opens = series()
    firsts.append(opens[0])
    rest.extend(opens[1:])
    print(f"série {n + 1} : {', '.join(map(ms, opens))} ms", flush=True)
print(f"première ouverture d'une série : {', '.join(map(ms, firsts))} ms")
if rest:
    rest.sort()
    print(f"ouvertures suivantes : médiane {ms(statistics.median(rest))} ms, "
          f"min {ms(rest[0])}, max {ms(rest[-1])}, au-delà de {ms(SEUIL)} ms : {sum(t > SEUIL for t in rest)} "
          f"sur {len(rest)}")
PY
