# Contrat : relais réseau de l'app

L'app ne s'adresse jamais directement à Steam, à GOG ni à GitHub. Elle passe par un relais du projet, `https://temps-de-jeu.thanaen.dev`, pour que ces services ne voient pas l'adresse IP de l'utilisateur à côté des jeux auxquels il joue (FR-034, FR-038, principe III). Une seule exception : pour les fichiers d'une mise à jour, le relais renvoie l'app vers GitHub, qui voit alors son adresse IP mais aucun jeu. Le relais est un petit serveur Blood, hébergé sur Vercel comme conteneur ; son code est dans [`proxy/`](../../../proxy/).

## Ce que le relais garantit

- **Liste blanche stricte.** Le relais ne sait faire que les demandes ci-dessous. Il construit lui-même chaque adresse vers l'amont à partir d'un identifiant numérique, ou d'un nom de paquet au format fixé ; il ne suit aucune adresse donnée par l'app. Une image n'est suivie que chez `shared.steamstatic.com` et les sous-domaines de `gog-statics.com`, en HTTPS, sans port ni identifiants ; une redirection n'est suivie que vers ces mêmes hôtes, trois fois au plus. Les API de Steam, de GOG et le lien de GitHub ne sont jamais suivis ailleurs.
- **Rien de l'app ne passe à l'amont.** Chaque requête vers Steam, GOG ou GitHub est construite de zéro : `User-Agent` du relais, `Accept` et `Accept-Encoding: gzip`, rien d'autre. Ni l'adresse IP de l'app, ni ses en-têtes.
- **Aucun journal.** Le relais n'écrit aucune ligne par requête, et le serveur HTTP qu'il emploie n'en écrit pas non plus. Vercel garde, comme tout hébergeur, un journal technique des requêtes (chemin, adresse IP, heure) qu'on ne peut pas couper : 1 heure sur l'offre Hobby, 1 jour sur Pro. Le relais n'y ajoute rien.
- **Cache partagé.** Le CDN de Vercel garde les réponses : une fiche ou une jaquette demandée une fois sert à tous les utilisateurs, sans nouvelle requête à la boutique.
- **Anti-abus.** Une adresse n'a qu'une écriture : aucun paramètre (`?…`) ni caractère encodé (`%..`) n'est accepté (400), et un identifiant s'écrit en chiffres sans zéro en tête. Une instance n'a que 16 requêtes en cours vers l'amont : au-delà, une requête attend une place 5 secondes au plus, puis reçoit 503 avec `Retry-After`. Une règle du pare-feu de Vercel limite en plus le débit à 300 requêtes par minute et par adresse IP (429 au-delà, voir [`proxy/README.md`](../../../proxy/README.md)).

## Demandes

Toutes en `GET` (ou `HEAD`), sans paramètre. `{shop}` vaut `steam` ou `gog` ; `{id}` est l'identifiant du jeu dans la boutique, en chiffres sans zéro en tête (appid Steam, identifiant de produit GOG).

### `GET /v1/{shop}/{id}` : fiche d'un jeu

| Réponse | Sens | Cache du CDN |
| --- | --- | --- |
| `200 {"known":true,"name":"Hades","cover":true}` | Jeu connu. `name` est absent si la boutique n'en donne pas ; `cover` dit si une jaquette existe. | 7 jours, puis servi périmé jusqu'à 30 jours pendant la mise à jour |
| `200 {"known":false}` | La boutique ne connaît pas ce jeu : inutile de redemander. | 1 jour |
| `400`, `404`, `405`, `307` | Adresse hors contrat : paramètre ou caractère encodé (400), boutique inconnue ou identifiant mal écrit (404), autre méthode que `GET` (405), chemin à nettoyer (`..`, `//` : 307 vers le même relais). | aucun |
| `502`, `503`, `504` | La boutique a mal répondu, le relais est plein, ou la boutique ne répond pas : à retenter plus tard. | aucun |

Steam : `IStoreBrowseService/GetItems` avec l'appid et le pays fixe `US`, jaquette `library_capsule` (300 × 450). Une liste vide est une erreur (502), pas un jeu inconnu. GOG : `api.gog.com/v2/games/{id}`, titre dans `_embedded.product.title`, jaquette `_links.boxArtImage` ; un 404 de GOG est un jeu inconnu.

### `GET /v1/{shop}/{id}/cover` : jaquette

Une fiche qui dit `"cover":true` n'est pas une promesse : l'image peut manquer chez la boutique, et l'app traite alors le 404 comme « pas de jaquette ».

| Réponse | Sens | Cache du CDN |
| --- | --- | --- |
| `200`, `image/jpeg`, `image/png` ou `image/webp` | La jaquette, au plus 8 Mio, reconnue à ses premiers octets. | comme la fiche |
| `404` | Pas de jaquette : aucune, hors des hôtes permis, absente chez la boutique, redirigée ailleurs, plus de 8 Mio, ou pas une image. | 1 jour |
| `502`, `503`, `504` | Comme la fiche. | aucun |

### `GET /v1/release/latest` : dernière version publiée

| Réponse | Sens |
| --- | --- |
| `200 {"tag":"v1.2.0"}` avec `ETag` | Étiquette de la dernière version publiée de l'app. |
| `200 {"tag":null}` avec `ETag` | Aucune version publiée. |
| `304` | L'app a envoyé `If-None-Match` avec l'`ETag` courant. |
| `502`, `503`, `504` | À retenter le lendemain. |

Le relais lit la redirection du lien « latest » de GitHub (`github.com/Thanaen/temps-de-jeu/releases/latest` → `/releases/tag/<étiquette>`, ou `/releases` s'il n'y en a aucune) : pas d'API, donc pas de limite de débit partagée avec les autres clients de Vercel. Cache du CDN : 15 minutes, puis servi périmé jusqu'à une heure pendant la mise à jour.

### `GET /updates/{fichier}` : fichiers d'une mise à jour

Lus par une app installée quand une version plus récente existe ([packaging.md](packaging.md)).

| `{fichier}` | Réponse |
| --- | --- |
| `releases.win.json`, `releases.linux.json`, `releases.linux-arm64.json` | `302` vers le fichier de la dernière version publiée |
| `Thanaen.TempsDeJeu-<x.y.z>[-linux\|-linux-arm64]-<full\|delta>.nupkg` | `302` vers le fichier de la version `v<x.y.z>` |
| tout autre nom | `404` |

Le relais ne télécharge rien lui-même et ne vérifie pas que le fichier existe. Jamais gardé en cache : une version est lue dès sa publication.

### `GET /`

Une ligne de texte qui renvoie au dépôt.
