# Checklist qualité de la spécification : Amis de jeu

**But** : valider la complétude de la spec avant `/speckit-plan`
**Créée** : 2026-12-27
**Fonctionnalité** : [spec.md](../spec.md)

## Qualité du contenu

- [x] Pas de détail d'implémentation (langage, framework, API)
- [x] Centré sur la valeur pour l'utilisateur
- [x] Lisible par une personne non technique
- [x] Toutes les sections obligatoires remplies

## Complétude des exigences

- [x] Plus aucune marque de clarification en attente
- [x] Exigences testables et non ambiguës
- [x] Critères de succès mesurables
- [x] Critères de succès indépendants de la technique
- [x] Scénarios d'acceptation définis pour chaque story
- [x] Cas limites identifiés, chacun rattaché à une exigence
- [x] Périmètre délimité
- [x] Hypothèses et risques listés

## Prêt pour la suite

- [x] Chaque exigence visible est couverte par un scénario d'acceptation
- [x] Chaque story est testable indépendamment
- [x] La fonctionnalité tient en une seule livraison

## Notes

- FR-011 et FR-012 n'ont pas de scénario : elles se vérifient sur la base et sur un build sans la fonction `perso`.
- SC-001 et SC-002 demandent deux semaines de jeu réel. Ils ne peuvent pas être cochés à la livraison.
- « Salon », « serveur » et « Steam » sont le vocabulaire du joueur, pas des détails d'implémentation.
