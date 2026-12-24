package main

import (
	"context"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"
)

var jpeg = []byte("\xFF\xD8\xFF\xE0 une jaquette")

const (
	steamItemsPath = "api.steampowered.com/IStoreBrowseService/GetItems/v1/"
	hadesCapsule   = "shared.steamstatic.com/store_item_assets/steam/apps/1145360/library_600x900.jpg"
	latestPath     = "github.com/Thanaen/temps-de-jeu/releases/latest"
)

// Un faux Internet : un serveur TLS qui reçoit toutes les connexions du
// relais, quel que soit l'hôte demandé, et répond selon l'hôte et le chemin
// (`api.gog.com/v2/games/1`). Le relais y parle donc aux vraies adresses de
// production. Chaque requête reçue est notée.
type fakeInternet struct {
	server   *httptest.Server
	mu       sync.Mutex
	requests []*http.Request
	handlers map[string]http.HandlerFunc
}

func newInternet(t *testing.T) *fakeInternet {
	f := &fakeInternet{handlers: map[string]http.HandlerFunc{}}
	f.server = httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		f.mu.Lock()
		f.requests = append(f.requests, r.Clone(context.Background()))
		h, ok := f.handlers[r.Host+r.URL.Path]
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

func (f *fakeInternet) on(hostPath string, h http.HandlerFunc) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.handlers[hostPath] = h
}

func (f *fakeInternet) seen() []*http.Request {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]*http.Request(nil), f.requests...)
}

// Le relais branché sur ce faux Internet. Le certificat de test vaut pour
// `example.com`, que le client vérifie à la place de l'hôte demandé.
func (f *fakeInternet) proxy() *proxy {
	transport := f.server.Client().Transport.(*http.Transport).Clone()
	transport.TLSClientConfig.ServerName = "example.com"
	transport.DialContext = func(ctx context.Context, network, _ string) (net.Conn, error) {
		return (&net.Dialer{}).DialContext(ctx, network, f.server.Listener.Addr().String())
	}
	return newProxy(transport, time.Millisecond)
}

// Ce que le relais répond à `method path`, demandé comme l'app derrière un
// CDN qui ajoute l'adresse du client.
func call(h http.Handler, method, path string, headers http.Header) *http.Response {
	req := httptest.NewRequest(method, path, nil)
	req.Header.Set("X-Forwarded-For", "203.0.113.7")
	req.Header.Set("X-Real-Ip", "203.0.113.7")
	req.Header.Set("User-Agent", "temps-de-jeu")
	for name, values := range headers {
		req.Header[name] = values
	}
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, req)
	return rec.Result()
}

func get(h http.Handler, path string) *http.Response {
	return call(h, http.MethodGet, path, nil)
}

func body(t *testing.T, resp *http.Response) string {
	t.Helper()
	b, err := io.ReadAll(resp.Body)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

// Le statut, et la durée de cache que le contrat promet.
func expect(t *testing.T, resp *http.Response, status int, cache string) {
	t.Helper()
	if resp.StatusCode != status {
		t.Fatalf("statut %d au lieu de %d", resp.StatusCode, status)
	}
	if got := resp.Header.Get("Cache-Control"); !strings.Contains(got, cache) {
		t.Fatalf("Cache-Control %q, %q attendu", got, cache)
	}
}

func steamHades(f *fakeInternet) {
	f.on(steamItemsPath, func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, `{"response":{"store_items":[{"success":1,"name":"Hades",
			"assets":{"asset_url_format":"steam/apps/1145360/${FILENAME}?t=1758127023",
			"library_capsule":"library_600x900.jpg","library_capsule_2x":"library_600x900_2x.jpg"}}]}}`)
	})
	f.on(hadesCapsule, func(w http.ResponseWriter, r *http.Request) { w.Write(jpeg) })
}

func TestSteamGameBringsNameAndCover(t *testing.T) {
	f := newInternet(t)
	steamHades(f)
	h := f.proxy().routes()

	resp := get(h, "/v1/steam/1145360")
	expect(t, resp, http.StatusOK, "s-maxage=604800")
	if got := body(t, resp); got != `{"known":true,"name":"Hades","cover":true}` {
		t.Fatalf("fiche : %s", got)
	}

	resp = get(h, "/v1/steam/1145360/cover")
	expect(t, resp, http.StatusOK, "s-maxage=604800")
	if got := resp.Header.Get("Content-Type"); got != "image/jpeg" {
		t.Fatalf("type : %q", got)
	}
	if got := body(t, resp); got != string(jpeg) {
		t.Fatalf("octets de la jaquette : %q", got)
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

// HEAD répond comme GET, sans corps.
func TestHead(t *testing.T) {
	f := newInternet(t)
	steamHades(f)
	relay := httptest.NewServer(f.proxy().routes())
	defer relay.Close()
	resp, err := relay.Client().Head(relay.URL + "/v1/steam/1145360/cover")
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	expect(t, resp, http.StatusOK, "s-maxage=604800")
	if got := resp.Header.Get("Content-Type"); got != "image/jpeg" {
		t.Fatalf("type : %q", got)
	}
	if got := body(t, resp); got != "" {
		t.Fatalf("corps : %q", got)
	}
}

// Rien de l'app ne passe à l'amont : ni son adresse, ni ses en-têtes.
func TestNothingFromTheAppReachesTheShop(t *testing.T) {
	f := newInternet(t)
	steamHades(f)
	call(f.proxy().routes(), http.MethodGet, "/v1/steam/1145360/cover", http.Header{
		"Cookie":          {"session=1"},
		"Accept-Language": {"fr-FR"},
	})
	seen := f.seen()
	if len(seen) != 2 {
		t.Fatalf("%d requêtes vers l'amont", len(seen))
	}
	for _, r := range seen {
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
	f := newInternet(t)
	f.on(steamItemsPath, func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, `{"response":{"store_items":[{"success":2}]}}`)
	})
	resp := get(f.proxy().routes(), "/v1/steam/7")
	expect(t, resp, http.StatusOK, "s-maxage=86400")
	if got := body(t, resp); got != `{"known":false}` {
		t.Fatalf("fiche : %s", got)
	}
}

// Une liste vide, une réponse illisible, un refus ou une redirection ne
// disent pas que le jeu est inconnu : 502, que le CDN ne garde pas.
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
		"redirection": func(w http.ResponseWriter, r *http.Request) {
			http.Redirect(w, r, "https://store.steampowered.com/login", http.StatusFound)
		},
		"api déplacée": http.NotFound,
	} {
		t.Run(name, func(t *testing.T) {
			f := newInternet(t)
			f.on(steamItemsPath, h)
			expect(t, get(f.proxy().routes(), "/v1/steam/7"), http.StatusBadGateway, "no-store")
			if n := len(f.seen()); n != 1 {
				t.Fatalf("%d requêtes vers l'amont", n)
			}
		})
	}
}

func TestUpstreamTimeoutAnswers504(t *testing.T) {
	f := newInternet(t)
	f.on(steamItemsPath, func(w http.ResponseWriter, r *http.Request) { <-r.Context().Done() })
	p := f.proxy()
	p.client.Timeout = 50 * time.Millisecond
	expect(t, get(p.routes(), "/v1/steam/7"), http.StatusGatewayTimeout, "no-store")
}

func TestSteamGameWithoutCapsule(t *testing.T) {
	for name, assets := range map[string]string{
		"sans capsule":        `{"asset_url_format":"steam/apps/9/${FILENAME}"}`,
		"format sans gabarit": `{"asset_url_format":"steam/apps/9/x.jpg","library_capsule":"a.jpg"}`,
	} {
		t.Run(name, func(t *testing.T) {
			f := newInternet(t)
			f.on(steamItemsPath, func(w http.ResponseWriter, r *http.Request) {
				io.WriteString(w, `{"response":{"store_items":[{"success":1,"name":"Brume","assets":`+assets+`}]}}`)
			})
			h := f.proxy().routes()
			if got := body(t, get(h, "/v1/steam/9")); got != `{"known":true,"name":"Brume","cover":false}` {
				t.Fatalf("fiche : %s", got)
			}
			expect(t, get(h, "/v1/steam/9/cover"), http.StatusNotFound, "s-maxage=86400")
			if n := len(f.seen()); n != 1 {
				t.Fatalf("%d requêtes vers l'amont", n)
			}
		})
	}
}

// Une image absente, qui n'en est pas une, trop lourde ou redirigée hors
// des hôtes permis : pas de jaquette, gardé un jour.
func TestCoverThatCannotBeServed(t *testing.T) {
	for name, h := range map[string]http.HandlerFunc{
		"absente":       http.NotFound,
		"pas une image": func(w http.ResponseWriter, r *http.Request) { io.WriteString(w, "<html>") },
		"trop lourde": func(w http.ResponseWriter, r *http.Request) {
			w.Write(jpeg)
			w.Write(make([]byte, imageLimit))
		},
		"redirigée ailleurs": func(w http.ResponseWriter, r *http.Request) {
			http.Redirect(w, r, "https://example.org/x.jpg", http.StatusFound)
		},
	} {
		t.Run(name, func(t *testing.T) {
			f := newInternet(t)
			steamHades(f)
			f.on(hadesCapsule, h)
			expect(t, get(f.proxy().routes(), "/v1/steam/1145360/cover"), http.StatusNotFound, "s-maxage=86400")
			for _, r := range f.seen() {
				if r.Host == "example.org" {
					t.Fatal("redirection suivie hors des hôtes permis")
				}
			}
		})
	}
}

// Une image redirigée vers un hôte permis est suivie.
func TestCoverRedirectedWithinAllowedHosts(t *testing.T) {
	f := newInternet(t)
	steamHades(f)
	f.on(hadesCapsule, func(w http.ResponseWriter, r *http.Request) {
		http.Redirect(w, r, "https://images.gog-statics.com/moved.jpg", http.StatusMovedPermanently)
	})
	f.on("images.gog-statics.com/moved.jpg", func(w http.ResponseWriter, r *http.Request) { w.Write(jpeg) })
	resp := get(f.proxy().routes(), "/v1/steam/1145360/cover")
	expect(t, resp, http.StatusOK, "s-maxage=604800")
	if got := body(t, resp); got != string(jpeg) {
		t.Fatalf("octets : %q", got)
	}
}

func TestGogGame(t *testing.T) {
	f := newInternet(t)
	f.on("api.gog.com/v2/games/1207658924", func(w http.ResponseWriter, r *http.Request) {
		io.WriteString(w, `{"_links":{"self":{"href":"x"},"boxArtImage":{"href":"https://images.gog-statics.com/box.jpg"}},
			"_embedded":{"product":{"title":"The Witcher: Enhanced Edition"}}}`)
	})
	f.on("images.gog-statics.com/box.jpg", func(w http.ResponseWriter, r *http.Request) { w.Write(jpeg) })
	h := f.proxy().routes()
	if got := body(t, get(h, "/v1/gog/1207658924")); got != `{"known":true,"name":"The Witcher: Enhanced Edition","cover":true}` {
		t.Fatalf("fiche : %s", got)
	}
	if got := body(t, get(h, "/v1/gog/1207658924/cover")); got != string(jpeg) {
		t.Fatalf("jaquette : %q", got)
	}
}

func TestGogUnknownGame(t *testing.T) {
	f := newInternet(t)
	resp := get(f.proxy().routes(), "/v1/gog/42")
	expect(t, resp, http.StatusOK, "s-maxage=86400")
	if got := body(t, resp); got != `{"known":false}` {
		t.Fatalf("fiche : %s", got)
	}
}

// L'adresse de la jaquette vient de la réponse de GOG : hors des hôtes
// permis, en HTTP, avec un port ou des identifiants, le relais ne la suit
// pas.
func TestGogCoverOutsideAllowedHosts(t *testing.T) {
	for _, href := range []string{
		"https://169.254.169.254/latest/meta-data",
		"http://images.gog-statics.com/box.jpg",
		"https://images.gog-statics.com:8443/box.jpg",
		"https://user@images.gog-statics.com/box.jpg",
		"https://gog-statics.com.example.org/box.jpg",
		"https://evilgog-statics.com/box.jpg",
		"//images.gog-statics.com/box.jpg",
	} {
		t.Run(href, func(t *testing.T) {
			f := newInternet(t)
			f.on("api.gog.com/v2/games/5", func(w http.ResponseWriter, r *http.Request) {
				io.WriteString(w, `{"_links":{"boxArtImage":{"href":"`+href+`"}},"_embedded":{"product":{"title":"Piège"}}}`)
			})
			h := f.proxy().routes()
			if got := body(t, get(h, "/v1/gog/5")); got != `{"known":true,"name":"Piège","cover":false}` {
				t.Fatalf("fiche : %s", got)
			}
			expect(t, get(h, "/v1/gog/5/cover"), http.StatusNotFound, "s-maxage=86400")
			if n := len(f.seen()); n != 1 {
				t.Fatalf("%d requêtes vers l'amont", n)
			}
		})
	}
}

// Seules les adresses du contrat répondent, et un jeu n'a qu'une écriture :
// rien d'autre n'atteint l'amont ni n'est gardé en cache.
func TestOnlyContractAddressesAnswer(t *testing.T) {
	f := newInternet(t)
	steamHades(f)
	h := f.proxy().routes()
	for _, path := range []string{
		"/v1/steam/01145360",
		"/v1/steam/0",
		"/v1/steam/abc",
		"/v1/steam/-1",
		"/v1/steam/99999999999999",
		"/v1/epic/1",
		"/v1/steam/1145360/",
		"/v1/steam/1145360?x=1",
		"/v1/steam/1145360?",
		"/v1/st%65am/1145360",
		"/v1/steam/%31145360",
		"/v1/steam/1145360/c%6Fver",
		"/https://example.org/",
		"/v1/steam/1145360/../../..",
	} {
		resp := get(h, path)
		if resp.StatusCode == http.StatusOK || resp.Header.Get("Cache-Control") != "no-store" {
			t.Errorf("%s : %d, %q", path, resp.StatusCode, resp.Header.Get("Cache-Control"))
		}
	}
	if resp := call(h, http.MethodPost, "/v1/steam/1145360", nil); resp.StatusCode != http.StatusMethodNotAllowed {
		t.Errorf("POST : %d", resp.StatusCode)
	}
	if n := len(f.seen()); n != 0 {
		t.Fatalf("%d requêtes vers l'amont", n)
	}
}

func latestRedirectsTo(f *fakeInternet, location string) {
	f.on(latestPath, func(w http.ResponseWriter, r *http.Request) {
		http.Redirect(w, r, location, http.StatusFound)
	})
}

func TestLatestRelease(t *testing.T) {
	f := newInternet(t)
	latestRedirectsTo(f, "https://github.com/Thanaen/temps-de-jeu/releases/tag/v1.2.0")
	h := f.proxy().routes()
	resp := get(h, "/v1/release/latest")
	expect(t, resp, http.StatusOK, "s-maxage=900")
	if got := body(t, resp); got != `{"tag":"v1.2.0"}` {
		t.Fatalf("%s", got)
	}
	etag := resp.Header.Get("ETag")
	if etag == "" {
		t.Fatal("pas d'ETag")
	}
	resp = call(h, http.MethodGet, "/v1/release/latest", http.Header{"If-None-Match": {etag}})
	if resp.StatusCode != http.StatusNotModified {
		t.Fatalf("avec If-None-Match : %d", resp.StatusCode)
	}
	for _, r := range f.seen() {
		if got := r.Header.Get("If-None-Match"); got != "" {
			t.Fatalf("If-None-Match transmis : %q", got)
		}
	}
}

func TestNoReleaseYet(t *testing.T) {
	f := newInternet(t)
	latestRedirectsTo(f, "/Thanaen/temps-de-jeu/releases")
	if got := body(t, get(f.proxy().routes(), "/v1/release/latest")); got != `{"tag":null}` {
		t.Fatalf("%s", got)
	}
}

func TestReleaseFailures(t *testing.T) {
	for name, h := range map[string]http.HandlerFunc{
		"autre adresse": func(w http.ResponseWriter, r *http.Request) {
			http.Redirect(w, r, "https://github.com/login", http.StatusFound)
		},
		"autre dépôt": func(w http.ResponseWriter, r *http.Request) {
			http.Redirect(w, r, "https://github.com/someone/else/releases/tag/v9", http.StatusFound)
		},
		"étiquette vide": func(w http.ResponseWriter, r *http.Request) {
			http.Redirect(w, r, "/Thanaen/temps-de-jeu/releases/tag/", http.StatusFound)
		},
		"page servie": func(w http.ResponseWriter, r *http.Request) { io.WriteString(w, "<html>") },
		"introuvable": http.NotFound,
	} {
		t.Run(name, func(t *testing.T) {
			f := newInternet(t)
			f.on(latestPath, h)
			expect(t, get(f.proxy().routes(), "/v1/release/latest"), http.StatusBadGateway, "no-store")
		})
	}
}

// Plein, le relais répond 503 plutôt que d'empiler les requêtes vers
// l'amont, puis répond de nouveau une fois les places rendues.
func TestBusyProxyAnswers503(t *testing.T) {
	f := newInternet(t)
	arrived, release := make(chan struct{}), make(chan struct{})
	var once sync.Once
	unblock := func() { once.Do(func() { close(release) }) }
	t.Cleanup(unblock)
	f.on("api.gog.com/v2/games/1", func(w http.ResponseWriter, r *http.Request) {
		arrived <- struct{}{}
		<-release
	})
	h := f.proxy().routes()
	var wg sync.WaitGroup
	for range upstreamSlots {
		wg.Add(1)
		go func() { defer wg.Done(); get(h, "/v1/gog/1") }()
	}
	for range upstreamSlots {
		<-arrived
	}
	resp := get(h, "/v1/gog/2")
	unblock()
	wg.Wait()
	if resp.StatusCode != http.StatusServiceUnavailable || resp.Header.Get("Retry-After") == "" {
		t.Fatalf("plein : %d, Retry-After %q", resp.StatusCode, resp.Header.Get("Retry-After"))
	}
	if resp := get(h, "/v1/gog/3"); resp.StatusCode != http.StatusOK {
		t.Fatalf("après : %d", resp.StatusCode)
	}
}

func TestUpdateFilesRedirectToTheirRelease(t *testing.T) {
	f := newInternet(t)
	routes := f.proxy().routes()
	const releases = "https://github.com/Thanaen/temps-de-jeu/releases/"
	for file, target := range map[string]string{
		"releases.win.json":                               "latest/download/releases.win.json",
		"releases.linux-arm64.json":                       "latest/download/releases.linux-arm64.json",
		"Thanaen.TempsDeJeu-0.1.184-full.nupkg":           "download/v0.1.184/Thanaen.TempsDeJeu-0.1.184-full.nupkg",
		"Thanaen.TempsDeJeu-0.1.184-linux-delta.nupkg":    "download/v0.1.184/Thanaen.TempsDeJeu-0.1.184-linux-delta.nupkg",
		"Thanaen.TempsDeJeu-0.1.9-linux-arm64-full.nupkg": "download/v0.1.9/Thanaen.TempsDeJeu-0.1.9-linux-arm64-full.nupkg",
	} {
		resp := get(routes, "/updates/"+file)
		expect(t, resp, http.StatusFound, "no-store")
		if got := resp.Header.Get("Location"); got != releases+target {
			t.Errorf("%s : renvoyé vers %s", file, got)
		}
	}
	for _, file := range []string{
		"", "releases.osx.json", "assets.win.json", "Thanaen.TempsDeJeu-0.1-full.nupkg",
		"Autre-0.1.184-full.nupkg", "Thanaen.TempsDeJeu-0.1.184-full.nupkg.exe",
	} {
		expect(t, get(routes, "/updates/"+file), http.StatusNotFound, "no-store")
	}
	if n := len(f.seen()); n != 0 {
		t.Errorf("%d requêtes vers l'amont, aucune attendue", n)
	}
}

func TestHome(t *testing.T) {
	f := newInternet(t)
	resp := get(f.proxy().routes(), "/")
	if resp.StatusCode != http.StatusOK || !strings.Contains(body(t, resp), "sans journal") {
		t.Fatalf("%d", resp.StatusCode)
	}
}
