package main

import (
	"io"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"sync"
	"testing"
	"time"
)

var jpeg = []byte("\xFF\xD8\xFF\xE0 une jaquette")

// Un faux Steam, un faux GOG et un faux GitHub sur un seul serveur, qui
// note chaque requête reçue.
type fakeUpstream struct {
	t        *testing.T
	server   *httptest.Server
	mu       sync.Mutex
	requests []*http.Request
	handlers map[string]http.HandlerFunc
}

func newFake(t *testing.T) *fakeUpstream {
	f := &fakeUpstream{t: t, handlers: map[string]http.HandlerFunc{}}
	f.server = httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		f.mu.Lock()
		f.requests = append(f.requests, r.Clone(r.Context()))
		h, ok := f.handlers[r.URL.Path]
		f.mu.Unlock()
		if !ok {
			http.NotFound(w, r)
			return
		}
		h(w, r)
	}))
	t.Cleanup(f.server.Close)
	return f
}

func (f *fakeUpstream) on(path string, h http.HandlerFunc) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.handlers[path] = h
}

func (f *fakeUpstream) seen() []*http.Request {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]*http.Request(nil), f.requests...)
}

func (f *fakeUpstream) upstreams() upstreams {
	base := f.server.URL
	host, _ := url.Parse(base)
	return upstreams{
		steamItems:    base + "/steam/items",
		steamAssets:   base + "/steam/assets/",
		gogGames:      base + "/gog/games/",
		latestRelease: base + "/github/latest",
		imageHosts:    []string{host.Hostname()},
	}
}

// Le relais devant `f`, et ce qu'il répond à `path`, demandé comme l'app
// derrière un CDN qui ajoute l'adresse du client.
func get(t *testing.T, f *fakeUpstream, p *proxy, path string, headers ...string) *http.Response {
	t.Helper()
	if p == nil {
		p = newProxy(f.upstreams())
	}
	req := httptest.NewRequest(http.MethodGet, path, nil)
	req.Header.Set("X-Forwarded-For", "203.0.113.7")
	req.Header.Set("X-Real-Ip", "203.0.113.7")
	req.Header.Set("User-Agent", "temps-de-jeu")
	for i := 0; i+1 < len(headers); i += 2 {
		req.Header.Set(headers[i], headers[i+1])
	}
	rec := httptest.NewRecorder()
	p.routes().ServeHTTP(rec, req)
	return rec.Result()
}

func body(t *testing.T, resp *http.Response) string {
	t.Helper()
	b, err := io.ReadAll(resp.Body)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func steamHades(f *fakeUpstream) {
	f.on("/steam/items", func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, `{"response":{"store_items":[{"success":1,"name":"Hades",
			"assets":{"asset_url_format":"steam/apps/1145360/${FILENAME}?t=1758127023",
			"library_capsule":"library_600x900.jpg","library_capsule_2x":"library_600x900_2x.jpg"}}]}}`)
	})
	f.on("/steam/assets/steam/apps/1145360/library_600x900.jpg", func(w http.ResponseWriter, r *http.Request) {
		w.Write(jpeg)
	})
}

func TestSteamGameBringsNameAndCover(t *testing.T) {
	f := newFake(t)
	steamHades(f)
	p := newProxy(f.upstreams())

	resp := get(t, f, p, "/v1/steam/1145360")
	if resp.StatusCode != http.StatusOK {
		t.Fatalf("statut %d", resp.StatusCode)
	}
	if got := body(t, resp); got != `{"known":true,"name":"Hades","cover":true}` {
		t.Fatalf("fiche : %s", got)
	}
	if got := resp.Header.Get("Cache-Control"); got != cacheGame {
		t.Fatalf("cache de la fiche : %q", got)
	}

	resp = get(t, f, p, "/v1/steam/1145360/cover")
	if resp.StatusCode != http.StatusOK || resp.Header.Get("Content-Type") != "image/jpeg" {
		t.Fatalf("jaquette : %d %q", resp.StatusCode, resp.Header.Get("Content-Type"))
	}
	if got := body(t, resp); got != string(jpeg) {
		t.Fatalf("octets de la jaquette : %q", got)
	}
	if got := resp.Header.Get("Cache-Control"); got != cacheGame {
		t.Fatalf("cache de la jaquette : %q", got)
	}

	// La demande à Steam ne porte que l'appid et le pays fixe ; la fiche,
	// gardée par l'instance, n'est pas redemandée pour la jaquette.
	seen := f.seen()
	if len(seen) != 2 {
		t.Fatalf("%d requêtes vers l'amont", len(seen))
	}
	want := `{"ids":[{"appid":1145360}],"context":{"country_code":"US"},"data_request":{"include_assets":true}}`
	if got := seen[0].URL.Query(); len(got) != 1 || got.Get("input_json") != want {
		t.Fatalf("demande à Steam : %v", got)
	}
	if got := seen[1].URL.RawQuery; got != "t=1758127023" {
		t.Fatalf("adresse de l'image : %q", got)
	}
}

// Rien de l'app ne passe à l'amont : ni son adresse, ni ses en-têtes.
func TestNothingFromTheAppReachesTheShop(t *testing.T) {
	f := newFake(t)
	steamHades(f)
	get(t, f, nil, "/v1/steam/1145360/cover", "Cookie", "session=1", "Accept-Language", "fr-FR")
	for _, r := range f.seen() {
		for name, values := range r.Header {
			switch name {
			case "User-Agent":
				if values[0] != userAgent {
					t.Errorf("User-Agent : %q", values[0])
				}
			case "Accept", "Accept-Encoding":
			default:
				t.Errorf("en-tête transmis à %s : %s: %v", r.URL.Path, name, values)
			}
		}
	}
}

func TestSteamUnknownGame(t *testing.T) {
	f := newFake(t)
	f.on("/steam/items", func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, `{"response":{"store_items":[{"success":2}]}}`)
	})
	resp := get(t, f, nil, "/v1/steam/7")
	if got := body(t, resp); resp.StatusCode != http.StatusOK || got != `{"known":false}` {
		t.Fatalf("%d %s", resp.StatusCode, got)
	}
	if got := resp.Header.Get("Cache-Control"); got != cacheUnknown {
		t.Fatalf("cache : %q", got)
	}
}

// Une liste vide, une réponse illisible ou un refus ne disent pas que le jeu
// est inconnu : 502, que le CDN ne garde pas.
func TestSteamFailuresAreNotCached(t *testing.T) {
	for name, h := range map[string]http.HandlerFunc{
		"liste vide": func(w http.ResponseWriter, r *http.Request) {
			io.WriteString(w, `{"response":{}}`)
		},
		"illisible": func(w http.ResponseWriter, r *http.Request) {
			io.WriteString(w, `<html>`)
		},
		"refus": func(w http.ResponseWriter, r *http.Request) {
			w.WriteHeader(http.StatusTooManyRequests)
		},
		"api déplacée": http.NotFound,
	} {
		t.Run(name, func(t *testing.T) {
			f := newFake(t)
			f.on("/steam/items", h)
			resp := get(t, f, nil, "/v1/steam/7")
			if resp.StatusCode != http.StatusBadGateway {
				t.Fatalf("statut %d", resp.StatusCode)
			}
			if got := resp.Header.Get("Cache-Control"); got != noStore {
				t.Fatalf("cache : %q", got)
			}
		})
	}
}

func TestSteamGameWithoutCapsule(t *testing.T) {
	f := newFake(t)
	f.on("/steam/items", func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, `{"response":{"store_items":[{"success":1,"name":"Brume","assets":{"asset_url_format":"steam/apps/9/${FILENAME}"}}]}}`)
	})
	p := newProxy(f.upstreams())
	if got := body(t, get(t, f, p, "/v1/steam/9")); got != `{"known":true,"name":"Brume","cover":false}` {
		t.Fatalf("fiche : %s", got)
	}
	resp := get(t, f, p, "/v1/steam/9/cover")
	if resp.StatusCode != http.StatusNotFound || resp.Header.Get("Cache-Control") != cacheUnknown {
		t.Fatalf("jaquette : %d %q", resp.StatusCode, resp.Header.Get("Cache-Control"))
	}
}

func TestCoverThatIsNotAnImage(t *testing.T) {
	f := newFake(t)
	steamHades(f)
	f.on("/steam/assets/steam/apps/1145360/library_600x900.jpg", func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, "<html>pas une image</html>")
	})
	if resp := get(t, f, nil, "/v1/steam/1145360/cover"); resp.StatusCode != http.StatusNotFound {
		t.Fatalf("statut %d", resp.StatusCode)
	}
}

func TestGogGame(t *testing.T) {
	f := newFake(t)
	f.on("/gog/games/1207658924", func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, `{"_links":{"self":{"href":"x"},"boxArtImage":{"href":"`+f.server.URL+`/images/box.jpg"}},
			"_embedded":{"product":{"title":"The Witcher: Enhanced Edition"}}}`)
	})
	f.on("/images/box.jpg", func(w http.ResponseWriter, r *http.Request) { w.Write(jpeg) })
	p := newProxy(f.upstreams())
	if got := body(t, get(t, f, p, "/v1/gog/1207658924")); got != `{"known":true,"name":"The Witcher: Enhanced Edition","cover":true}` {
		t.Fatalf("fiche : %s", got)
	}
	if got := body(t, get(t, f, p, "/v1/gog/1207658924/cover")); got != string(jpeg) {
		t.Fatalf("jaquette : %q", got)
	}
}

func TestGogUnknownGame(t *testing.T) {
	f := newFake(t)
	if got := body(t, get(t, f, nil, "/v1/gog/42")); got != `{"known":false}` {
		t.Fatalf("fiche : %s", got)
	}
}

// L'adresse de la jaquette vient de la réponse de GOG : hors des hôtes
// permis, le relais ne la suit pas.
func TestGogCoverOutsideAllowedHosts(t *testing.T) {
	f := newFake(t)
	f.on("/gog/games/5", func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, `{"_links":{"boxArtImage":{"href":"http://169.254.169.254/latest/meta-data"}},"_embedded":{"product":{"title":"Piège"}}}`)
	})
	p := newProxy(f.upstreams())
	if got := body(t, get(t, f, p, "/v1/gog/5")); got != `{"known":true,"name":"Piège","cover":false}` {
		t.Fatalf("fiche : %s", got)
	}
	get(t, f, p, "/v1/gog/5/cover")
	if n := len(f.seen()); n != 1 {
		t.Fatalf("%d requêtes vers l'amont", n)
	}
}

func TestAllowedImageHosts(t *testing.T) {
	p := newProxy(publicUpstreams())
	for raw, ok := range map[string]bool{
		"https://shared.steamstatic.com/store_item_assets/steam/apps/1/a.jpg": true,
		"https://images.gog-statics.com/abc.jpg":                              true,
		"http://images.gog-statics.com/abc.jpg":                               false,
		"https://images.gog-statics.com:8443/abc.jpg":                         false,
		"https://user@images.gog-statics.com/abc.jpg":                         false,
		"https://gog-statics.com.example.org/abc.jpg":                         false,
		"https://evilgog-statics.com/abc.jpg":                                 false,
		"https://example.org/abc.jpg":                                         false,
	} {
		if got := p.allowedImage(raw) != ""; got != ok {
			t.Errorf("%s : %v", raw, got)
		}
	}
}

// Seules les adresses du contrat répondent, et un jeu n'a qu'une adresse.
func TestOnlyContractAddressesAnswer(t *testing.T) {
	f := newFake(t)
	steamHades(f)
	for path, status := range map[string]int{
		"/v1/steam/01145360":         http.StatusNotFound,
		"/v1/steam/0":                http.StatusNotFound,
		"/v1/steam/abc":              http.StatusNotFound,
		"/v1/steam/-1":               http.StatusNotFound,
		"/v1/steam/99999999999999":   http.StatusNotFound,
		"/v1/epic/1":                 http.StatusNotFound,
		"/v1/steam/1145360/":         http.StatusNotFound,
		"/v1/steam/1145360?x=1":      http.StatusBadRequest,
		"/v1/steam/1145360?":         http.StatusBadRequest,
		"/https://example.org/":      http.StatusTemporaryRedirect,
		"/v1/steam/1145360/../../..": http.StatusTemporaryRedirect,
	} {
		if resp := get(t, f, nil, path); resp.StatusCode != status {
			t.Errorf("%s : %d au lieu de %d", path, resp.StatusCode, status)
		}
	}
	if n := len(f.seen()); n != 0 {
		t.Fatalf("%d requêtes vers l'amont", n)
	}
	req := httptest.NewRequest(http.MethodPost, "/v1/steam/1145360", strings.NewReader("{}"))
	rec := httptest.NewRecorder()
	newProxy(f.upstreams()).routes().ServeHTTP(rec, req)
	if rec.Code != http.StatusMethodNotAllowed {
		t.Fatalf("POST : %d", rec.Code)
	}
}

func TestLatestRelease(t *testing.T) {
	f := newFake(t)
	f.on("/github/latest", func(w http.ResponseWriter, r *http.Request) {
		http.Redirect(w, r, "https://github.com/Thanaen/temps-de-jeu/releases/tag/v1.2.0", http.StatusFound)
	})
	p := newProxy(f.upstreams())
	resp := get(t, f, p, "/v1/release/latest")
	if got := body(t, resp); resp.StatusCode != http.StatusOK || got != `{"tag":"v1.2.0"}` {
		t.Fatalf("%d %s", resp.StatusCode, got)
	}
	etag := resp.Header.Get("ETag")
	if etag == "" || resp.Header.Get("Cache-Control") != cacheRelease {
		t.Fatalf("en-têtes : %v", resp.Header)
	}
	resp = get(t, f, p, "/v1/release/latest", "If-None-Match", etag)
	if resp.StatusCode != http.StatusNotModified {
		t.Fatalf("avec If-None-Match : %d", resp.StatusCode)
	}
	if got := f.seen()[0].Header.Get("If-None-Match"); got != "" {
		t.Fatalf("If-None-Match transmis : %q", got)
	}
}

func TestNoReleaseYet(t *testing.T) {
	f := newFake(t)
	f.on("/github/latest", func(w http.ResponseWriter, r *http.Request) {
		http.Redirect(w, r, "https://github.com/Thanaen/temps-de-jeu/releases", http.StatusFound)
	})
	if got := body(t, get(t, f, nil, "/v1/release/latest")); got != `{"tag":null}` {
		t.Fatalf("%s", got)
	}
}

func TestReleaseFailures(t *testing.T) {
	for name, h := range map[string]http.HandlerFunc{
		"page servie": func(w http.ResponseWriter, r *http.Request) { io.WriteString(w, "<html>") },
		"autre adresse": func(w http.ResponseWriter, r *http.Request) {
			http.Redirect(w, r, "https://github.com/login", http.StatusFound)
		},
		"étiquette vide": func(w http.ResponseWriter, r *http.Request) {
			http.Redirect(w, r, "/x/releases/tag/", http.StatusFound)
		},
		"dépôt introuvable": http.NotFound,
	} {
		t.Run(name, func(t *testing.T) {
			f := newFake(t)
			f.on("/github/latest", h)
			resp := get(t, f, nil, "/v1/release/latest")
			if resp.StatusCode != http.StatusBadGateway || resp.Header.Get("Cache-Control") != noStore {
				t.Fatalf("%d %q", resp.StatusCode, resp.Header.Get("Cache-Control"))
			}
		})
	}
}

// Plein, le relais répond 503 plutôt que d'empiler les requêtes vers
// l'amont.
func TestBusyProxyAnswers503(t *testing.T) {
	f := newFake(t)
	release := make(chan struct{})
	f.on("/gog/games/1", func(w http.ResponseWriter, r *http.Request) { <-release })
	p := newProxy(f.upstreams())
	p.wait = 50 * time.Millisecond
	var wg sync.WaitGroup
	for range slots {
		wg.Add(1)
		go func() { defer wg.Done(); get(t, f, p, "/v1/gog/1") }()
	}
	deadline := time.Now().Add(5 * time.Second)
	for len(f.seen()) < slots && time.Now().Before(deadline) {
		time.Sleep(5 * time.Millisecond)
	}
	resp := get(t, f, p, "/v1/gog/2")
	close(release)
	wg.Wait()
	if resp.StatusCode != http.StatusServiceUnavailable || resp.Header.Get("Retry-After") == "" {
		t.Fatalf("%d", resp.StatusCode)
	}
	// Les places sont rendues : le relais répond de nouveau.
	f.on("/gog/games/3", http.NotFound)
	if resp := get(t, f, p, "/v1/gog/3"); resp.StatusCode != http.StatusOK {
		t.Fatalf("après : %d", resp.StatusCode)
	}
}

func TestHome(t *testing.T) {
	f := newFake(t)
	resp := get(t, f, nil, "/")
	if resp.StatusCode != http.StatusOK || !strings.Contains(body(t, resp), "sans journal") {
		t.Fatalf("%d", resp.StatusCode)
	}
}
