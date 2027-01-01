# Relais réseau de Temps de Jeu

Petit serveur Blood par lequel passent toutes les requêtes Internet de l'app : nom officiel et jaquette des jeux Steam et GOG, et dernière version publiée. Steam, GOG et TanStack Source ne voient que l'adresse du relais, jamais celle de l'utilisateur à côté de ses jeux. Le relais renvoie aussi vers TanStack Source les fichiers d'une mise à jour (`/updates/`), qui voit alors l'adresse de l'utilisateur, mais aucun jeu.

Le contrat (adresses, réponses, durées de cache, garanties) est dans [`specs/001-suivi-temps-de-jeu/contracts/proxy.md`](../specs/001-suivi-temps-de-jeu/contracts/proxy.md).

## Développer

`proxy/` est un espace de travail Blood à part (`workspace.blood`, `package.lock`) : Vercel ne construit que ce dossier, et `blood check` à la racine du dépôt ne le voit pas. Toutes les commandes se lancent d'ici :

```sh
blood pkg fetch
blood check && blood lint && blood test
PORT=3000 blood run tdj.relay.main
curl http://localhost:3000/v1/release/latest
```

| Fichier | Rôle |
|---|---|
| `main.blood` | le serveur, ses limites et son arrêt |
| `relay.blood` | les adresses du contrat et leurs réponses |
| `shops.blood` | les fiches de Steam et de GOG, gardées dix minutes |
| `releases.blood` | la dernière version et les fichiers des mises à jour |
| `upstream.blood` | les requêtes vers l'amont : places, délais, tailles, hôtes d'images permis |

Les tests n'ouvrent aucune connexion : `http.Client.Stub` répond à la place des vraies adresses de production, qu'aucune variable d'environnement ne change. Le relais n'écrit aucun journal : n'ajoutez ni `std.Log` ni `println` sur le chemin d'une requête. Une panique (`assert`, indice hors limites, dépassement d'entier) arrête tout le relais, pas seulement la requête : une réponse de l'amont ne doit jamais pouvoir en provoquer une.

L'image se construit et se lance comme chez Vercel :

```sh
docker build -t relais . && docker run --rm -p 3000:80 relais
```

Le client TLS de Blood ne parle que TLS 1.3. Steam, GOG et TanStack Source le parlent tous ; un hôte qui n'accepterait que TLS 1.2 répondrait 502.

Pour changer de version de Blood : `toolchain` dans `workspace.blood`, `BLOOD_VERSION` et `BLOOD_SHA256` dans le `Dockerfile` (l'empreinte est dans le `SHA256SUMS.txt` de la version), puis `blood pkg lock`. La CI installe la version du `workspace.blood` de la racine : garder les deux pareilles.

## Déployer

Projet Vercel relié à la copie du dépôt sur GitHub, où n'arrive qu'un main dont la CI a réussi ([docs/forge.md](../docs/forge.md)) :

- **Root Directory** : `proxy`. `vercel.json` demande le préréglage conteneur (`"framework": "container"`), qui passe avant celui du tableau de bord : Vercel construit le `Dockerfile` et envoie les requêtes au port 80 de l'image. Les conteneurs sont en bêta chez Vercel et demandent Fluid compute.
- Dans le tableau de bord, vérifiez : Fluid compute activé, durée maximale d'une fonction d'au moins 30 secondes (une requête peut attendre 5 secondes une place, puis 10 secondes la fiche et 10 l'image), aucune commande de build, d'installation ou de sortie imposée, et aucune variable `PORT`.
- `ignoreCommand` ne déploie que si `proxy/` a changé depuis le dernier déploiement de la branche (`VERCEL_GIT_PREVIOUS_SHA`), ou dans le dernier commit d'une branche jamais déployée : le reste du dépôt ne déclenche rien. Si ce commit n'existe plus (branche repoussée en force) ou manque au clone, `git diff` sort en erreur (code 128), ce que Vercel prendrait pour un échec du déploiement : `|| exit 1` en fait « à construire », et le relais est construit.
- Projet Vercel `temps-de-jeu-proxy`. Domaine : `temps-de-jeu.thanaen.dev`, un enregistrement `CNAME` vers Vercel chez Cloudflare, en « DNS only » : le proxy de Cloudflare verrait lui aussi les adresses IP.
- Pare-feu (Firewall → règle personnalisée, réglée dans le tableau de bord) : chemin qui commence par `/v1/`, limite de débit en fenêtre fixe, 300 requêtes par 60 secondes par adresse IP, au-delà 429. Le pare-feu ne montre que les adresses qu'il a bloquées.
- Aucune variable d'environnement, aucun secret.
- Journaux : Vercel garde un journal technique des requêtes (1 heure sur Hobby, 1 jour sur Pro) qu'on ne peut pas couper. N'ajoutez ni drain de journaux, ni Observability Plus, ni Web Analytics à ce projet.
