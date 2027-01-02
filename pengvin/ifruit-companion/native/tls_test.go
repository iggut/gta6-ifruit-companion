// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"crypto/tls"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

func TestVirtualInterfaceFilter(t *testing.T) {
	for _, name := range []string{
		"docker0", "veth1234", "br-abc", "virbr0", "vboxnet0",
		"VMware Network Adapter VMnet1", "vEthernet (WSL)", "Hyper-V Virtual Ethernet",
		"wsl0", "podman0", "npcap", "wg0", "utun3", "zerotier0", "hamachi0",
	} {
		if !isVirtualInterface(name) {
			t.Errorf("expected virtual interface %q to be filtered", name)
		}
	}
	for _, name := range []string{"eth0", "enp3s0", "wlan0", "tailscale0", "Tailscale", "ts0"} {
		if isVirtualInterface(name) {
			t.Errorf("expected physical or tailscale interface %q to be kept", name)
		}
	}
}

func TestTailscaleStatusDomain(t *testing.T) {
	cases := []struct {
		name string
		json string
		want string
		ok   bool
	}{
		{"cert_domain", `{"CertDomains":["box.tail123.ts.net"],"Self":{"DNSName":"other.tail123.ts.net."}}`, "box.tail123.ts.net", true},
		{"self_dns", `{"CertDomains":[],"Self":{"DNSName":"Gaming-PC.tail123.ts.net."}}`, "gaming-pc.tail123.ts.net", true},
		{"reject_non_ts", `{"CertDomains":["evil.example.com"],"Self":{"DNSName":"bad.local."}}`, "", false},
		{"reject_invalid_chars", `{"CertDomains":["bad host.ts.net"],"Self":{"DNSName":""}}`, "", false},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			got, err := tailscaleStatusDomain([]byte(tc.json))
			if (err == nil) != tc.ok || got != tc.want {
				t.Fatalf("got (%q, %v), want (%q, ok=%v)", got, err, tc.want, tc.ok)
			}
		})
	}
}

func TestSelfSignedTLSAndWSS(t *testing.T) {
	dir := t.TempDir()
	cfg, err := ensureSelfSignedTLS(dir, []string{"192.168.1.42"})
	if err != nil {
		t.Fatal(err)
	}
	info, err := os.Stat(filepath.Join(dir, "ifruit_key.pem"))
	if err != nil || info.Mode().Perm() != 0600 {
		t.Fatalf("key permissions: %v, err=%v", info.Mode().Perm(), err)
	}
	cert, err := parseLeafCert(filepath.Join(dir, "ifruit_cert.pem"))
	if err != nil {
		t.Fatal(err)
	}
	if !certHasIPsAndValidity(cert, []netip.Addr{netip.MustParseAddr("127.0.0.1"), netip.MustParseAddr("192.168.1.42")}, 30*24*time.Hour) {
		t.Fatal("generated cert missing SANs or validity")
	}

	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/api/status":
			io.WriteString(w, "ok")
		case "/api/ws":
			c, rw, err := w.(http.Hijacker).Hijack()
			if err != nil {
				return
			}
			defer c.Close()
			rw.WriteString("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\nwss-ok")
			rw.Flush()
		}
	}))
	defer game.Close()

	l, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer l.Close()
	s := &relay{public: l.Addr().String(), scheme: "https"}
	s.connect("tcp4", game.Listener.Addr().String())
	go serveWithTLS(l, cfg, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		socket, _ := r.Context().Value(clientKey{}).(*client)
		if socket == nil || !socket.secure {
			t.Error("HTTPS stream cannot reach limited listener socket")
		} else if _, ok := socket.Conn.(*net.TCPConn); !ok {
			t.Error("HTTPS stream cannot set TCP send buffer")
		}
		s.ServeHTTP(w, r)
	}))

	tr := &http.Transport{TLSClientConfig: &tls.Config{InsecureSkipVerify: true}}
	client := &http.Client{Timeout: 2 * time.Second, Transport: tr}
	resp, err := client.Get("https://" + s.public + "/api/status")
	if err != nil {
		t.Fatal(err)
	}
	body, _ := io.ReadAll(resp.Body)
	resp.Body.Close()
	if resp.StatusCode != 200 || string(body) != "ok" {
		t.Fatalf("https status: %d %q", resp.StatusCode, body)
	}

	req, _ := http.NewRequest("GET", "https://"+s.public+"/api/ws", nil)
	req.Header.Set("Connection", "Upgrade")
	req.Header.Set("Upgrade", "websocket")
	req.Header.Set("Origin", "https://"+s.public)
	wresp, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	wbody, _ := io.ReadAll(io.LimitReader(wresp.Body, 16))
	wresp.Body.Close()
	if wresp.StatusCode != 101 || string(wbody) != "wss-ok" {
		t.Fatalf("wss upgrade: %d %q", wresp.StatusCode, wbody)
	}
}

func TestPWARoutesGalleryAndUnpair(t *testing.T) {
	var unpaired atomic.Int32
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/api/handset":
			io.WriteString(w, r.URL.Query().Get("key"))
		case "/api/gps/tile":
			w.Header().Set("Content-Type", "image/png")
			io.WriteString(w, "tile:"+r.URL.Query().Get("z")+","+r.URL.Query().Get("x")+","+r.URL.Query().Get("y"))
		case "/api/gps/icon":
			w.Header().Set("Content-Type", "image/png")
			io.WriteString(w, "icon:"+r.URL.Query().Get("sprite"))
		case "/api/gallery":
			io.WriteString(w, `{"photos":[]}`)
		case "/api/gallery/photo":
			io.WriteString(w, "jpg")
		case "/api/quick/messages":
			w.WriteHeader(200)
		case "/api/unpair":
			io.WriteString(w, `{"ok":true,"unpaired":true}`)
		default:
			w.WriteHeader(404)
		}
	}))
	defer game.Close()

	s := &relay{
		public: "127.0.0.1:8768",
		local:  "127.0.0.1:18767",
		onUnpair: func() {
			unpaired.Add(1)
		},
	}
	s.connect("tcp4", game.Listener.Addr().String())
	if _, _, err := s.qr.issue(time.Now(), lifetime); err != nil {
		t.Fatal(err)
	}

	for _, tc := range []struct {
		method string
		path   string
		code   int
		want   string
	}{
		{"GET", "/manifest.json", 200, "iFruit Companion"},
		{"GET", "/sw.js", 200, "skipWaiting"},
		{"GET", "/icon.svg", 200, "<svg"},
		{"GET", "/api/handset?key=ring1", 200, "ring1"},
		{"GET", "/api/gps/tile?z=0&x=1&y=-2", 200, "tile:0,1,-2"},
		{"GET", "/api/gps/icon?sprite=3b82b0c7", 200, "icon:3b82b0c7"},
		{"GET", "/api/gallery", 200, `"photos"`},
		{"GET", "/api/gallery/photo?name=GA8_1", 200, "jpg"},
		{"POST", "/api/quick/messages", 200, ""},
		{"POST", "/api/unpair", 200, `"unpaired":true`},
	} {
		r := httptest.NewRequest(tc.method, tc.path, nil)
		r.Host = s.public
		w := httptest.NewRecorder()
		s.ServeHTTP(w, r)
		if w.Code != tc.code || (tc.want != "" && !strings.Contains(w.Body.String(), tc.want)) {
			t.Fatalf("%s %s: got %d %q", tc.method, tc.path, w.Code, w.Body.String())
		}
		if tc.path == "/sw.js" && w.Header().Get("Service-Worker-Allowed") != "/" {
			t.Fatal("missing Service-Worker-Allowed header")
		}
		if !strings.Contains(w.Header().Get("Content-Security-Policy"), "worker-src 'self'") {
			t.Fatal("CSP missing worker-src 'self'")
		}
	}
	if s.qr.code != "" {
		t.Fatal("QR ticket was not invalidated after unpair")
	}
	time.Sleep(250 * time.Millisecond)
	if unpaired.Load() != 1 {
		t.Fatalf("expected onUnpair callback once, got %d", unpaired.Load())
	}
}

func TestTailscaleHostForwardedOnOriginMatch(t *testing.T) {
	var gotHost, gotOrigin string
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		gotHost = r.Host
		gotOrigin = r.Header.Get("Origin")
		w.WriteHeader(200)
	}))
	defer game.Close()

	tsHost := "box.tail123.ts.net:8768"
	s := &relay{
		public:     "100.64.0.9:8768",
		publicHost: tsHost,
		scheme:     "https",
	}
	s.connect("tcp4", game.Listener.Addr().String())
	r := httptest.NewRequest("GET", "/api/status", nil)
	r.Host = tsHost
	r.Header.Set("Origin", "https://"+tsHost)
	w := httptest.NewRecorder()
	s.ServeHTTP(w, r)
	if w.Code != 200 || gotHost != tsHost || gotOrigin != "https://"+tsHost {
		t.Fatalf("unexpected forward: code=%d host=%q origin=%q", w.Code, gotHost, gotOrigin)
	}
}

func TestUnconfirmedUnpairKeepsTicketAndRelay(t *testing.T) {
	for _, body := range []string{"", "bad JSON", `{"ok":true}`, `{"ok":true,"unpaired":false}`, `{"ok":"true","unpaired":true}`, `{"ok":true,"unpaired":true}{}`, strings.Repeat(" ", 4096) + `{"ok":true,"unpaired":true}`} {
		game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { io.WriteString(w, body) }))
		var restarted atomic.Bool
		s := &relay{public: "127.0.0.1:8768", local: "127.0.0.1:18767", onUnpair: func() { restarted.Store(true) }}
		s.connect("tcp4", game.Listener.Addr().String())
		if _, _, err := s.qr.issue(time.Now(), lifetime); err != nil {
			t.Fatal(err)
		}
		r := httptest.NewRequest("POST", "/api/unpair", nil)
		r.Host = s.public
		w := httptest.NewRecorder()
		s.ServeHTTP(w, r)
		game.Close()
		if w.Code != http.StatusServiceUnavailable || s.qr.code == "" || restarted.Load() {
			t.Fatalf("unconfirmed reply (%d bytes) accepted: HTTP %d", len(body), w.Code)
		}
	}
}

func TestOutstandingCodesCannotReturnRetiredCredentials(t *testing.T) {
	path := filepath.Join(t.TempDir(), "companion.json")
	original := `{"token":"fixture-0123456789","pin":"1234"}`
	for _, next := range []string{
		original, "{", `{"token":"fixture-0123456789","pin":"4567"}`,
		`{"token":"changed-0123456789","pin":"1234"}`,
	} {
		write := func(data string) {
			t.Helper()
			if err := os.WriteFile(path, []byte(data), 0600); err != nil {
				t.Fatal(err)
			}
		}
		write(original)
		creds, err := readCredentials(path)
		if err != nil {
			t.Fatal(err)
		}
		s := &relay{configPath: path, creds: creds, public: "127.0.0.1:8768"}
		a := &androidRelay{parent: s, public: "127.0.0.1:9768"}
		if _, _, err = a.issue("0"); err != nil {
			t.Fatal(err)
		}
		web, _, err := s.qr.issue(time.Now(), lifetime)
		if err != nil {
			t.Fatal(err)
		}
		write(next)
		r := httptest.NewRequest("POST", "/pair", nil)
		r.Host = s.public
		r.Header.Set("Authorization", "Pair "+web)
		w := httptest.NewRecorder()
		s.ServeHTTP(w, r)
		want := next == original
		if (w.Code == 200) != want || (!want && w.Code != 403) {
			t.Fatalf("web status %d, valid=%t", w.Code, want)
		}
		if (a.redeem(r.Context(), "Pair "+a.ticket.code) != "") != want {
			t.Fatalf("unexpected Android redemption, valid=%t", want)
		}
	}
}

func TestTLSKeyContinuityOnIPChange(t *testing.T) {
	dir := t.TempDir()
	keyPath := filepath.Join(dir, "ifruit_key.pem")
	certPath := filepath.Join(dir, "ifruit_cert.pem")
	parent := &relay{creds: credentials{Token: "fixture-token-012345", PIN: "9827"}}

	cfg1, err := ensureSelfSignedTLS(dir, []string{"192.168.1.42"})
	if err != nil {
		t.Fatal(err)
	}
	key1, err := os.ReadFile(keyPath)
	if err != nil {
		t.Fatal(err)
	}
	leaf1, spki1 := tlsCertFingerprints(cfg1)
	if len(leaf1) != 64 || len(spki1) != 64 {
		t.Fatalf("unexpected fingerprints: leaf=%q spki=%q", leaf1, spki1)
	}
	android1, err := newAndroid(parent, "192.168.1.42:9768", cfg1)
	if err != nil {
		t.Fatal(err)
	}

	// Simulate DHCP lease change to a new LAN IP.
	cfg2, err := ensureSelfSignedTLS(dir, []string{"192.168.1.88"})
	if err != nil {
		t.Fatal(err)
	}
	key2, err := os.ReadFile(keyPath)
	if err != nil {
		t.Fatal(err)
	}
	if string(key1) != string(key2) {
		t.Fatal("private key regenerated on LAN IP change")
	}
	leaf2, spki2 := tlsCertFingerprints(cfg2)
	if spki1 != spki2 {
		t.Fatalf("SPKI changed across IP rotation: %s != %s", spki1, spki2)
	}
	android2, err := newAndroid(parent, "192.168.1.88:9768", cfg2)
	if err != nil {
		t.Fatal(err)
	}
	if android1.creds != android2.creds {
		t.Fatal("derived Android credentials changed on IP rotation")
	}
	if android2.pubFP != spki1 {
		t.Fatalf("android pubFP mismatch: %s != %s", android2.pubFP, spki1)
	}
	cert2, err := parseLeafCert(certPath)
	if err != nil {
		t.Fatal(err)
	}
	wantSANs := []netip.Addr{
		netip.MustParseAddr("127.0.0.1"),
		netip.MustParseAddr("192.168.1.88"),
		netip.MustParseAddr("192.168.1.42"),
	}
	if !certHasIPsAndValidity(cert2, wantSANs, 30*24*time.Hour) {
		t.Fatal("rotated cert missing preserved prior LAN IP SAN")
	}

	// Returning to the earlier IP must reuse the exact same leaf certificate.
	cfg3, err := ensureSelfSignedTLS(dir, []string{"192.168.1.42"})
	if err != nil {
		t.Fatal(err)
	}
	leaf3, _ := tlsCertFingerprints(cfg3)
	if leaf3 != leaf2 {
		t.Fatalf("expected leaf reuse when returning to preserved IP: %s != %s", leaf3, leaf2)
	}
}
