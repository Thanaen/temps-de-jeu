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

exec python3 -I - "$BIN" "$BASE" "$3" "${4:-3}" "${5:-60}" <<'PY'
import datetime as dt, os, shutil, signal, sqlite3, statistics, subprocess, sys, tempfile, time

BIN, BASE, SCENARIO, RUNS, SECONDS = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), float(sys.argv[5])
os.environ["TZ"] = "Europe/Paris"
time.tzset()
WARMUP = 15.0


def up_to_today(db):
    """Décale l'historique pour qu'il finisse aujourd'hui (comme bench-ouverture.sh)."""
    conn = sqlite3.connect(db)
    last = conn.execute("SELECT max(local_date) FROM session").fetchone()[0]
    days = (dt.date.today() - dt.date.fromisoformat(last)).days
    conn.execute(
        "UPDATE session SET started_at = started_at + ?1, ended_at = ended_at + ?1, "
        "local_date = date(local_date, ?2 || ' days')", (days * 86_400_000, f"{days:+d}"))
    conn.execute("DELETE FROM session WHERE ended_at > ?", (int(time.time() * 1000),))
    conn.commit()
    conn.close()


def sample(pid):
    """Temps CPU (ns), réveils de tous les fils, réveils du fil principal."""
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
        os.makedirs(data)
        os.makedirs(f"{tmp}/home/.config")
        if BASE != "vide":
            shutil.copy(BASE, f"{data}/temps-de-jeu.db")
            up_to_today(f"{data}/temps-de-jeu.db")
        env = dict(os.environ, TDJ_DATA_DIR=data, XDG_RUNTIME_DIR=data, HOME=f"{tmp}/home",
                   XDG_CONFIG_HOME=f"{tmp}/home/.config", XDG_DATA_HOME=f"{tmp}/home/.local/share",
                   XDG_CACHE_HOME=f"{tmp}/home/.cache", LANG="fr_FR.UTF-8", LC_ALL="fr_FR.UTF-8",
                   TZ="Europe/Paris")
        for name in ("WAYLAND_DISPLAY", "LANGUAGE", "DBUS_SESSION_BUS_ADDRESS"):
            env.pop(name, None)
        quiet = dict(stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        read, write = os.pipe()
        xvfb = subprocess.Popen(["Xvfb", "-displayfd", str(write), "-screen", "0", "1280x1000x24"],
                                pass_fds=[write], **quiet)
        procs.append(xvfb)
        os.close(write)
        env["DISPLAY"] = ":" + os.read(read, 16).decode().strip()
        os.close(read)
        if SCENARIO == "jeu":
            # Le même jeu factice que bench-agent.sh.
            apps = f"{tmp}/home/.local/share/Steam/steamapps"
            os.makedirs(f"{apps}/common/Banc")
            with open(f"{apps}/appmanifest_900000.acf", "w") as f:
                f.write('"AppState"\n{\n\t"appid"\t\t"900000"\n\t"name"\t\t"Banc"\n'
                        '\t"installdir"\t\t"Banc"\n\t"StateFlags"\t\t"4"\n}\n')
            shutil.copy(shutil.which("sh"), f"{apps}/common/Banc/banc")
            procs.append(subprocess.Popen([f"{apps}/common/Banc/banc", "-c", "while :; do sleep 1; done"],
                                          **quiet))
        procs.append(subprocess.Popen([BIN, "--agent"], env=env, **quiet))
        while not os.path.exists(f"{data}/temps-de-jeu.sock"):
            time.sleep(0.05)
        time.sleep(1.5)  # premier sondage de l'agent fini
        ui = subprocess.Popen([BIN], env=env, **quiet)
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
        for proc in reversed(procs):
            proc.send_signal(signal.SIGTERM)
        for proc in procs:
            try:
                proc.wait(3)
            except subprocess.TimeoutExpired:
                proc.kill()
        shutil.rmtree(tmp, ignore_errors=True)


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
