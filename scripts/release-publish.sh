#!/usr/bin/env bash
# Publie sur TanStack Source les fichiers d'un dossier, comme version du commit courant. Lancé par
# .source/workflows/release.ts, dont le job donne TSS_FORGE_URL, TSS_REPO et TSS_TOKEN.
#
#   scripts/release-publish.sh <version> <étiquette précédente> <dossier>
set -euo pipefail

version=$1 previous=$2 dist=$3
tag=v$version
api=$TSS_FORGE_URL/repos/$TSS_REPO/releases
call() { curl -fsS -H "Authorization: Bearer $TSS_TOKEN" -H 'Content-Type: application/json' "$@"; }

# Rejoué après coup, ce script ne touche pas à une version publiée. Un brouillon resté d'une publication interrompue est
# refait.
answer=$(mktemp)
state=$(curl -sS -o "$answer" -w '%{http_code}' -H "Authorization: Bearer $TSS_TOKEN" "$api/tags/$tag")
case $state in
    404) ;;
    200)
        [[ $(jq .draft "$answer") == true ]] || { echo "$tag est déjà publiée."; exit 0; }
        call -X DELETE "$api/tags/$tag" > /dev/null
        ;;
    *) echo "release-publish.sh : version illisible ($state)" >&2; exit 1 ;;
esac

# La dernière publiée est celle que tout le monde installe : un vieux run relancé ne fait pas reculer les copies.
latest=$(call "$api/latest" | jq -re .tag)
[[ $(printf '%s\n' "$latest" "$tag" | sort -V | tail -1) == "$tag" ]] ||
    { echo "release-publish.sh : $latest, plus récente, est déjà publiée" >&2; exit 1; }

git fetch -q --tags origin
[[ -n $(git tag -l "$tag") ]] || git tag "$tag"
[[ $(git rev-parse "$tag^{commit}") == $(git rev-parse HEAD) ]] ||
    { echo "release-publish.sh : $tag désigne un autre commit" >&2; exit 1; }
git push -q origin "$tag"

bash "$(dirname "$0")/release-notes.sh" "$previous" HEAD |
    jq -Rs --arg tag "$tag" --arg name "Temps de Jeu $version" '{tag: $tag, name: $name, draft: true, body: .}' |
    call -d @- "$api" > /dev/null
for file in "$dist"/*; do
    call -T "$file" -H 'Content-Type: application/octet-stream' \
        -H "X-Content-SHA256: $(sha256sum "$file" | cut -d' ' -f1)" "$api/tags/$tag/files/$(basename "$file")" > /dev/null
done
call -X PATCH -d '{"draft": false}' "$api/tags/$tag" > /dev/null
echo "Publiée : $tag"

# Le compte n'a qu'un Gio de stockage : seules les trois dernières versions gardent leurs fichiers. Les copies
# installées ne lisent que ceux de la dernière.
call "$api?limit=100" |
    jq -r '[.releases[] | select(.draft or .prerelease | not)] | .[3:][] | select(.fileCount > 0) | .tag' |
    while read -r old; do
        call "$api/tags/$old" | jq -r '.files[].name' |
            while read -r name; do call -X DELETE "$api/tags/$old/files/$name" > /dev/null; done
    done
