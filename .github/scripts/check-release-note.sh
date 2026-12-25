#!/usr/bin/env bash
# Vérifie qu'une PR dont le titre commence par feat, fix ou perf ajoute
# une note de version dans changes/ (voir changes/README.md). Modifier une
# note suffit si elle n'est dans aucune version publiée :
# scripts/release-notes.sh n'annonce que les notes ajoutées depuis la dernière.
set -euo pipefail

if ! [[ "$TITLE" =~ ^(feat|fix|perf)(\(.+\))?!?: ]]; then
  echo "Titre « $TITLE » : pas de note de version demandée."
  exit 0
fi

# Sans version publiée, aucune note ne l'est.
published=$(git describe --tags --abbrev=0 --match 'v*' "$BASE" 2>/dev/null || true)
status=0
found=0
for f in $(git diff --name-only --diff-filter=AM "$BASE"...HEAD -- 'changes/*.md' ':!changes/README.md'); do
  if [ -n "$published" ] && git cat-file -e "$published:$f" 2>/dev/null; then
    echo "$f est déjà dans la version $published : la modifier n'annonce rien."
    continue
  fi
  found=1
  grep -qE '^fr: .+' "$f" || { echo "::error file=$f::Ligne « fr: » manquante."; status=1; }
  grep -qE '^en: .+' "$f" || { echo "::error file=$f::Ligne « en: » manquante."; status=1; }
done
if [ "$found" = 0 ]; then
  echo "::error::Une PR feat, fix ou perf doit ajouter un fichier changes/<sujet>.md (voir changes/README.md)."
  exit 1
fi
exit $status
