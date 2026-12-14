#!/usr/bin/env bash
# Temps entre le lancement de l'interface et l'accueil lisible (SC-005),
# docs/perf/ouverture.md. Linux, avec Xvfb, xdotool, xwd et python3.
#
# Usage : scripts/bench-ouverture.sh BINAIRE BASE|vide MODE [EXÉCUTIONS]
#   BASE  : base copiée dans un dossier de données neuf à chaque exécution
#           (par exemple celle que garde `TDJ_BENCH_KEEP=1` avec bench-stats) ;
#           « vide » laisse l'agent la créer.
#   MODE  : chaud : l'agent tourne déjà, comme après l'ouverture de session ;
#           froid : l'interface le lance elle-même.
#
# La fenêtre est capturée en boucle (une image toutes les 15 ms environ)
# pendant 6 s. Rend, par exécution, l'instant de la première image peinte,
# celui où l'image ne change plus, et les instants où elle change ; puis la
# médiane, le minimum et le maximum.
set -euo pipefail

usage() { echo "usage : $0 BINAIRE BASE|vide chaud|froid [EXÉCUTIONS]" >&2; exit 2; }
[ $# -ge 3 ] || usage
case $3 in chaud | froid) ;; *) usage ;; esac
BIN=$(realpath "$1")
BASE=$2
[ "$BASE" = vide ] || BASE=$(realpath "$BASE")

exec python3 -I - "$BIN" "$BASE" "$3" "${4:-10}" <<'PY'
import hashlib, os, shutil, signal, statistics, subprocess, sys, tempfile, time

BIN, BASE, MODE, RUNS = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
WATCH = 6.0  # secondes de captures après le lancement


def wait_for(probe, limit=15.0):
    end = time.monotonic() + limit
    while time.monotonic() < end:
        found = probe()
        if found:
            return found
        time.sleep(0.005)
    sys.exit("délai dépassé")


def run():
    tmp = tempfile.mkdtemp(prefix="tdj-ouverture-")
    data = f"{tmp}/data"
    os.makedirs(data)
    os.makedirs(f"{tmp}/home/.config")
    if BASE != "vide":
        shutil.copy(BASE, f"{data}/temps-de-jeu.db")
    env = dict(os.environ, TDJ_DATA_DIR=data, XDG_RUNTIME_DIR=data, HOME=f"{tmp}/home",
               XDG_CONFIG_HOME=f"{tmp}/home/.config", XDG_DATA_HOME=f"{tmp}/home/.local/share",
               XDG_CACHE_HOME=f"{tmp}/home/.cache", LANG="fr_FR.UTF-8", TZ="Europe/Paris")
    env.pop("WAYLAND_DISPLAY", None)
    read, write = os.pipe()
    procs = [subprocess.Popen(["Xvfb", "-displayfd", str(write), "-screen", "0", "1280x1000x24"],
                              pass_fds=[write], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)]
    os.close(write)
    env["DISPLAY"] = ":" + os.read(read, 16).decode().strip()
    os.close(read)
    try:
        if MODE == "chaud":
            procs.append(subprocess.Popen([BIN, "--agent"], env=env, stderr=subprocess.DEVNULL))
            wait_for(lambda: os.path.exists(f"{data}/temps-de-jeu.sock"))
            time.sleep(1.5)  # premier sondage de l'agent fini
        start = time.monotonic()
        procs.append(subprocess.Popen([BIN], env=env, stderr=subprocess.DEVNULL))

        def window():
            out = subprocess.run(["xdotool", "search", "--name", "^Temps de Jeu$"],
                                 capture_output=True, text=True, env=env).stdout.split()
            return out[0] if out else None

        wid = wait_for(window)
        frames = []
        while time.monotonic() - start < WATCH:
            image = subprocess.run(["xwd", "-silent", "-id", wid], capture_output=True, env=env)
            if image.returncode == 0:
                # Une fenêtre pas encore peinte n'a que des pixels nuls.
                painted = any(image.stdout[len(image.stdout) // 4:])
                frames.append((time.monotonic() - start, hashlib.md5(image.stdout).digest(), painted))
        final = frames[-1][1]
        first = next(t for t, _, painted in frames if painted)
        stable = next(t for i, (t, _, _) in enumerate(frames)
                      if all(h == final for _, h, _ in frames[i:]))
        changes = [t for i, (t, h, _) in enumerate(frames) if i and h != frames[i - 1][1]]
        return first, stable, changes
    finally:
        for proc in reversed(procs):
            proc.send_signal(signal.SIGTERM)
        for proc in procs:
            try:
                proc.wait(3)
            except subprocess.TimeoutExpired:
                proc.kill()
        # En mode froid, l'agent lancé par l'interface reste derrière elle.
        subprocess.run(["pkill", "-f", f"^{BIN} --agent$"])
        shutil.rmtree(tmp, ignore_errors=True)


ms = lambda seconds: f"{seconds * 1000:.0f}"
results = []
for n in range(RUNS):
    first, stable, changes = run()
    results.append((first, stable))
    print(f"exécution {n + 1} : première image {ms(first)} ms, image stable {ms(stable)} ms "
          f"(changements à {', '.join(map(ms, changes))} ms)", flush=True)
for k, name in ((0, "première image"), (1, "image stable")):
    values = sorted(r[k] for r in results)
    print(f"{name} : médiane {ms(statistics.median(values))} ms, "
          f"min {ms(values[0])}, max {ms(values[-1])}")
PY
