package main

import (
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
)

func TestSingleUseExpiryAndReplacement(t *testing.T) {
	var ticket ticket
	now := time.Now()
	issue := func() string {
		code, err := ticket.issue(now)
		if err != nil || len(code) != 32 {
			t.Fatal("issue", err)
		}
		return "Pair " + code
	}
	old := issue()
	current := issue()
	if ticket.consume(old, now) || ticket.consume("Pair garbage", now) || ticket.consume(current, now.Add(lifetime)) {
		t.Fatal("stale or invalid ticket accepted")
	}
	valid := issue()
	var wg sync.WaitGroup
	var wins atomic.Int32
	for i := 0; i < 32; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			if ticket.consume(valid, now) {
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
	for _, addr := range []string{"evil.test", s.public, s.local} {
		if request(true, "POST", addr, "/qr", "http://evil.test", "").Code != 403 && addr != s.local {
			t.Fatal("invalid local host")
		}
		if request(true, "POST", addr, "/qr", "http://evil.test", "").Code == 200 {
			t.Fatal("third party issued QR")
		}
	}
	result := request(true, "POST", s.local, "/qr", "http://"+s.local, "")
	if result.Code != 200 || !bytes.HasPrefix(result.Body.Bytes(), []byte("\x89PNG")) {
		t.Fatal("QR generation")
	}
	for _, path := range []string{"/qr", "/state", "/api/admin", "/pair", "/setup", "/", "/iFruitCompanion.apk"} {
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
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &pair) != nil || pair.credentials != s.creds || pair.Port != s.port {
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
