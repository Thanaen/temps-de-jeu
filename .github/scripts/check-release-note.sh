#!/usr/bin/env bash
# Vérifie qu'une PR dont le titre commence par feat, fix ou perf ajoute
# une note de version dans changes/ (voir changes/README.md).
set -euo pipefail

if ! [[ "$TITLE" =~ ^(feat|fix|perf)(\(.+\))?!?: ]]; then
  echo "Titre « $TITLE » : pas de note de version demandée."
  exit 0
fi

status=0
notes=$(git diff --name-only --diff-filter=AM "$BASE"...HEAD -- 'changes/*.md' | grep -v '^changes/README.md$' || true)
if [ -z "$notes" ]; then
  echo "::error::Une PR feat, fix ou perf doit ajouter un fichier changes/<sujet>.md (voir changes/README.md)."
  exit 1
fi

for f in $notes; do
  grep -qE '^fr: .+' "$f" || { echo "::error file=$f::Ligne « fr: » manquante."; status=1; }
  grep -qE '^en: .+' "$f" || { echo "::error file=$f::Ligne « en: » manquante."; status=1; }
done
exit $status
