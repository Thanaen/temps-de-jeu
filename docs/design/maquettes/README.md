# Maquettes « Cadran »

Générateur des maquettes HTML du design system. Il sert à redessiner un écran ou à régénérer les tokens ; l'app elle-même n'en dépend pas.

Prérequis : Node 22. La mesure des hauteurs et les captures (`measure.mjs`, `shoot*.sh`, `film.sh`) demandent en plus `google-chrome` ; `film.sh` et `collect.sh` appellent aussi ImageMagick (`convert`, `identify`, `montage`).

```sh
cd src
for d in worst one lundi vide; do TDJ_DATA=$d node build.mjs; done   # jeux de données extrêmes
node build.mjs                                                       # écrans et planches dans ../out/
node measure.mjs && node build.mjs                                   # mesure les hauteurs des planches (../out/heights.json), puis reconstruit avec
node export-tokens.mjs                                               # régénère docs/design/tokens.json et pkg/ui/theme/theme.blood
```

- `cadran.mjs` : les écrans. `ds.mjs` : les planches du design system. `themes.mjs` : les tokens.
- `motion.json`, `motion-demo.mjs`, `motion.css` : recettes et démonstration des animations.
- `data-*.mjs` : jeux de données (démonstration, pire cas, tout à 1, lundi matin, premier lancement).
- `out/` est généré et n'est pas versionné.
- Les aperçus de `out/preview/` chargent les fontes depuis `fonts/all.css`, dossier non versionné : y placer Instrument Sans et Azeret Mono (licence OFL) avec leurs `@font-face`.
