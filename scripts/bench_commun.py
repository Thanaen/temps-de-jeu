"""Ce que partagent les bancs de l'interface sous Xvfb (bench-ouverture.sh,
bench-interface.sh, bench-popover.sh) : le cadre d'une exécution, `banc`,
avec son dossier de données neuf, sa base décalée jusqu'à aujourd'hui, Xvfb,
l'agent et le jeu Steam factice de bench-agent.sh ; et `ms`."""

import contextlib
import dataclasses
import datetime as dt
import os
import shutil
import signal
import sqlite3
import subprocess
import tempfile
import time
import zoneinfo

QUIET = dict(stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def ms(seconds):
    return f"{seconds * 1000:.0f}"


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
    today = dt.datetime.now(zoneinfo.ZoneInfo("Europe/Paris")).date()  # le jour de l'app
    days = (today - dt.date.fromisoformat(last)).days
    shift = days * 86_400_000
    conn.execute(
        "UPDATE session SET started_at = started_at + ?1, ended_at = ended_at + ?1, "
        "local_date = date(local_date, ?2 || ' days')", (shift, f"{days:+d}"))
    conn.execute("DELETE FROM session WHERE ended_at > ?", (int(time.time() * 1000),))
    conn.commit()
    conn.close()


def prepare(tmp, base):
    """Le dossier de données et l'environnement d'une exécution, tout sous
    `tmp` ; `base` est copiée et décalée, sauf « vide »."""
    data = f"{tmp}/data"
    os.makedirs(data)
    os.makedirs(f"{tmp}/home/.config")
    if base != "vide":
        shutil.copy(base, f"{data}/temps-de-jeu.db")
        up_to_today(f"{data}/temps-de-jeu.db")
    env = dict(os.environ, TDJ_DATA_DIR=data, XDG_RUNTIME_DIR=data, HOME=f"{tmp}/home",
               XDG_CONFIG_HOME=f"{tmp}/home/.config", XDG_DATA_HOME=f"{tmp}/home/.local/share",
               XDG_CACHE_HOME=f"{tmp}/home/.cache", LANG="fr_FR.UTF-8", LC_ALL="fr_FR.UTF-8",
               TZ="Europe/Paris")
    for name in ("WAYLAND_DISPLAY", "LANGUAGE", "DBUS_SESSION_BUS_ADDRESS"):
        env.pop(name, None)
    return data, env


def start_xvfb(env):
    """Lance Xvfb et règle DISPLAY dans `env`."""
    read, write = os.pipe()
    xvfb = subprocess.Popen(["Xvfb", "-displayfd", str(write), "-screen", "0", "1280x1000x24"],
                            pass_fds=[write], **QUIET)
    os.close(write)
    display = os.read(read, 16).decode().strip()
    os.close(read)
    if not display:
        xvfb.kill()
        raise SystemExit("Xvfb n'a pas démarré")
    env["DISPLAY"] = ":" + display
    return xvfb


def start_agent(binary, env, data):
    """Lance l'agent et attend la fin de son premier sondage."""
    agent = subprocess.Popen([binary, "--agent"], env=env, **QUIET)
    wait_for(lambda: os.path.exists(f"{data}/temps-de-jeu.sock"))
    time.sleep(1.5)
    return agent


def fake_steam_game(env):
    """Le jeu Steam factice de bench-agent.sh (appid 900000), lancé."""
    apps = f"{env['XDG_DATA_HOME']}/Steam/steamapps"
    os.makedirs(f"{apps}/common/Banc")
    with open(f"{apps}/appmanifest_900000.acf", "w") as f:
        f.write('"AppState"\n{\n\t"appid"\t\t"900000"\n\t"name"\t\t"Banc"\n'
                '\t"installdir"\t\t"Banc"\n\t"StateFlags"\t\t"4"\n}\n')
    shutil.copy(shutil.which("sh"), f"{apps}/common/Banc/banc")
    return subprocess.Popen([f"{apps}/common/Banc/banc", "-c", "while :; do sleep 1; done"], **QUIET)


def agents(data):
    """Les agents dont le dossier de données est `data`."""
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


def stop(procs, tmp, data):
    """Arrête tout, agents lancés par l'interface compris, puis efface `tmp`."""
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


@dataclasses.dataclass
class Banc:
    """Une exécution en cours : son environnement, son dossier de données,
    son Xvfb."""
    env: dict
    data: str
    xvfb: subprocess.Popen
    procs: list

    def lance(self, *args):
        """Lance un processus dans cet environnement, arrêté avec le reste."""
        proc = subprocess.Popen(args, env=self.env, **QUIET)
        self.procs.append(proc)
        return proc


@contextlib.contextmanager
def banc(prefix, binary, base, *, agent=True, game=False):
    """Une exécution dans un dossier neuf : Xvfb, puis le jeu factice si
    `game`, puis l'agent si `agent`. À la sortie, tout est arrêté (ce que
    l'appelant a lancé avec `Banc.lance` d'abord, les agents du dossier
    compris), et le dossier effacé."""
    tmp = tempfile.mkdtemp(prefix=prefix)
    data = f"{tmp}/data"
    procs = []
    try:
        data, env = prepare(tmp, base)
        procs.append(start_xvfb(env))
        if game:
            procs.append(fake_steam_game(env))
        if agent:
            procs.append(start_agent(binary, env, data))
        yield Banc(env, data, procs[0], procs)
    finally:
        stop(procs, tmp, data)
