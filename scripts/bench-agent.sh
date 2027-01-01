#!/usr/bin/env bash
# Banc de la boucle de suivi en arrière-plan (docs/perf/boucle-de-suivi.md).
#
# Lance le vrai agent (`temps-de-jeu --agent`, compilé comme la version publiée), fenêtre
# fermée, dans un dossier jetable : base, socket, HOME et bibliothèque Steam
# factice n'y touchent à rien d'autre. Mesure, pour chaque exécution, le CPU,
# les réveils (changements de contexte volontaires, tous fils confondus), la
# mémoire résidente et les entrées-sorties, puis donne la médiane et les
# extrêmes. Linux seulement : tout est lu dans /proc.
#
# Usage : [TDJ_BENCH_BIN=exécutable] scripts/bench-agent.sh [repos|jeu] [exécutions] [secondes] [processus]
#   TDJ_BENCH_BIN  exécutable lancé avec --agent, sans compiler (par défaut :
#              target/release/temps-de-jeu, compilé d'abord)
#   repos      aucun jeu ouvert (sondage toutes les 10 s)
#   jeu        un jeu Steam factice ouvert (sondage toutes les 5 s, points de
#              contrôle en base)
#   processus  processus inactifs ajoutés pour approcher un bureau réel
set -euo pipefail

SCENARIO=${1:-jeu}
RUNS=${2:-5}
SECONDS_PER_RUN=${3:-120}
EXTRA=${4:-300}
WARMUP=15
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN=${TDJ_BENCH_BIN:-$ROOT/target/release/temps-de-jeu}

if [ -z "${TDJ_BENCH_BIN:-}" ]; then
    mkdir -p "$ROOT/target/release"
    # `generic`, comme la version publiée (scripts/release.sh).
    (cd "$ROOT" && BLOOD_CPU=generic blood build temps_de_jeu.main -o "$BIN") >&2
fi

RESULTS=$(mktemp)
BENCH_PIDS=()
dir=
agent=
game_pid=
cleanup() {
    for pid in "${BENCH_PIDS[@]}" $agent $game_pid; do kill "$pid" 2>/dev/null || true; done
    rm -f "$RESULTS"
    [ -z "$dir" ] || rm -rf "$dir"
}
trap cleanup EXIT

# Des processus qui ne font rien : l'agent les parcourt à chaque sondage.
for _ in $(seq "$EXTRA"); do
    sleep 100000 >/dev/null 2>&1 &
    BENCH_PIDS+=($!)
done

# Somme, sur tous les fils de `pid`, d'un champ de /proc/<pid>/task/*/status.
threads_sum() {
    cat /proc/"$1"/task/*/status 2>/dev/null | awk -v f="$2:" '$1 == f { s += $2 } END { print s + 0 }'
}

sample() {
    local pid=$1
    local cpu io
    # Temps passé sur un cœur, en nanosecondes, tous fils confondus.
    cpu=$(cat /proc/"$pid"/task/*/schedstat | awk '{ s += $1 } END { printf "%.0f", s }')
    [ "$cpu" -gt 0 ] || { echo "schedstat illisible : noyau sans CONFIG_SCHED_INFO ?" >&2; exit 1; }
    io=$(awk '{ v[$1] = $2 } END { print v["rchar:"], v["syscr:"], v["write_bytes:"], v["syscw:"] }' /proc/"$pid"/io)
    echo "$cpu $(threads_sum "$pid" voluntary_ctxt_switches) $io"
}

for run in $(seq "$RUNS"); do
    dir=$(mktemp -d "${TMPDIR:-/tmp}/tdj-bench.XXXXXX")
    export TDJ_DATA_DIR=$dir/data XDG_RUNTIME_DIR=$dir/data HOME=$dir/home
    export XDG_CONFIG_HOME=$dir/home/.config XDG_DATA_HOME=$dir/home/.local/share
    mkdir -p "$TDJ_DATA_DIR" "$XDG_CONFIG_HOME"
    steamapps=$XDG_DATA_HOME/Steam/steamapps
    mkdir -p "$steamapps/common/Banc"
    printf '"AppState"\n{\n\t"appid"\t\t"900000"\n\t"name"\t\t"Banc"\n\t"installdir"\t\t"Banc"\n\t"StateFlags"\t\t"4"\n}\n' \
        > "$steamapps/appmanifest_900000.acf"
    game_pid=
    if [ "$SCENARIO" = jeu ]; then
        cp "$(command -v sh)" "$steamapps/common/Banc/banc"
        "$steamapps/common/Banc/banc" -c 'while :; do sleep 1; done' >/dev/null 2>&1 &
        game_pid=$!
    fi

    "$BIN" --agent 2>"$dir/agent.log" &
    agent=$!
    sleep "$WARMUP"
    read -r cpu0 wake0 rchar0 syscr0 wbytes0 syscw0 < <(sample "$agent")
    sleep "$SECONDS_PER_RUN"
    read -r cpu1 wake1 rchar1 syscr1 wbytes1 syscw1 < <(sample "$agent")
    rss=$(awk '$1 == "VmHWM:" { print $2 }' /proc/"$agent"/status)
    # Mémoire résidente à la fin, répartie sans recouvrement (docs/perf/memoire-agent.md) :
    # code de l'exécutable, ses autres pages (données en lecture seule, relogées,
    # modifiables), autres fichiers (bibliothèques surtout), mémoire anonyme (tas, piles).
    exe=$(readlink /proc/"$agent"/exe)
    parts=$(awk -v exe="${exe% (deleted)}" '
        /^[0-9a-f]+-[0-9a-f]+ / {
            perm = $2; name = ""
            if (index($0, "/")) { name = substr($0, index($0, "/")); sub(/ \(deleted\)$/, "", name) }
        }
        $1 == "Rss:" {
            if (name == exe) { if (perm ~ /x/) code += $2; else data += $2 }
            else if (name ~ /^\//) libs += $2
            else anon += $2
        }
        END { print code + 0, data + 0, libs + 0, anon + 0 }' /proc/"$agent"/smaps)
    [ "${parts%% *}" != 0 ] || { echo "exécutable introuvable dans /proc/$agent/smaps : ${exe% (deleted)}" >&2; exit 1; }
    kill "$agent"
    wait "$agent" 2>/dev/null || true
    agent=
    if [ -n "$game_pid" ]; then
        kill "$game_pid" 2>/dev/null || true
        wait "$game_pid" 2>/dev/null || true
        game_pid=
    fi
    errors=$(grep -c . "$dir/agent.log" || true)
    # Le scénario « jeu » n'a de sens que si l'agent a bien ouvert une session.
    sessions=$(python3 -c 'import sqlite3, sys; print(sqlite3.connect(sys.argv[1]).execute("SELECT COUNT(*) FROM session").fetchone()[0])' \
        "$TDJ_DATA_DIR/temps-de-jeu.db" 2>/dev/null || echo "?")
    rm -rf "$dir"
    dir=

    awk -v c0="$cpu0" -v c1="$cpu1" -v w0="$wake0" -v w1="$wake1" -v r0="$rchar0" -v r1="$rchar1" \
        -v sr0="$syscr0" -v sr1="$syscr1" -v b0="$wbytes0" -v b1="$wbytes1" -v sw0="$syscw0" -v sw1="$syscw1" \
        -v rss="$rss" -v parts="$parts" -v t="$SECONDS_PER_RUN" 'BEGIN {
            split(parts, p, " ")
            h = 3600 / t
            printf "%.4f %.1f %.1f %.0f %.0f %.0f %.0f %.1f %.1f %.1f %.1f\n",
                100 * (c1 - c0) / 1e9 / t, (w1 - w0) * 60 / t, rss / 1024,
                (r1 - r0) * h / 1024, (sr1 - sr0) * h, (b1 - b0) * h / 1024, (sw1 - sw0) * h,
                p[1] / 1024, p[2] / 1024, p[3] / 1024, p[4] / 1024
        }' >> "$RESULTS"
    echo "exécution $run/$RUNS : $(tail -1 "$RESULTS") (sessions en base : $sessions, lignes d'erreur de l'agent : $errors)" >&2
done

echo "scénario $SCENARIO, $RUNS exécutions de $SECONDS_PER_RUN s, $EXTRA processus ajoutés, $(nproc) cœurs"
printf '%-34s %12s %12s %12s\n' mesure médiane min max
names=("CPU (% d'un cœur)" "réveils par minute" "mémoire résidente max (Mo)" "lectures (Kio/h)" "appels de lecture par heure" "écritures disque (Kio/h)" "appels d'écriture par heure"
    "fin : code de l'exécutable" "fin : autres pages de l'exécutable" "fin : autres fichiers" "fin : mémoire anonyme")
for col in $(seq 11); do
    sort -g -k"$col","$col" "$RESULTS" | awk -v c="$col" -v name="${names[$((col - 1))]}" '
        { v[NR] = $c }
        END {
            m = (NR % 2) ? v[(NR + 1) / 2] : (v[NR / 2] + v[NR / 2 + 1]) / 2
            printf "%-34s %12g %12g %12g\n", name, m, v[1], v[NR]
        }'
done
