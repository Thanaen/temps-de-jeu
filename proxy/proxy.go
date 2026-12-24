package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"time"
)

// Les services interrogés. Le relais ne joint rien d'autre : ces adresses,
// complétées d'un identifiant numérique, et les images des hôtes permis.
const (
	steamItems    = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/"
	steamAssets   = "https://shared.steamstatic.com/store_item_assets/"
	gogGames      = "https://api.gog.com/v2/games/"
	latestRelease = "https://github.com/Thanaen/temps-de-jeu/releases/latest"
	releasesPath  = "/Thanaen/temps-de-jeu/releases"
	releaseFiles  = "https://github.com/Thanaen/temps-de-jeu/releases/"
)

// Les seuls hôtes d'où une jaquette peut venir. Un nom qui commence par un
// point vaut pour ses sous-domaines.
var imageHosts = []string{"shared.steamstatic.com", ".gog-statics.com"}

const (
	// Une réponse plus longue que ça n'est pas une fiche de jeu.
	jsonLimit = 4 << 20
	// Une jaquette de 300 × 450 pèse quelques dizaines de Kio.
	imageLimit = 8 << 20
	// Le plus grand identifiant accepté : un appid Steam tient sur 32 bits,
	// un identifiant GOG sur dix chiffres.
	maxID = 1<<40 - 1

	// Requêtes en cours vers l'amont, par instance : au-delà, la requête
	// attend une place, puis reçoit 503.
	upstreamSlots = 16
	slotWait      = 5 * time.Second

	// Ce qu'une instance garde des fiches, pour qu'une jaquette demandée
	// juste après sa fiche ne redemande pas la fiche.
	memoTTL  = 10 * time.Minute
	memoSize = 4096

	upstreamTimeout = 10 * time.Second
	maxRedirects    = 3
	userAgent       = "temps-de-jeu-proxy (+https://github.com/Thanaen/temps-de-jeu)"
)

// Durées de cache du CDN de Vercel, partagé par tous les utilisateurs : une
// fiche demandée une fois sert à tous et n'est pas redemandée à la boutique.
const (
	cacheGame    = "public, max-age=0, s-maxage=604800, stale-while-revalidate=2592000"
	cacheUnknown = "public, max-age=0, s-maxage=86400"
	cacheRelease = "public, max-age=0, s-maxage=900, stale-while-revalidate=3600"
	noStore      = "no-store"
)

var (
	errUpstream = errors.New("réponse inattendue du service interrogé")
	errBusy     = errors.New("trop de requêtes en cours")
	errTooLarge = errors.New("réponse trop longue")
)

type proxy struct {
	client *http.Client
	slots  chan struct{}
	wait   time.Duration
	shops  map[string]func(context.Context, uint64) (game, error)
	memo   *memo
}

// Le relais, qui joint l'amont par `transport` et attend une place au plus
// `wait`.
func newProxy(transport http.RoundTripper, wait time.Duration) *proxy {
	p := &proxy{
		client: &http.Client{
			Transport: transport,
			Timeout:   upstreamTimeout,
			// Seule une image suit une redirection, et seulement vers un
			// hôte permis ; le lien de GitHub se lit dans sa redirection.
			CheckRedirect: func(req *http.Request, via []*http.Request) error {
				if len(via) > maxRedirects || !allowedImage(req.URL) {
					return http.ErrUseLastResponse
				}
				return nil
			},
		},
		slots: make(chan struct{}, upstreamSlots),
		wait:  wait,
		memo:  &memo{entries: map[gameKey]memoEntry{}},
	}
	p.shops = map[string]func(context.Context, uint64) (game, error){
		"steam": p.fetchSteam,
		"gog":   p.fetchGog,
	}
	return p
}

// Le transport de production : l'amont est joint directement, jamais par
// un proxy de l'environnement.
func directTransport() http.RoundTripper {
	transport := http.DefaultTransport.(*http.Transport).Clone()
	transport.Proxy = nil
	return transport
}

func (p *proxy) routes() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /{$}", serveHome)
	mux.HandleFunc("GET /v1/release/latest", p.serveRelease)
	mux.HandleFunc("GET /updates/{file}", serveUpdate)
	mux.HandleFunc("GET /v1/{shop}/{id}", p.serveGame)
	mux.HandleFunc("GET /v1/{shop}/{id}/cover", p.serveCover)
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h := w.Header()
		h.Set("Cache-Control", noStore)
		h.Set("X-Content-Type-Options", "nosniff")
		// Un paramètre ou un caractère encodé (`st%65am`) ferait une entrée
		// de cache de plus, et une requête de plus vers l'amont : une seule
		// écriture par adresse.
		if r.URL.RawQuery != "" || r.URL.ForceQuery || r.URL.RawPath != "" {
			http.Error(w, "adresse hors contrat", http.StatusBadRequest)
			return
		}
		mux.ServeHTTP(w, r)
	})
}

func serveHome(w http.ResponseWriter, _ *http.Request) {
	w.Header().Set("Content-Type", "text/plain; charset=utf-8")
	io.WriteString(w, "Relais de Temps de Jeu, sans journal : https://github.com/Thanaen/temps-de-jeu\n")
}

// Une boutique et l'identifiant d'un jeu chez elle.
type gameKey struct {
	shop string
	id   uint64
}

// La boutique et l'identifiant de l'adresse. L'identifiant doit être écrit
// en chiffres, sans zéro en tête : une seule adresse par jeu, donc une seule
// entrée de cache.
func (p *proxy) parseKey(r *http.Request) (gameKey, bool) {
	shop, raw := r.PathValue("shop"), r.PathValue("id")
	if _, ok := p.shops[shop]; !ok {
		return gameKey{}, false
	}
	id, err := strconv.ParseUint(raw, 10, 64)
	if err != nil || id == 0 || id > maxID || strconv.FormatUint(id, 10) != raw {
		return gameKey{}, false
	}
	return gameKey{shop, id}, true
}

// Ce que la boutique dit d'un jeu.
type game struct {
	known bool
	name  string
	// Adresse de la jaquette chez la boutique ; jamais montrée à l'app.
	coverURL *url.URL
}

type gameJSON struct {
	Known bool   `json:"known"`
	Name  string `json:"name,omitempty"`
	// Absent pour un jeu inconnu, d'où le pointeur : `false` doit paraître.
	Cover *bool `json:"cover,omitempty"`
}

func (p *proxy) serveGame(w http.ResponseWriter, r *http.Request) {
	key, ok := p.parseKey(r)
	if !ok {
		http.NotFound(w, r)
		return
	}
	g, err := p.lookup(r.Context(), key)
	if err != nil {
		fail(w, err)
		return
	}
	out := gameJSON{Known: g.known}
	cache := cacheUnknown
	if g.known {
		cache = cacheGame
		cover := g.coverURL != nil
		out.Name, out.Cover = g.name, &cover
	}
	body, _ := json.Marshal(out)
	h := w.Header()
	h.Set("Content-Type", "application/json")
	h.Set("Cache-Control", cache)
	w.Write(body)
}

func (p *proxy) serveCover(w http.ResponseWriter, r *http.Request) {
	key, ok := p.parseKey(r)
	if !ok {
		http.NotFound(w, r)
		return
	}
	g, err := p.lookup(r.Context(), key)
	if err != nil {
		fail(w, err)
		return
	}
	if g.coverURL == nil {
		noCover(w)
		return
	}
	reply, err := p.fetch(r.Context(), g.coverURL.String(), "image/*", imageLimit)
	switch {
	case errors.Is(err, errTooLarge):
		noCover(w)
		return
	case err != nil:
		fail(w, err)
		return
	case reply.status == http.StatusNotFound,
		reply.status >= 300 && reply.status < 400:
		noCover(w)
		return
	case reply.status != http.StatusOK:
		fail(w, errUpstream)
		return
	}
	kind := imageType(reply.body)
	if kind == "" {
		noCover(w)
		return
	}
	h := w.Header()
	h.Set("Content-Type", kind)
	h.Set("Content-Length", strconv.Itoa(len(reply.body)))
	h.Set("Cache-Control", cacheGame)
	w.Write(reply.body)
}

// Le jeu n'a pas de jaquette : 404, gardé un jour par le CDN.
func noCover(w http.ResponseWriter) {
	w.Header().Set("Cache-Control", cacheUnknown)
	http.Error(w, "pas de jaquette", http.StatusNotFound)
}

type releaseJSON struct {
	Tag *string `json:"tag"`
}

// La dernière version publiée, lue dans la redirection du lien « latest » de
// GitHub : `/releases/tag/<étiquette>`, ou `/releases` s'il n'y en a aucune.
func (p *proxy) serveRelease(w http.ResponseWriter, r *http.Request) {
	reply, err := p.fetch(r.Context(), latestRelease, "text/html", 0)
	if err != nil {
		fail(w, err)
		return
	}
	var out releaseJSON
	switch {
	case reply.location == nil:
		fail(w, errUpstream)
		return
	case reply.location.Path == releasesPath:
	default:
		tag, ok := strings.CutPrefix(reply.location.Path, releasesPath+"/tag/")
		if !ok || tag == "" || strings.Contains(tag, "/") {
			fail(w, errUpstream)
			return
		}
		out.Tag = &tag
	}
	body, _ := json.Marshal(out)
	sum := sha256.Sum256(body)
	h := w.Header()
	h.Set("Cache-Control", cacheRelease)
	h.Set("Content-Type", "application/json")
	h.Set("ETag", `"`+hex.EncodeToString(sum[:8])+`"`)
	// Répond 304 à un `If-None-Match` qui correspond.
	http.ServeContent(w, r, "", time.Time{}, bytes.NewReader(body))
}

// Un paquet de Velopack, qui porte sa version, donc celle de son étiquette.
// Celui d'un canal Linux porte aussi le nom du canal.
var packageName = regexp.MustCompile(
	`^Thanaen\.TempsDeJeu-(\d+\.\d+\.\d+)(?:-linux|-linux-arm64)?-(?:full|delta)\.nupkg$`)

// Les listes de paquets, une par canal : seule compte celle de la dernière
// version.
var updateFeeds = map[string]bool{
	"releases.win.json":         true,
	"releases.linux.json":       true,
	"releases.linux-arm64.json": true,
}

// L'app installée lit ici la liste des paquets de son canal, puis les paquets.
// Le relais la renvoie vers GitHub, qui publie ces fichiers : ils sont trop
// lourds pour passer par ici, et rien n'y parle d'un jeu.
func serveUpdate(w http.ResponseWriter, r *http.Request) {
	file := r.PathValue("file")
	var target string
	if version := packageName.FindStringSubmatch(file); version != nil {
		target = releaseFiles + "download/v" + version[1] + "/" + file
	} else if updateFeeds[file] {
		target = releaseFiles + "latest/download/" + file
	} else {
		http.NotFound(w, r)
		return
	}
	// `noStore` : une version est lue dès qu'elle est publiée.
	http.Redirect(w, r, target, http.StatusFound)
}

// Le jeu, gardé quelques minutes par l'instance.
func (p *proxy) lookup(ctx context.Context, key gameKey) (game, error) {
	if g, ok := p.memo.get(key); ok {
		return g, nil
	}
	g, err := p.shops[key.shop](ctx, key.id)
	if err == nil {
		p.memo.put(key, g)
	}
	return g, err
}

type steamItemsJSON struct {
	Response struct {
		StoreItems []struct {
			Success int    `json:"success"`
			Name    string `json:"name"`
			Assets  *struct {
				AssetURLFormat string `json:"asset_url_format"`
				// 300 × 450 : assez pour la fiche, quatre fois moins lourd
				// que `_2x`.
				LibraryCapsule string `json:"library_capsule"`
			} `json:"assets"`
		} `json:"store_items"`
	} `json:"response"`
}

// Le jeu Steam `appid`, par l'API de la boutique : l'identifiant et un pays
// fixe, « US », sans quoi elle ne rend rien.
func (p *proxy) fetchSteam(ctx context.Context, appid uint64) (game, error) {
	input := fmt.Sprintf(
		`{"ids":[{"appid":%d}],"context":{"country_code":"US"},"data_request":{"include_assets":true}}`,
		appid,
	)
	reply, err := p.fetch(ctx, steamItems+"?"+url.Values{"input_json": {input}}.Encode(), "application/json", jsonLimit)
	if err != nil {
		return game{}, err
	}
	// L'identifiant est dans la demande, pas dans l'adresse : un 404 dit
	// que l'API a bougé, pas que le jeu est inconnu.
	if reply.status != http.StatusOK {
		return game{}, errUpstream
	}
	var items steamItemsJSON
	if err := json.Unmarshal(reply.body, &items); err != nil {
		return game{}, errUpstream
	}
	// Une liste vide dit que la demande n'a pas été comprise : une erreur,
	// pas un jeu inconnu.
	if len(items.Response.StoreItems) == 0 {
		return game{}, errUpstream
	}
	item := items.Response.StoreItems[0]
	if item.Success != 1 {
		return game{}, nil
	}
	g := game{known: true, name: strings.TrimSpace(item.Name)}
	if a := item.Assets; a != nil && a.LibraryCapsule != "" && strings.Contains(a.AssetURLFormat, "${FILENAME}") {
		g.coverURL = parseImage(steamAssets + strings.ReplaceAll(a.AssetURLFormat, "${FILENAME}", a.LibraryCapsule))
	}
	return g, nil
}

type gogGameJSON struct {
	Links *struct {
		BoxArt *struct {
			Href string `json:"href"`
		} `json:"boxArtImage"`
	} `json:"_links"`
	Embedded *struct {
		Product *struct {
			Title string `json:"title"`
		} `json:"product"`
	} `json:"_embedded"`
}

// Le jeu GOG `id`, par l'API des produits : son titre et sa jaquette
// verticale (celle de GOG Galaxy).
func (p *proxy) fetchGog(ctx context.Context, id uint64) (game, error) {
	reply, err := p.fetch(ctx, gogGames+strconv.FormatUint(id, 10), "application/json", jsonLimit)
	if err != nil {
		return game{}, err
	}
	switch reply.status {
	case http.StatusOK:
	case http.StatusNotFound:
		return game{}, nil
	default:
		return game{}, errUpstream
	}
	var g gogGameJSON
	if err := json.Unmarshal(reply.body, &g); err != nil {
		return game{}, errUpstream
	}
	out := game{known: true}
	if e := g.Embedded; e != nil && e.Product != nil {
		out.name = strings.TrimSpace(e.Product.Title)
	}
	if l := g.Links; l != nil && l.BoxArt != nil {
		out.coverURL = parseImage(l.BoxArt.Href)
	}
	return out, nil
}

// `raw`, s'il désigne une image chez un hôte permis ; sinon nil : le relais
// ne va chercher d'image nulle part ailleurs.
func parseImage(raw string) *url.URL {
	u, err := url.Parse(raw)
	if err != nil || !allowedImage(u) {
		return nil
	}
	return u
}

// En HTTPS, sans port ni identifiants, chez un hôte permis.
func allowedImage(u *url.URL) bool {
	if u.Scheme != "https" || u.User != nil || u.Port() != "" {
		return false
	}
	host := u.Hostname()
	for _, allowed := range imageHosts {
		if host == allowed || strings.HasPrefix(allowed, ".") && strings.HasSuffix(host, allowed) {
			return true
		}
	}
	return false
}

// Ce que l'amont a répondu.
type reply struct {
	status int
	// La redirection, s'il en demande une qui n'a pas été suivie.
	location *url.URL
	// Le corps d'une réponse 200, lu jusqu'à la limite.
	body []byte
}

// Une requête vers l'amont, construite de zéro : rien de la requête de
// l'app (adresse, en-têtes) n'y passe. Elle attend d'abord une place, rendue
// dès la réponse lue. Le corps d'une réponse 200 est lu jusqu'à `limit`
// octets ; au-delà, `errTooLarge`.
func (p *proxy) fetch(ctx context.Context, target, accept string, limit int64) (reply, error) {
	timer := time.NewTimer(p.wait)
	defer timer.Stop()
	select {
	case p.slots <- struct{}{}:
	case <-timer.C:
		return reply{}, errBusy
	case <-ctx.Done():
		return reply{}, ctx.Err()
	}
	defer func() { <-p.slots }()

	req, err := http.NewRequestWithContext(ctx, http.MethodGet, target, nil)
	if err != nil {
		return reply{}, err
	}
	req.Header.Set("User-Agent", userAgent)
	req.Header.Set("Accept", accept)
	resp, err := p.client.Do(req)
	if err != nil {
		return reply{}, err
	}
	defer resp.Body.Close()
	out := reply{status: resp.StatusCode}
	if location, err := resp.Location(); err == nil {
		out.location = location
	}
	if resp.StatusCode == http.StatusOK && limit > 0 {
		body, err := io.ReadAll(io.LimitReader(resp.Body, limit+1))
		if err != nil {
			return reply{}, err
		}
		if int64(len(body)) > limit {
			return reply{}, errTooLarge
		}
		out.body = body
	}
	return out, nil
}

// Le type d'une image JPEG, PNG ou WebP, reconnue à ses premiers octets ;
// vide si ce n'en est pas une.
func imageType(b []byte) string {
	switch {
	case len(b) >= 3 && b[0] == 0xFF && b[1] == 0xD8 && b[2] == 0xFF:
		return "image/jpeg"
	case len(b) >= 8 && string(b[:8]) == "\x89PNG\r\n\x1a\n":
		return "image/png"
	case len(b) >= 12 && string(b[:4]) == "RIFF" && string(b[8:12]) == "WEBP":
		return "image/webp"
	}
	return ""
}

// 503 quand le relais est plein, 504 quand l'amont tarde, 502 sinon ;
// jamais gardé en cache.
func fail(w http.ResponseWriter, err error) {
	var netErr net.Error
	switch {
	case errors.Is(err, errBusy):
		w.Header().Set("Retry-After", "60")
		http.Error(w, err.Error(), http.StatusServiceUnavailable)
	case errors.As(err, &netErr) && netErr.Timeout():
		http.Error(w, "le service interrogé ne répond pas", http.StatusGatewayTimeout)
	default:
		http.Error(w, errUpstream.Error(), http.StatusBadGateway)
	}
}

type memoEntry struct {
	game    game
	expires time.Time
}

// Les fiches récentes d'une instance, vidées d'un coup quand elles sont
// trop nombreuses.
type memo struct {
	mu      sync.Mutex
	entries map[gameKey]memoEntry
}

func (m *memo) get(key gameKey) (game, bool) {
	m.mu.Lock()
	defer m.mu.Unlock()
	e, ok := m.entries[key]
	if !ok || time.Now().After(e.expires) {
		return game{}, false
	}
	return e.game, true
}

func (m *memo) put(key gameKey, g game) {
	m.mu.Lock()
	defer m.mu.Unlock()
	if len(m.entries) >= memoSize {
		clear(m.entries)
	}
	m.entries[key] = memoEntry{game: g, expires: time.Now().Add(memoTTL)}
}
