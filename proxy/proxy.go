package main

import (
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
	"strconv"
	"strings"
	"sync"
	"time"
)

// Les adresses des services interrogés ; les tests les remplacent par un
// serveur local.
type upstreams struct {
	// GetItems de l'API de la boutique Steam.
	steamItems string
	// Préfixe des images de la boutique Steam.
	steamAssets string
	// Fiche d'un jeu dans l'API GOG, sans l'identifiant.
	gogGames string
	// Lien « dernière version » de GitHub, qui redirige vers son étiquette.
	latestRelease string
	// Les seuls hôtes d'où une jaquette peut venir. Un nom qui commence par
	// un point vaut pour ses sous-domaines.
	imageHosts []string
	// Faux pour les tests seulement : un serveur local parle HTTP.
	httpsOnly bool
}

func publicUpstreams() upstreams {
	return upstreams{
		steamItems:    "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/",
		steamAssets:   "https://shared.steamstatic.com/store_item_assets/",
		gogGames:      "https://api.gog.com/v2/games/",
		latestRelease: "https://github.com/Thanaen/temps-de-jeu/releases/latest",
		imageHosts:    []string{"shared.steamstatic.com", ".gog-statics.com"},
		httpsOnly:     true,
	}
}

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
	slots    = 16
	slotWait = 5 * time.Second

	// Ce qu'une instance garde des fiches, pour qu'une jaquette demandée
	// juste après sa fiche ne redemande pas la fiche.
	memoTTL  = 10 * time.Minute
	memoSize = 4096

	upstreamTimeout = 10 * time.Second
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

var errUpstream = errors.New("réponse inattendue du service interrogé")

type proxy struct {
	up    upstreams
	http  *http.Client
	slots chan struct{}
	wait  time.Duration
	memo  *memo
}

func newProxy(up upstreams) *proxy {
	transport := http.DefaultTransport.(*http.Transport).Clone()
	// L'amont est joint directement, jamais par un proxy de l'environnement.
	transport.Proxy = nil
	return &proxy{
		up: up,
		http: &http.Client{
			Transport: transport,
			Timeout:   upstreamTimeout,
			// Aucune redirection n'est suivie : une image ne peut pas
			// sortir des hôtes permis, et le lien de GitHub se lit dans sa
			// redirection même.
			CheckRedirect: func(*http.Request, []*http.Request) error {
				return http.ErrUseLastResponse
			},
		},
		slots: make(chan struct{}, slots),
		wait:  slotWait,
		memo:  &memo{entries: map[string]memoEntry{}},
	}
}

func (p *proxy) routes() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /{$}", home)
	mux.HandleFunc("GET /v1/release/latest", p.release)
	mux.HandleFunc("GET /v1/{shop}/{id}", p.game)
	mux.HandleFunc("GET /v1/{shop}/{id}/cover", p.cover)
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h := w.Header()
		h.Set("Cache-Control", noStore)
		h.Set("X-Content-Type-Options", "nosniff")
		// Un paramètre ferait une entrée de cache de plus, et une requête
		// de plus vers l'amont : aucun n'est permis.
		if r.URL.RawQuery != "" || r.URL.ForceQuery {
			http.Error(w, "aucun paramètre n'est accepté", http.StatusBadRequest)
			return
		}
		mux.ServeHTTP(w, r)
	})
}

func home(w http.ResponseWriter, _ *http.Request) {
	w.Header().Set("Content-Type", "text/plain; charset=utf-8")
	io.WriteString(w, "Relais de Temps de Jeu, sans journal : https://github.com/Thanaen/temps-de-jeu\n")
}

// Une boutique et l'identifiant d'un jeu chez elle.
type gameKey struct {
	shop string
	id   uint64
}

func (k gameKey) String() string {
	return k.shop + "/" + strconv.FormatUint(k.id, 10)
}

// La boutique et l'identifiant de l'adresse. L'identifiant doit être écrit
// en chiffres, sans zéro en tête : une seule adresse par jeu, donc une seule
// entrée de cache.
func parseKey(r *http.Request) (gameKey, bool) {
	shop, raw := r.PathValue("shop"), r.PathValue("id")
	if shop != "steam" && shop != "gog" {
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
	coverURL string
}

type gameJSON struct {
	Known bool    `json:"known"`
	Name  *string `json:"name,omitempty"`
	Cover *bool   `json:"cover,omitempty"`
}

func (p *proxy) game(w http.ResponseWriter, r *http.Request) {
	key, ok := parseKey(r)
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
		cover := g.coverURL != ""
		out.Cover = &cover
		if g.name != "" {
			out.Name = &g.name
		}
	}
	body, _ := json.Marshal(out)
	h := w.Header()
	h.Set("Content-Type", "application/json")
	h.Set("Cache-Control", cache)
	w.Write(body)
}

func (p *proxy) cover(w http.ResponseWriter, r *http.Request) {
	key, ok := parseKey(r)
	if !ok {
		http.NotFound(w, r)
		return
	}
	g, err := p.lookup(r.Context(), key)
	if err != nil {
		fail(w, err)
		return
	}
	if g.coverURL == "" {
		noCover(w)
		return
	}
	resp, err := p.fetch(r.Context(), g.coverURL, "image/*")
	if err != nil {
		fail(w, err)
		return
	}
	defer resp.Body.Close()
	switch resp.StatusCode {
	case http.StatusOK:
	case http.StatusNotFound:
		noCover(w)
		return
	default:
		fail(w, errUpstream)
		return
	}
	bytes, err := readLimited(resp.Body, imageLimit)
	if err != nil {
		fail(w, err)
		return
	}
	kind := imageType(bytes)
	if kind == "" {
		noCover(w)
		return
	}
	h := w.Header()
	h.Set("Content-Type", kind)
	h.Set("Content-Length", strconv.Itoa(len(bytes)))
	h.Set("Cache-Control", cacheGame)
	w.Write(bytes)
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
func (p *proxy) release(w http.ResponseWriter, r *http.Request) {
	resp, err := p.fetch(r.Context(), p.up.latestRelease, "text/html")
	if err != nil {
		fail(w, err)
		return
	}
	resp.Body.Close()
	var out releaseJSON
	switch resp.StatusCode {
	case http.StatusFound, http.StatusMovedPermanently, http.StatusSeeOther, http.StatusTemporaryRedirect:
		location, err := resp.Location()
		if err != nil {
			fail(w, errUpstream)
			return
		}
		path := location.Path
		if i := strings.LastIndex(path, "/releases/tag/"); i >= 0 {
			tag := path[i+len("/releases/tag/"):]
			if tag == "" || strings.Contains(tag, "/") {
				fail(w, errUpstream)
				return
			}
			out.Tag = &tag
		} else if !strings.HasSuffix(path, "/releases") {
			fail(w, errUpstream)
			return
		}
	default:
		fail(w, errUpstream)
		return
	}
	body, _ := json.Marshal(out)
	sum := sha256.Sum256(body)
	etag := `"` + hex.EncodeToString(sum[:8]) + `"`
	h := w.Header()
	h.Set("Cache-Control", cacheRelease)
	h.Set("ETag", etag)
	if r.Header.Get("If-None-Match") == etag {
		w.WriteHeader(http.StatusNotModified)
		return
	}
	h.Set("Content-Type", "application/json")
	w.Write(body)
}

// Le jeu, gardé quelques minutes par l'instance.
func (p *proxy) lookup(ctx context.Context, key gameKey) (game, error) {
	if g, ok := p.memo.get(key.String()); ok {
		return g, nil
	}
	var (
		g   game
		err error
	)
	switch key.shop {
	case "steam":
		g, err = p.steam(ctx, key.id)
	default:
		g, err = p.gog(ctx, key.id)
	}
	if err == nil {
		p.memo.put(key.String(), g)
	}
	return g, err
}

type steamItems struct {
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
func (p *proxy) steam(ctx context.Context, appid uint64) (game, error) {
	input := fmt.Sprintf(
		`{"ids":[{"appid":%d}],"context":{"country_code":"US"},"data_request":{"include_assets":true}}`,
		appid,
	)
	body, status, err := p.getJSON(ctx, p.up.steamItems+"?"+url.Values{"input_json": {input}}.Encode())
	if err != nil {
		return game{}, err
	}
	// L'identifiant est dans la demande, pas dans l'adresse : un 404 dit
	// que l'API a bougé, pas que le jeu est inconnu.
	if status != http.StatusOK {
		return game{}, errUpstream
	}
	var items steamItems
	if err := json.Unmarshal(body, &items); err != nil {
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
		g.coverURL = p.allowedImage(p.up.steamAssets + strings.ReplaceAll(a.AssetURLFormat, "${FILENAME}", a.LibraryCapsule))
	}
	return g, nil
}

type gogGame struct {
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
func (p *proxy) gog(ctx context.Context, id uint64) (game, error) {
	body, status, err := p.getJSON(ctx, p.up.gogGames+strconv.FormatUint(id, 10))
	if err != nil {
		return game{}, err
	}
	switch status {
	case http.StatusOK:
	case http.StatusNotFound:
		return game{}, nil
	default:
		return game{}, errUpstream
	}
	var g gogGame
	if err := json.Unmarshal(body, &g); err != nil {
		return game{}, errUpstream
	}
	out := game{known: true}
	if e := g.Embedded; e != nil && e.Product != nil {
		out.name = strings.TrimSpace(e.Product.Title)
	}
	if l := g.Links; l != nil && l.BoxArt != nil {
		out.coverURL = p.allowedImage(l.BoxArt.Href)
	}
	return out, nil
}

// `raw` s'il désigne une image chez un hôte permis, en HTTPS ; sinon vide :
// le relais ne va chercher d'image nulle part ailleurs.
func (p *proxy) allowedImage(raw string) string {
	u, err := url.Parse(raw)
	if err != nil || u.User != nil || u.Port() != "" && p.up.httpsOnly {
		return ""
	}
	if u.Scheme != "https" && (p.up.httpsOnly || u.Scheme != "http") {
		return ""
	}
	host := u.Hostname()
	for _, allowed := range p.up.imageHosts {
		if host == allowed || strings.HasPrefix(allowed, ".") && strings.HasSuffix(host, allowed) {
			return u.String()
		}
	}
	return ""
}

func (p *proxy) getJSON(ctx context.Context, target string) ([]byte, int, error) {
	resp, err := p.fetch(ctx, target, "application/json")
	if err != nil {
		return nil, 0, err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return nil, resp.StatusCode, nil
	}
	body, err := readLimited(resp.Body, jsonLimit)
	return body, resp.StatusCode, err
}

// Une requête vers l'amont, construite de zéro : rien de la requête de
// l'app (adresse, en-têtes) n'y passe. Elle attend d'abord une place.
func (p *proxy) fetch(ctx context.Context, target, accept string) (*http.Response, error) {
	timer := time.NewTimer(p.wait)
	defer timer.Stop()
	select {
	case p.slots <- struct{}{}:
	case <-timer.C:
		return nil, errBusy
	case <-ctx.Done():
		return nil, ctx.Err()
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, target, nil)
	if err != nil {
		<-p.slots
		return nil, err
	}
	req.Header.Set("User-Agent", userAgent)
	req.Header.Set("Accept", accept)
	resp, err := p.http.Do(req)
	if err != nil {
		<-p.slots
		return nil, err
	}
	resp.Body = &releasing{ReadCloser: resp.Body, slots: p.slots}
	return resp, nil
}

var errBusy = errors.New("trop de requêtes en cours")

// Rend la place quand le corps de la réponse est fermé.
type releasing struct {
	io.ReadCloser
	slots chan struct{}
	once  sync.Once
}

func (r *releasing) Close() error {
	err := r.ReadCloser.Close()
	r.once.Do(func() { <-r.slots })
	return err
}

func readLimited(body io.Reader, limit int64) ([]byte, error) {
	bytes, err := io.ReadAll(io.LimitReader(body, limit+1))
	if err != nil {
		return nil, err
	}
	if int64(len(bytes)) > limit {
		return nil, errUpstream
	}
	return bytes, nil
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
	var timeout net.Error
	switch {
	case errors.Is(err, errBusy):
		w.Header().Set("Retry-After", "60")
		http.Error(w, err.Error(), http.StatusServiceUnavailable)
	case errors.As(err, &timeout) && timeout.Timeout(), errors.Is(err, context.DeadlineExceeded):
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
	entries map[string]memoEntry
}

func (m *memo) get(key string) (game, bool) {
	m.mu.Lock()
	defer m.mu.Unlock()
	e, ok := m.entries[key]
	if !ok || time.Now().After(e.expires) {
		return game{}, false
	}
	return e.game, true
}

func (m *memo) put(key string, g game) {
	m.mu.Lock()
	defer m.mu.Unlock()
	if len(m.entries) >= memoSize {
		clear(m.entries)
	}
	m.entries[key] = memoEntry{game: g, expires: time.Now().Add(memoTTL)}
}
