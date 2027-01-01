package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/skip2/go-qrcode"
)

func TestSingleUseExpiryAndReplacement(t *testing.T) {
	var ticket ticket
	now := time.Now()
	issue := func() string {
		code, _, err := ticket.issue(now, lifetime)
		if err != nil || len(code) != 32 {
			t.Fatal("issue", err)
		}
		return "Pair " + code
	}
	old := issue()
	current := issue()
	if ticket.consume(old, now) != "" || ticket.consume("Pair garbage", now) != "" || ticket.consume(current, now.Add(lifetime)) != "" {
		t.Fatal("stale or invalid ticket accepted")
	}
	valid := issue()
	var wg sync.WaitGroup
	var wins atomic.Int32
	for i := 0; i < 32; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			if ticket.consume(valid, now) != "" {
				wins.Add(1)
			}
		}()
	}
	wg.Wait()
	if wins.Load() != 1 {
		t.Fatalf("concurrent redemptions: %d", wins.Load())
	}
}

func TestSetupBoundaries(t *testing.T) {
	s := &relay{creds: credentials{"test-token-not-for-export", "0987"}, local: "127.0.0.1:18767", public: "192.168.1.8:8768", port: 8768}
	request := func(admin bool, method, addr, path, origin, auth string) *httptest.ResponseRecorder {
		r := httptest.NewRequest(method, path, nil)
		r.Host = addr
		r.Header.Set("Origin", origin)
		r.Header.Set("Authorization", auth)
		r.Header.Set("X-iFruit-Setup", "1")
		w := httptest.NewRecorder()
		if admin {
			s.admin(w, r)
		} else {
			s.ServeHTTP(w, r)
		}
		return w
	}
	setup := func() string { return request(true, "GET", s.local, "/", "", "").Body.String() }
	if page := setup(); !strings.Contains(page, "Unavailable. Open Android connection help") || !strings.Contains(page, `id="secure" disabled`) {
		t.Fatal("setup must report a missing Android listener")
	}
	s.mobile.active = &androidRelay{public: "192.168.1.8:53317"}
	if page := setup(); !strings.Contains(page, "192.168.1.8:53317") || !strings.Contains(page, s.public) || !strings.Contains(page, `id="secure">`) {
		t.Fatal("setup must distinguish the Android endpoint from the web endpoint")
	}
	s.mobile.active = nil
	for _, addr := range []string{"evil.test", s.public, s.local} {
		if request(true, "POST", addr, "/qr", "http://evil.test", "").Code != 403 && addr != s.local {
			t.Fatal("invalid local host")
		}
		if request(true, "POST", addr, "/qr", "http://evil.test", "").Code == 200 {
			t.Fatal("third party issued QR")
		}
	}
	if request(true, "POST", s.local, "/install-qr", "http://evil.test", "").Code != 403 ||
		request(false, "POST", s.public, "/install-qr", "http://"+s.public, "").Code == 200 {
		t.Fatal("install QR must be desktop only")
	}
	install := func() {
		t.Helper()
		prior := s.qr.code
		expected, err := qrcode.Encode(s.origin()+"/setup", qrcode.Medium, -8)
		w := request(true, "POST", s.local, "/install-qr", "http://"+s.local, "")
		if err != nil || w.Code != 200 || !bytes.Equal(w.Body.Bytes(), expected) || s.qr.code != prior {
			t.Fatal("install QR must contain only the setup URL and leave pairing state alone")
		}
	}
	install()
	result := request(true, "POST", s.local, "/qr", "http://"+s.local, "")
	if result.Code != 200 || !bytes.HasPrefix(result.Body.Bytes(), []byte("\x89PNG")) {
		t.Fatal("QR generation")
	}
	install()
	if request(true, "GET", s.local, "/state?android=1", "", "").Code != 503 {
		t.Fatal("missing Android listener returned web pairing state")
	}
	for _, path := range []string{"/qr", "/secure-qr", "/android-link", "/install-qr", "/state", "/api/admin", "/pair", "/setup", "/", "/iFruitCompanion.apk"} {
		w := request(false, "GET", s.public, path, "", "")
		if w.Header().Get("Cache-Control") != "no-store" || bytes.Contains(w.Body.Bytes(), []byte(s.creds.Token)) || bytes.Contains(w.Body.Bytes(), []byte(s.qr.code)) {
			t.Fatal("exposed sensitive data", path)
		}
		switch path {
		case "/iFruitCompanion.apk":
			if w.Code != 200 || !validAPK(w.Body.Bytes()) || validAPK(append([]byte{1}, apk...)) {
				t.Fatal("APK integrity")
			}
		case "/setup", "/":
			if w.Code != 200 {
				t.Fatal("missing page", path)
			}
		default:
			if w.Code != 404 {
				t.Fatal("public route", path, w.Code)
			}
		}
	}
	code := "Pair " + s.qr.code
	for _, origin := range []string{"null", "http://untrusted"} {
		if request(false, "POST", s.public, "/pair", origin, code).Code != 403 {
			t.Fatal("cross-origin exchange")
		}
	}
	if request(false, "POST", s.public, "/pair?code="+s.qr.code, "", "").Code != 403 {
		t.Fatal("ticket in URL accepted")
	}
	w := request(false, "POST", s.public, "/pair", "", code)
	var pair struct {
		credentials
		Port int
	}
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &pair) != nil || pair.credentials == s.creds || len(pair.Token) < 16 || pair.PIN == "" || pair.Port != s.port {
		t.Fatal("bad redemption")
	}
	if request(false, "POST", s.public, "/pair", "", code).Code != 403 {
		t.Fatal("replayed ticket")
	}
}

func TestProxyTransports(t *testing.T) {
	for _, network := range []string{"unix", "tcp4"} {
		t.Run(network, func(t *testing.T) {
			addr := "127.0.0.1:0"
			if network == "unix" {
				addr = filepath.Join(t.TempDir(), "test.sock")
			}
			l, err := net.Listen(network, addr)
			if err != nil {
				t.Fatal(err)
			}
			defer l.Close()
			var count atomic.Int32
			game := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
				if r.Header.Get("Authorization") != "Bearer fixture:1234" {
					w.WriteHeader(401)
					return
				}
				switch r.URL.Path {
				case "/api/status":
					fmt.Fprint(w, "status")
				case "/stream":
					fmt.Fprint(w, "--frame\r\n")
				case "/api/touch":
					count.Add(1)
					if r.Header.Get("Idempotency-Key") != "" {
						t.Error("retry key forwarded")
					}
					c, _, _ := w.(http.Hijacker).Hijack()
					c.Close() // Deliberately lose the response after accepting a touch.
				case "/api/ws":
					c, rw, _ := w.(http.Hijacker).Hijack()
					defer c.Close()
					rw.WriteString("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\nhello")
					rw.Flush()
				}
			})
			go http.Serve(l, game)
			proxyListener, _ := net.Listen("tcp4", "127.0.0.1:0")
			defer proxyListener.Close()
			s := &relay{public: proxyListener.Addr().String()}
			s.connect(network, l.Addr().String())
			go serve(proxyListener, s)
			call := func(method, path string, size int) (int, string) {
				r, _ := http.NewRequest(method, "http://"+s.public+path, strings.NewReader(strings.Repeat("x", size)))
				r.Header.Set("Authorization", "Bearer fixture:1234")
				if method == "POST" {
					r.Header.Set("Idempotency-Key", "fake")
				}
				if path == "/api/ws" {
					r.Header.Set("Connection", "Upgrade")
					r.Header.Set("Upgrade", "websocket")
				}
				resp, err := (&http.Client{Timeout: 2 * time.Second}).Do(r)
				if err != nil {
					t.Fatal(err)
				}
				defer resp.Body.Close()
				b, _ := io.ReadAll(io.LimitReader(resp.Body, 100))
				return resp.StatusCode, string(b)
			}
			if status, body := call("GET", "/api/status", 0); status != 200 || body != "status" {
				t.Fatal("status", status, body)
			}
			if status, _ := call("POST", "/api/touch", 65537); status != 413 {
				t.Fatal("body limit", status)
			}
			if status, _ := call("POST", "/api/touch", 0); status != 503 || count.Load() != 1 {
				t.Fatal("tap replay", status, count.Load())
			}
			if status, body := call("GET", "/stream", 0); status != 200 || body != "--frame\r\n" {
				t.Fatal("stream", status, body)
			}
			if status, body := call("GET", "/api/ws", 0); status != 101 || body != "hello" {
				t.Fatal("upgrade", status, body)
			}
		})
	}
}

func TestInterfaceAndExistingRelay(t *testing.T) {
	for _, ip := range []string{"0.0.0.0", "224.1.2.3", "::", "8.8.8.8", "example.org", "100.128.0.1"} {
		if len(addresses(ip)) != 0 {
			t.Fatal("unsafe auto-bind", ip)
		}
	}
	for _, ip := range []string{"192.168.1.2", "10.1.2.3", "100.74.1.4", "172.16.0.1"} {
		if !private(netip.MustParseAddr(ip)) {
			t.Fatal("private address rejected", ip)
		}
	}
	existingService := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "" {
			t.Error("probe leaked credentials")
		}
		w.Write(web)
	}))
	defer existingService.Close()
	addr := existingService.Listener.Addr().(*net.TCPAddr)
	l, ext, err := bind([]string{"127.0.0.1"}, addr.Port)
	if err != nil || !ext || l.Addr().String() == addr.String() {
		t.Fatal("existing service not preserved", err)
	}
	l.Close()
	if !existing(addr.String()) {
		t.Fatal("service stopped")
	}
	other := httptest.NewServer(http.NotFoundHandler())
	defer other.Close()
	if _, _, err := bind([]string{"127.0.0.1"}, other.Listener.Addr().(*net.TCPAddr).Port); err == nil {
		t.Fatal("unrelated listener mistaken for relay")
	}
}

// The signed Android client uses a 3.5 s socket read timeout. During loading
// it must stay subscribed even if the game hasn't rendered any JPEGs yet.
func TestPhoneWaitsForFirstFrameOnOneConnection(t *testing.T) {
	release := make(chan struct{})
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "multipart/x-mixed-replace; boundary=frame")
		w.Header().Set("X-iFruit-Framing", "jpeg-v1")
		w.(http.Flusher).Flush()
		select {
		case <-release:
		case <-r.Context().Done():
			return
		}
		w.Write(testPart(1))
		w.(http.Flusher).Flush()
		time.Sleep(1300 * time.Millisecond)
		w.Write(testPart(2))
	}))
	defer game.Close()
	s := new(relay)
	proxy := httptest.NewUnstartedServer(s)
	s.public = proxy.Listener.Addr().String()
	s.connect("tcp4", game.Listener.Addr().String())
	proxy.Start()
	defer proxy.Close()
	c, err := net.DialTimeout("tcp4", s.public, 2*time.Second)
	if err != nil {
		t.Fatal(err)
	}
	defer c.Close()
	c.SetDeadline(time.Now().Add(3500 * time.Millisecond))
	req, _ := http.NewRequest("GET", proxy.URL+"/stream", nil)
	req.Header.Set("Accept", "multipart/x-mixed-replace")
	if err := req.Write(c); err != nil {
		t.Fatal(err)
	}
	res, err := http.ReadResponse(bufio.NewReader(c), req)
	if err != nil {
		t.Fatal(err)
	}
	if res.StatusCode != 200 {
		t.Fatal(res.Status)
	}
	// Four 1 s pulses span a complete Android timeout. Read in single
	// bytes to cover split CRLFs. No heartbeat may interrupt a live frame.
	for range 4 {
		for _, want := range []byte("\r\n") {
			c.SetReadDeadline(time.Now().Add(3500 * time.Millisecond))
			var b [1]byte
			if _, err := io.ReadFull(res.Body, b[:]); err != nil || b[0] != want {
				t.Fatalf("loading preamble %q, %v", b, err)
			}
		}
	}
	close(release)
	c.SetReadDeadline(time.Now().Add(3500 * time.Millisecond))
	got, err := io.ReadAll(res.Body)
	if err != nil || !bytes.Equal(got, append(testPart(1), testPart(2)...)) {
		t.Fatalf("unexpected frame bytes %q, %v", got, err)
	}
	res.Body.Close()
}

func TestLoadingStreamDisconnectReleasesViewer(t *testing.T) {
	gone := make(chan struct{})
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("X-iFruit-Framing", "jpeg-v1")
		w.(http.Flusher).Flush()
		// Even if the downstream phone leaves while no JPEG exists, the
		// upstream subscription must end so queued input can be cancelled.
		select {
		case <-r.Context().Done():
			close(gone)
		case <-time.After(8 * time.Second):
		}
	}))
	defer game.Close()
	s := new(relay)
	proxy := httptest.NewUnstartedServer(s)
	s.public = proxy.Listener.Addr().String()
	s.connect("tcp4", game.Listener.Addr().String())
	proxy.Start()
	defer proxy.Close()
	req, _ := http.NewRequest("GET", proxy.URL+"/stream", nil)
	req.Header.Set("Accept", "multipart/x-mixed-replace")
	res, err := (&http.Client{Timeout: 3500 * time.Millisecond}).Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	var pulse [2]byte
	if _, err = io.ReadFull(res.Body, pulse[:]); err != nil || string(pulse[:]) != "\r\n" {
		t.Fatalf("pre-frame response %q, %v", pulse, err)
	}
	res.Body.Close()
	select {
	case <-gone:
	case <-time.After(2 * time.Second):
		t.Fatal("disconnected phone still has a viewer")
	}
}

func TestDesktopTicketOwnership(t *testing.T) {
	s := &relay{local: "127.0.0.1:18767", public: "192.168.1.1:8768"}
	a := &androidRelay{parent: s, public: "192.168.1.1:9768", cert: strings.Repeat("a", 64)}
	s.mobile.active = a
	request := func(method, path, id string) *httptest.ResponseRecorder {
		r := httptest.NewRequest(method, path, nil)
		r.Host = s.local
		r.Header.Set("Origin", "http://"+s.local)
		r.Header.Set("X-iFruit-Setup", "1")
		r.Header.Set("X-iFruit-Ticket", id)
		w := httptest.NewRecorder()
		s.admin(w, r)
		if w.Header().Get("Cache-Control") != "no-store" {
			t.Fatal("cacheable ticket response")
		}
		return w
	}
	issue := func(path string) string {
		w := request("POST", path, "")
		id := w.Header().Get("X-iFruit-Ticket")
		if w.Code != 200 || len(id) != 32 || id == a.ticket.code || id == s.qr.code {
			t.Fatal("missing or unsafe ticket identifier")
		}
		return id
	}
	status := func(path, id string, replaced, paired bool) {
		t.Helper()
		w := request("GET", path, id)
		var state struct{ Replaced, Paired bool }
		if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &state) != nil || state.Replaced != replaced || state.Paired != paired || strings.Contains(w.Body.String(), id) {
			t.Fatal("unexpected desktop status")
		}
	}
	web := issue("/qr")
	old := issue("/secure-qr")
	id := issue("/secure-qr")
	const state = "/state?android=1"
	status(state, old, true, false)
	status(state, id, false, false)
	status("/state", web, false, false)
	for _, boundary := range []string{"origin", "header", "public"} {
		r := httptest.NewRequest("POST", "/android-link", nil)
		r.Host = s.local
		r.Header.Set("Origin", "http://"+s.local)
		r.Header.Set("X-iFruit-Setup", "1")
		r.Header.Set("X-iFruit-Ticket", id)
		w := httptest.NewRecorder()
		switch boundary {
		case "origin":
			r.Header.Set("Origin", "http://example.org")
			s.admin(w, r)
		case "header":
			r.Header.Del("X-iFruit-Setup")
			s.admin(w, r)
		case "public":
			r.Host = s.public
			r.Header.Set("Origin", "http://"+s.public)
			s.ServeHTTP(w, r)
		}
		if w.Code < 400 || strings.Contains(w.Body.String(), a.ticket.code) {
			t.Fatal("link crossed desktop boundary", boundary)
		}
	}
	for _, other := range []string{old, web, ""} {
		if request("POST", "/android-link", other).Code != 409 {
			t.Fatal("link returned for wrong ticket")
		}
	}
	if request("GET", "/android-link", id).Code == 200 {
		t.Fatal("GET revealed link")
	}
	w := request("POST", "/android-link", id)
	if w.Code != 200 || !strings.HasPrefix(w.Body.String(), "ifruit://pair?") || !strings.Contains(w.Body.String(), "code="+a.ticket.code) {
		t.Fatal("link does not match active Android ticket")
	}
	if a.ticket.consume("Pair "+a.ticket.code, time.Now()) != id || request("POST", "/android-link", id).Code != 409 {
		t.Fatal("redeemed link was available")
	}
	a.ticket.finish(id, true)
	status(state, id, false, true)
	status(state, old, true, false)
	id = issue("/secure-qr")
	a.ticket.expires = time.Now().Add(-time.Second)
	if request("POST", "/android-link", id).Code != 409 {
		t.Fatal("expired link returned")
	}
	if _, _, err := a.issue("2"); err != nil {
		t.Fatal(err)
	}
	status(state, id, true, false)
	if request("POST", "/android-link", id).Code != 409 {
		t.Fatal("game link returned to desktop")
	}
	issue("/qr")
	status("/state", web, true, false)
}

func TestBrowserVideoMediaType(t *testing.T) {
	const mime = "multipart/x-mixed-replace; boundary=frame"
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", mime)
		w.Header().Set("X-iFruit-Framing", "jpeg-v1")
		w.Write(testPart(3))
	}))
	defer game.Close()
	s := new(relay)
	proxy := httptest.NewUnstartedServer(s)
	s.public = proxy.Listener.Addr().String()
	s.connect("tcp4", game.Listener.Addr().String())
	proxy.Start()
	defer proxy.Close()
	for accept, want := range map[string]string{
		"multipart/x-mixed-replace": mime,
		"*/*":                       mime,
		"application/octet-stream":  "application/octet-stream",
	} {
		req, _ := http.NewRequest("GET", proxy.URL+"/stream", nil)
		req.Header.Set("Accept", accept)
		res, err := (&http.Client{Timeout: 3 * time.Second}).Do(req)
		if err != nil {
			t.Fatal(err)
		}
		b, err := io.ReadAll(res.Body)
		res.Body.Close()
		if err != nil || res.Header.Get("Content-Type") != want || string(b) != string(testPart(3)) {
			t.Fatalf("Accept %s: got %s, %d bytes, %v", accept, res.Header.Get("Content-Type"), len(b), err)
		}
	}
}

func TestWebSocketPassesBinaryIFCAFrames(t *testing.T) {
	ifca := make([]byte, 12+960)
	copy(ifca[:4], "IFCA")
	ifca[4] = 7
	ifca[10] = 1
	for i := 12; i < len(ifca); i++ {
		ifca[i] = byte(i)
	}
	frame := make([]byte, 4+len(ifca))
	frame[0] = 0x82 // FIN + binary opcode
	frame[1] = 126
	frame[2] = byte(len(ifca) >> 8)
	frame[3] = byte(len(ifca))
	copy(frame[4:], ifca)

	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		hj, ok := w.(http.Hijacker)
		if !ok {
			http.Error(w, "no hijack", 500)
			return
		}
		conn, rw, err := hj.Hijack()
		if err != nil {
			return
		}
		defer conn.Close()
		rw.WriteString("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n")
		rw.Write(frame)
		rw.Flush()
	}))
	defer game.Close()

	s := new(relay)
	proxy := httptest.NewUnstartedServer(s)
	s.public = proxy.Listener.Addr().String()
	s.connect("tcp4", game.Listener.Addr().String())
	proxy.Start()
	defer proxy.Close()

	conn, err := net.DialTimeout("tcp", s.public, 2*time.Second)
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	conn.SetDeadline(time.Now().Add(3 * time.Second))
	fmt.Fprintf(conn, "GET /api/ws HTTP/1.1\r\nHost: %s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n", s.public)
	br := bufio.NewReader(conn)
	resp, err := http.ReadResponse(br, nil)
	if err != nil || resp.StatusCode != 101 {
		t.Fatalf("ws upgrade failed: %v %v", resp, err)
	}
	got := make([]byte, len(frame))
	if _, err := io.ReadFull(br, got); err != nil {
		t.Fatalf("read IFCA frame: %v", err)
	}
	if !bytes.Equal(got, frame) {
		t.Fatalf("IFCA frame altered through relay: got %d bytes", len(got))
	}
}
