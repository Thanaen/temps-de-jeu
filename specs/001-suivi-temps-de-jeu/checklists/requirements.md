# Checklist qualité de la spécification : Suivi automatique du temps de jeu

**But** : valider la complétude de la spec avant `/speckit-plan`
**Créée** : 2026-12-05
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

- [x] Chaque écran et chaque action de l'utilisateur sont couverts par un scénario d'acceptation
- [x] Chaque story est testable indépendamment
- [ ] La v1 tient en une seule livraison

## Notes

- Les interdits (FR-040 à FR-043) n'ont pas de scénario d'acceptation : ils se vérifient par revue du plan et du code.
- La spec couvre toute la v1. La story 1 à elle seule porte la détection sur trois OS et une dizaine de launchers : le plan devra la découper en livraisons.
- Les risques listés en fin de spec (premier plan sous Wayland, activité à la manette, anti-triche, source des métadonnées) peuvent conduire à amender des exigences au moment du plan.
- Relecture indépendante faite le 2026-12-06 ; ses constats sont intégrés.
