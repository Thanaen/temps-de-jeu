#!/usr/bin/env bash
# Interface ouverte sur l'accueil, sans rien toucher : CPU et réveils de
# l'interface et du serveur d'affichage (docs/perf/interface-ouverte.md).
# Linux, avec Xvfb et python3.
#
# Usage : scripts/bench-interface.sh BINAIRE BASE|vide repos|jeu [EXÉCUTIONS] [SECONDES]
#   BASE  : base copiée dans un dossier de données neuf à chaque exécution
#           (par exemple celle que garde `TDJ_BENCH_KEEP=1` avec bench-stats),
#           son historique décalé pour finir aujourd'hui ; « vide » laisse
#           l'agent la créer.
#   repos : aucun jeu ouvert ;
#   jeu   : un jeu Steam factice tourne, l'accueil montre sa session.
#
# L'agent démarre d'abord, puis l'interface ; la mesure commence 15 s plus
# tard et dure SECONDES (60 par défaut). Rend, par exécution et en médiane :
# le CPU de l'interface (% d'un cœur, tous fils), ses réveils par minute
# (changements de contexte volontaires), ceux de son fil principal, et le CPU
# et les réveils de Xvfb, qui ne travaille que quand l'interface dessine.
set -euo pipefail

usage() { echo "usage : $0 BINAIRE BASE|vide repos|jeu [EXÉCUTIONS] [SECONDES]" >&2; exit 2; }
[ $# -ge 3 ] || usage
case $3 in repos | jeu) ;; *) usage ;; esac
BIN=$(realpath "$1")
BASE=$2
[ "$BASE" = vide ] || BASE=$(realpath "$BASE")

exec python3 -I - "$(dirname "$(realpath "$0")")" "$BIN" "$BASE" "$3" "${4:-3}" "${5:-60}" <<'PY'
import os, sqlite3, statistics, subprocess, sys, tempfile, time

sys.dont_write_bytecode = True  # rien à écrire dans scripts/
sys.path.insert(0, sys.argv.pop(1))
from bench_commun import QUIET, fake_steam_game, prepare, start_agent, start_xvfb, stop  # noqa: E402

BIN, BASE, SCENARIO, RUNS, SECONDS = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), float(sys.argv[5])
os.environ["TZ"] = "Europe/Paris"  # le jour de l'app, pour décaler l'historique
time.tzset()
WARMUP = 15.0


def sample(pid):
    """Temps CPU (ns), réveils de tous les fils, réveils du fil principal.
    Un fil fini pendant la mesure en sort : les pools de GPUI durent."""
    cpu = wakes = 0
    main = None
    for task in os.listdir(f"/proc/{pid}/task"):
        try:
            with open(f"/proc/{pid}/task/{task}/schedstat") as f:
                cpu += int(f.read().split()[0])
            with open(f"/proc/{pid}/task/{task}/status") as f:
                for line in f:
                    if line.startswith("voluntary_ctxt_switches:"):
                        n = int(line.split()[1])
                        wakes += n
                        if task == str(pid):
                            main = n
        except OSError:
            pass  # un fil qui vient de finir
    return cpu, wakes, main


def run():
    tmp = tempfile.mkdtemp(prefix="tdj-interface-")
    data = f"{tmp}/data"
    procs = []
    try:
        data, env = prepare(tmp, BASE)
        xvfb = start_xvfb(env)
        procs.append(xvfb)
        if SCENARIO == "jeu":
            procs.append(fake_steam_game(env))
        procs.append(start_agent(BIN, env, data))
        ui = subprocess.Popen([BIN], env=env, **QUIET)
        procs.append(ui)
        time.sleep(WARMUP)
        start = time.monotonic()
        u0, x0 = sample(ui.pid), sample(xvfb.pid)
        time.sleep(SECONDS)
        u1, x1 = sample(ui.pid), sample(xvfb.pid)
        span = time.monotonic() - start
        if SCENARIO == "jeu":
            conn = sqlite3.connect(f"{data}/temps-de-jeu.db")
            open_sessions = conn.execute("SELECT count(*) FROM session WHERE is_open = 1").fetchone()[0]
            conn.close()
            if not open_sessions:
                raise SystemExit("aucune session ouverte : le jeu factice n'a pas été reconnu")
        per_min = lambda a, b: (b - a) * 60 / span
        return (100 * (u1[0] - u0[0]) / 1e9 / span, per_min(u0[1], u1[1]), per_min(u0[2], u1[2]),
                100 * (x1[0] - x0[0]) / 1e9 / span, per_min(x0[1], x1[1]))
    finally:
        stop(procs, tmp, data)


NAMES = ("interface % CPU", "interface réveils/min", "fil principal réveils/min",
         "Xvfb % CPU", "Xvfb réveils/min")
results = []
for n in range(RUNS):
    values = run()
    results.append(values)
    print(f"exécution {n + 1} : " + " ; ".join(f"{name} {v:.2f}" if "CPU" in name else f"{name} {v:.0f}"
                                            for name, v in zip(NAMES, values)), flush=True)
for k, name in enumerate(NAMES):
    column = sorted(r[k] for r in results)
    fmt = (lambda v: f"{v:.2f}") if "CPU" in name else (lambda v: f"{v:.0f}")
    print(f"{name} : médiane {fmt(statistics.median(column))}, min {fmt(column[0])}, max {fmt(column[-1])}")
PY
