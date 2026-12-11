# Relais réseau de Temps de Jeu

Petit serveur Go par lequel passent toutes les requêtes Internet de l'app : nom officiel et jaquette des jeux Steam et GOG, et dernière version publiée. Steam, GOG et GitHub ne voient que l'adresse du relais, jamais celle de l'utilisateur à côté de ses jeux.

Le contrat (adresses, réponses, durées de cache, garanties) est dans [`specs/001-suivi-temps-de-jeu/contracts/proxy.md`](../specs/001-suivi-temps-de-jeu/contracts/proxy.md).

## Développer

```sh
go test -race ./...
PORT=3000 go run .
curl http://localhost:3000/v1/release/latest
```

Aucune dépendance hors de la bibliothèque standard. Le relais n'écrit aucun journal : n'ajoutez pas de `log.Print` sur le chemin d'une requête.

## Déployer

Projet Vercel relié à ce dépôt :

- **Root Directory** : `proxy`. Le préréglage Go (`vercel.json`, `"framework": "go"`) compile `main.go` et le lance avec `PORT`.
- `ignoreCommand` ne déploie que si `proxy/` a changé depuis le dernier déploiement de la branche (`VERCEL_GIT_PREVIOUS_SHA`), ou dans le dernier commit d'une branche jamais déployée : les autres PR du dépôt ne déclenchent rien. Un commit introuvable fait échouer `git diff`, et le déploiement a lieu.
- Projet Vercel `temps-de-jeu-proxy`. Domaine : `temps-de-jeu.thanaen.dev`, un enregistrement `CNAME` vers Vercel chez Cloudflare, en « DNS only » : le proxy de Cloudflare verrait lui aussi les adresses IP.
- Pare-feu (Firewall → règle personnalisée, réglée dans le tableau de bord) : chemin qui commence par `/v1/`, limite de débit en fenêtre fixe, 300 requêtes par 60 secondes par adresse IP, au-delà 429. Le pare-feu ne montre que les adresses qu'il a bloquées.
- Aucune variable d'environnement, aucun secret.
- Journaux : Vercel garde un journal technique des requêtes (1 heure sur Hobby, 1 jour sur Pro) qu'on ne peut pas couper. N'ajoutez ni drain de journaux, ni Observability Plus, ni Web Analytics à ce projet.
