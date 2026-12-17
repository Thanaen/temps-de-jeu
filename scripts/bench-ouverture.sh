#!/usr/bin/env bash
# Temps entre le lancement de l'interface et l'accueil lisible (SC-005),
# docs/perf/ouverture.md. Linux, avec Xvfb, xdotool, xwd et python3.
#
# Usage : scripts/bench-ouverture.sh BINAIRE BASE|vide MODE [EXÉCUTIONS]
#   BASE  : base copiée dans un dossier de données neuf à chaque exécution
#           (par exemple celle que garde `TDJ_BENCH_KEEP=1` avec bench-stats),
#           son historique décalé pour finir aujourd'hui ; « vide » laisse
#           l'agent la créer.
#   MODE  : chaud : l'agent tourne déjà, comme après l'ouverture de session ;
#           froid : l'interface le lance elle-même.
#
# La fenêtre est capturée en boucle (une image toutes les 15 ms environ ;
# TDJ_BENCH_PAUSE_MS ajoute une pause entre deux captures) pendant 6 s ;
# TDJ_BENCH_SAVE=<fichier.xwd> garde la dernière image. Rend,
# par exécution, l'instant de la première image peinte (pas d'une seule
# couleur), celui où l'image ne change plus, et les instants où elle change ;
# puis la médiane, le minimum et le maximum.
set -euo pipefail

usage() { echo "usage : $0 BINAIRE BASE|vide chaud|froid [EXÉCUTIONS]" >&2; exit 2; }
[ $# -ge 3 ] || usage
case $3 in chaud | froid) ;; *) usage ;; esac
BIN=$(realpath "$1")
BASE=$2
[ "$BASE" = vide ] || BASE=$(realpath "$BASE")

exec python3 -I - "$(dirname "$(realpath "$0")")" "$BIN" "$BASE" "$3" "${4:-10}" "${TDJ_BENCH_PAUSE_MS:-0}" <<'PY'
import hashlib, os, statistics, struct, subprocess, sys, tempfile, time

sys.dont_write_bytecode = True  # rien à écrire dans scripts/
sys.path.insert(0, sys.argv.pop(1))
from bench_commun import QUIET, prepare, start_agent, start_xvfb, stop, wait_for  # noqa: E402

BIN, BASE, MODE, RUNS = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
PAUSE = int(sys.argv[5]) / 1000  # entre deux captures, pour juger de leur effet
os.environ["TZ"] = "Europe/Paris"  # le jour de l'app, pour décaler l'historique
time.tzset()
WATCH = 6.0  # secondes de captures après le lancement


def painted(xwd):
    """Une fenêtre pas encore peinte est d'une seule couleur."""
    header, ncolors = struct.unpack(">I", xwd[:4])[0], struct.unpack(">I", xwd[76:80])[0]
    pixels = xwd[header + 12 * ncolors:]
    return pixels != pixels[:4] * (len(pixels) // 4)


def run():
    tmp = tempfile.mkdtemp(prefix="tdj-ouverture-")
    data = f"{tmp}/data"
    procs = []
    try:
        data, env = prepare(tmp, BASE)
        procs.append(start_xvfb(env))
        if MODE == "chaud":
            procs.append(start_agent(BIN, env, data))
        start = time.monotonic()
        procs.append(subprocess.Popen([BIN], env=env, **QUIET))

        def window():
            out = subprocess.run(["xdotool", "search", "--name", "^Temps de Jeu$"], capture_output=True,
                                 text=True, env=env, timeout=5).stdout.split()
            return out[0] if out else None

        wid = wait_for(window)
        frames = []
        while time.monotonic() - start < WATCH:
            image = subprocess.run(["xwd", "-silent", "-id", wid], capture_output=True, env=env, timeout=5)
            if image.returncode == 0:
                frames.append((time.monotonic() - start, hashlib.md5(image.stdout).digest(),
                               painted(image.stdout)))
            time.sleep(PAUSE)
        if os.environ.get("TDJ_BENCH_SAVE"):  # la dernière image, pour la regarder
            with open(os.environ["TDJ_BENCH_SAVE"], "wb") as f:
                f.write(image.stdout)
        if not any(p for _, _, p in frames):
            raise SystemExit("la fenêtre n'a jamais été peinte")
        first = next(t for t, _, p in frames if p)
        final = frames[-1][1]
        stable = next(t for i, (t, _, _) in enumerate(frames)
                      if all(h == final for _, h, _ in frames[i:]))
        changes = [t for i, (t, h, _) in enumerate(frames) if i and h != frames[i - 1][1]]
        return first, stable, changes
    finally:
        # En mode froid, l'agent lancé par l'interface reste derrière elle.
        stop(procs, tmp, data)


ms = lambda seconds: f"{seconds * 1000:.0f}"
results = []
for n in range(RUNS):
    first, stable, changes = run()
    results.append((first, stable))
    print(f"exécution {n + 1} : première image peinte {ms(first)} ms, image stable {ms(stable)} ms "
          f"(changements à {', '.join(map(ms, changes))} ms)", flush=True)
for k, name in ((0, "première image peinte"), (1, "image stable")):
    values = sorted(r[k] for r in results)
    print(f"{name} : médiane {ms(statistics.median(values))} ms, "
          f"min {ms(values[0])}, max {ms(values[-1])}")
PY
