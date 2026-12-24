#!/usr/bin/env bash
# Écrit les notes d'une version, en français puis en anglais : les lignes des
# fichiers de changes/ ajoutés depuis la version précédente
# (changes/README.md). La première version n'a rien à quoi se comparer.
#
#   scripts/release-notes.sh <étiquette précédente, ou vide> <commit>
set -euo pipefail

previous=$1
target=${2:?usage : release-notes.sh <étiquette précédente, ou vide> <commit>}

if [[ -z $previous ]]; then
    printf '## En bref\n\n- Première version publiée de Temps de Jeu.\n\n'
    printf '## In short\n\n- First published version of Temps de Jeu.\n'
    exit 0
fi

# Lue à part : dans une substitution de processus, un échec de git passerait
# pour « rien à annoncer ».
added=$(git log --diff-filter=A --name-only --format= "$previous..$target" -- ':/changes/*.md' | sort -u)

fr=() en=()
while IFS= read -r path; do
    [[ -n $path ]] || continue
    # Un fichier ajouté puis retiré depuis n'a rien à annoncer.
    git cat-file -e "$target:$path" 2>/dev/null || continue
    while IFS= read -r line; do
        line=${line%$'\r'}
        case $line in
            "fr: "*) fr+=("- ${line#fr: }") ;;
            "en: "*) en+=("- ${line#en: }") ;;
        esac
    done < <(git show "$target:$path")
done <<< "$added"

if ((${#fr[@]} == 0)); then
    fr=("- Pas de changement visible dans l’application.")
    en=("- No visible change to the app.")
fi
printf '%s\n' "## En bref" "" "${fr[@]}" "" "## In short" "" "${en[@]}"
