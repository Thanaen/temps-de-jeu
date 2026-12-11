# Contrat : relais réseau de l'app

L'app ne parle jamais directement à Steam, à GOG ni à GitHub. Elle passe par un relais du projet, `https://temps-de-jeu.thanaen.dev`, pour que ces services ne voient pas l'adresse IP de l'utilisateur à côté des jeux auxquels il joue (FR-034, FR-038, principe III). Le relais est un petit serveur Go hébergé sur Vercel, dans [`proxy/`](../../../proxy/).

## Ce que le relais garantit

- **Liste blanche stricte.** Le relais ne sait faire que les quatre demandes ci-dessous. Il construit lui-même chaque adresse vers l'amont à partir d'un identifiant numérique ; il ne suit aucune adresse donnée par l'app. Une image n'est suivie que chez `shared.steamstatic.com` et les sous-domaines de `gog-statics.com`, en HTTPS, sans redirection.
- **Rien de l'app ne passe à l'amont.** Chaque requête vers Steam, GOG ou GitHub est construite de zéro : `User-Agent` du relais, `Accept`, rien d'autre. Ni l'adresse IP de l'app, ni ses en-têtes.
- **Aucun journal.** Le relais n'écrit aucune ligne par requête, et jette le journal d'erreurs du serveur HTTP (qui citerait l'adresse du client). Vercel garde, comme tout hébergeur, un journal technique des requêtes (chemin, adresse IP, heure) qu'on ne peut pas couper : 1 heure sur l'offre Hobby, 1 jour sur Pro. Le relais n'y ajoute rien.
- **Cache partagé.** Le CDN de Vercel garde les réponses : une fiche ou une jaquette demandée une fois sert à tous les utilisateurs, sans nouvelle requête à la boutique.
- **Anti-abus.** Aucun paramètre d'adresse n'est accepté (`?…` : 400), un identifiant n'a qu'une écriture (chiffres, sans zéro en tête), et une instance n'a que 16 requêtes en cours vers l'amont : au-delà, 503.

## Demandes

Toutes en `GET` (ou `HEAD`), sans paramètre. `{shop}` vaut `steam` ou `gog` ; `{id}` est l'identifiant du jeu dans la boutique, en chiffres sans zéro en tête (appid Steam, identifiant de produit GOG).

### `GET /v1/{shop}/{id}` : fiche d'un jeu

| Réponse | Sens | Cache du CDN |
| --- | --- | --- |
| `200 {"known":true,"name":"Hades","cover":true}` | Jeu connu. `name` est absent si la boutique n'en donne pas ; `cover` dit si une jaquette existe. | 7 jours, puis servi périmé jusqu'à 30 jours pendant la mise à jour |
| `200 {"known":false}` | La boutique ne connaît pas ce jeu : inutile de redemander. | 1 jour |
| `404` | Adresse hors contrat (boutique inconnue, identifiant mal écrit). | aucun |
| `502`, `503`, `504` | La boutique a mal répondu, le relais est plein, ou la boutique ne répond pas : à retenter plus tard. | aucun |

Steam : `IStoreBrowseService/GetItems` avec l'appid et le pays fixe `US`, jaquette `library_capsule` (300 × 450). Une liste vide est une erreur (502), pas un jeu inconnu. GOG : `api.gog.com/v2/games/{id}`, titre dans `_embedded.product.title`, jaquette `_links.boxArtImage` ; un 404 de GOG est un jeu inconnu.

### `GET /v1/{shop}/{id}/cover` : jaquette

| Réponse | Sens | Cache du CDN |
| --- | --- | --- |
| `200`, `image/jpeg`, `image/png` ou `image/webp` | La jaquette, au plus 8 Mio, reconnue à ses premiers octets. | comme la fiche |
| `404` | Pas de jaquette (aucune, hors des hôtes permis, ou pas une image). | 1 jour |
| `502`, `503`, `504` | Comme la fiche. | aucun |

### `GET /v1/release/latest` : dernière version publiée

| Réponse | Sens |
| --- | --- |
| `200 {"tag":"v1.2.0"}` avec `ETag` | Étiquette de la dernière version publiée de l'app. |
| `200 {"tag":null}` avec `ETag` | Aucune version publiée. |
| `304` | L'app a envoyé `If-None-Match` avec l'`ETag` courant. |
| `502`, `503`, `504` | À retenter le lendemain. |

Le relais lit la redirection du lien « latest » de GitHub (`github.com/Thanaen/temps-de-jeu/releases/latest` → `/releases/tag/<étiquette>`, ou `/releases` s'il n'y en a aucune) : pas d'API, donc pas de limite de débit partagée avec les autres clients de Vercel. Cache du CDN : 15 minutes, puis servi périmé jusqu'à une heure pendant la mise à jour.

### `GET /`

Une ligne de texte qui renvoie au dépôt.
