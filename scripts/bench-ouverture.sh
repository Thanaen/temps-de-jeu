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

exec python3 -I - "$BIN" "$BASE" "$3" "${4:-10}" "${TDJ_BENCH_PAUSE_MS:-0}" <<'PY'
import datetime as dt, hashlib, os, shutil, signal, sqlite3, statistics, struct, subprocess, sys
import tempfile, time

BIN, BASE, MODE, RUNS = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
PAUSE = int(sys.argv[5]) / 1000  # entre deux captures, pour juger de leur effet
os.environ["TZ"] = "Europe/Paris"  # le jour de l'app, pour décaler l'historique
time.tzset()
WATCH = 6.0  # secondes de captures après le lancement


def wait_for(probe, limit=15.0):
    end = time.monotonic() + limit
    while time.monotonic() < end:
        found = probe()
        if found:
            return found
        time.sleep(0.005)
    raise SystemExit("délai dépassé")


def up_to_today(db):
    """Décale l'historique pour qu'il finisse aujourd'hui : la semaine en
    cours de l'accueil a ses sessions, son graphique et « Les plus joués ».
    Les sessions décalées dans le futur de l'heure actuelle sont retirées."""
    conn = sqlite3.connect(db)
    last = conn.execute("SELECT max(local_date) FROM session").fetchone()[0]
    days = (dt.date.today() - dt.date.fromisoformat(last)).days
    shift = days * 86_400_000
    conn.execute(
        "UPDATE session SET started_at = started_at + ?1, ended_at = ended_at + ?1, "
        "local_date = date(local_date, ?2 || ' days')", (shift, f"{days:+d}"))
    conn.execute("DELETE FROM session WHERE ended_at > ?", (int(time.time() * 1000),))
    conn.commit()
    conn.close()


def painted(xwd):
    """Une fenêtre pas encore peinte est d'une seule couleur."""
    header, ncolors = struct.unpack(">I", xwd[:4])[0], struct.unpack(">I", xwd[76:80])[0]
    pixels = xwd[header + 12 * ncolors:]
    return pixels != pixels[:4] * (len(pixels) // 4)


def agents(data):
    """Les agents dont le dossier de données est celui de l'exécution."""
    mark = f"TDJ_DATA_DIR={data}".encode()
    found = []
    for pid in filter(str.isdigit, os.listdir("/proc")):
        try:
            with open(f"/proc/{pid}/environ", "rb") as f:
                if mark in f.read().split(b"\0"):
                    found.append(int(pid))
        except OSError:
            pass
    return found


def run():
    tmp = tempfile.mkdtemp(prefix="tdj-ouverture-")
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
        procs.append(subprocess.Popen(["Xvfb", "-displayfd", str(write), "-screen", "0", "1280x1000x24"],
                                      pass_fds=[write], **quiet))
        os.close(write)
        env["DISPLAY"] = ":" + os.read(read, 16).decode().strip()
        os.close(read)
        if MODE == "chaud":
            procs.append(subprocess.Popen([BIN, "--agent"], env=env, **quiet))
            wait_for(lambda: os.path.exists(f"{data}/temps-de-jeu.sock"))
            time.sleep(1.5)  # premier sondage de l'agent fini
        start = time.monotonic()
        procs.append(subprocess.Popen([BIN], env=env, **quiet))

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
        for proc in reversed(procs):
            proc.send_signal(signal.SIGTERM)
        for pid in agents(data):
            os.kill(pid, signal.SIGTERM)
        for proc in procs:
            try:
                proc.wait(3)
            except subprocess.TimeoutExpired:
                proc.kill()
        deadline = time.monotonic() + 5
        while agents(data) and time.monotonic() < deadline:
            time.sleep(0.05)
        shutil.rmtree(tmp, ignore_errors=True)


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
