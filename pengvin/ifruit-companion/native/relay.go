// SPDX-License-Identifier: GPL-3.0-or-later
// The public listener serves one private interface. Only the separate loopback
// listener can mint a QR. Hosts, routes and upstreams are never taken from a URL.
package main

import (
	"bytes"
	"context"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	_ "embed"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"net/http/httputil"
	"strings"
	"sync"
	"time"

	"github.com/skip2/go-qrcode"
)

//go:embed assets/iFruitCompanion.apk
var apk []byte

//go:embed assets/apk.sha256
var manifest string

//go:embed assets/web.html
var web []byte

//go:embed assets/setup.html
var setup []byte

//go:embed assets/desktop.html
var desktop []byte

const lifetime = 5 * time.Minute

type credentials struct {
	Token string `json:"token"`
	PIN   string `json:"pin"`
}

type ticket struct {
	mu      sync.Mutex
	code    string
	expires time.Time
	used    bool
}

func (t *ticket) issue(now time.Time) (string, error) {
	var b [16]byte
	if _, err := rand.Read(b[:]); err != nil {
		return "", err
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	t.code, t.expires, t.used = hex.EncodeToString(b[:]), now.Add(lifetime), false
	return t.code, nil
}

func (t *ticket) consume(header string, now time.Time) bool {
	t.mu.Lock()
	defer t.mu.Unlock()
	if t.code == "" || !now.Before(t.expires) || subtle.ConstantTimeCompare([]byte(header), []byte("Pair "+t.code)) != 1 {
		return false
	}
	t.code, t.used = "", true
	return true
}

type relay struct {
	creds         credentials
	public, local string
	port          int
	qr            ticket
	proxy         *httputil.ReverseProxy
	paired        func()
	ips           []string
	choose        func(string) error
}

func validAPK(data []byte) bool {
	return fmt.Sprintf("%x", sha256.Sum256(data)) == strings.Fields(manifest)[0]
}

func protect(w http.ResponseWriter) {
	h := w.Header()
	h.Set("Cache-Control", "no-store")
	h.Set("Referrer-Policy", "no-referrer")
	h.Set("X-Content-Type-Options", "nosniff")
	h.Set("Content-Security-Policy", "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' blob: data:; connect-src 'self' ws: wss:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")
}

func page(w http.ResponseWriter, b []byte) {
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	w.Write(b)
}

func (s *relay) admin(w http.ResponseWriter, r *http.Request) {
	protect(w)
	if r.Host != s.local {
		http.Error(w, "local only", 403)
		return
	}
	if r.Method == "POST" && (r.Header.Get("Origin") != "http://"+s.local || r.Header.Get("X-iFruit-Setup") != "1") {
		http.Error(w, "invalid origin", 403)
		return
	}
	switch {
	case r.Method == "POST" && r.URL.Path == "/interface" && s.choose != nil:
		if s.choose(r.URL.Query().Get("address")) != nil {
			http.Error(w, "invalid network", 400)
			return
		}
		w.WriteHeader(204)
	case r.Method == "GET" && r.URL.Path == "/interfaces":
		json.NewEncoder(w).Encode(s.ips)
	case r.Method == "GET" && r.URL.Path == "/":
		page(w, bytes.ReplaceAll(desktop, []byte("PUBLIC_ADDRESS"), []byte(s.public)))
	case r.Method == "POST" && r.URL.Path == "/qr":
		code, err := s.qr.issue(time.Now())
		if err != nil {
			http.Error(w, "randomness unavailable", 500)
			return
		}
		png, err := qrcode.Encode("http://"+s.public+"/setup#"+code, qrcode.Medium, -8)
		if err != nil {
			http.Error(w, "QR unavailable", 500)
			return
		}
		w.Header().Set("Content-Type", "image/png")
		w.Write(png)
	case r.Method == "GET" && r.URL.Path == "/state":
		s.qr.mu.Lock()
		defer s.qr.mu.Unlock()
		json.NewEncoder(w).Encode(map[string]any{"paired": s.qr.used, "seconds": max(0, int(time.Until(s.qr.expires).Seconds()))})
	default:
		http.NotFound(w, r)
	}
}

func companionRoute(method, path string) bool {
	switch path {
	case "/api/ws", "/api/status", "/stream":
		return method == "GET"
	case "/api/unlock", "/api/lock", "/api/input", "/api/input/seq", "/api/resync", "/api/touch", "/api/look", "/api/camera", "/api/config":
		return method == "POST"
	}
	return false
}

func (s *relay) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	protect(w)
	if r.URL.IsAbs() || r.URL.RawPath != "" || r.Host != s.public || (r.Header.Get("Origin") != "" && r.Header.Get("Origin") != "http://"+s.public) {
		http.Error(w, "invalid origin", 403)
		return
	}
	if len(r.TransferEncoding) > 0 || r.ContentLength > 65536 {
		http.Error(w, "invalid body", 413)
		return
	}
	if r.ContentLength > 0 {
		data, err := io.ReadAll(http.MaxBytesReader(w, r.Body, 65536))
		if err != nil {
			http.Error(w, "invalid body", 400)
			return
		}
		r.Body = io.NopCloser(bytes.NewReader(data))
	}
	switch {
	case r.Method == "GET" && r.URL.Path == "/setup":
		page(w, setup)
	case r.Method == "GET" && r.URL.Path == "/":
		page(w, web)
	case r.Method == "GET" && r.URL.Path == "/iFruitCompanion.apk":
		if !validAPK(apk) {
			http.Error(w, "APK verification failed", 500)
			return
		}
		w.Header().Set("Content-Type", "application/vnd.android.package-archive")
		w.Header().Set("Content-Disposition", `attachment; filename="iFruitCompanion.apk"`)
		http.ServeContent(w, r, "iFruitCompanion.apk", time.Time{}, bytes.NewReader(apk))
	case r.Method == "POST" && r.URL.Path == "/pair":
		if !s.qr.consume(r.Header.Get("Authorization"), time.Now()) {
			http.Error(w, "invalid or expired pairing", 403)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		if s.paired != nil {
			s.paired()
		}
		json.NewEncoder(w).Encode(struct {
			credentials
			Port int `json:"port"`
		}{s.creds, s.port})
	case companionRoute(r.Method, r.URL.Path):
		if r.Header.Get("Upgrade") != "" && (r.URL.Path != "/api/ws" || !strings.EqualFold(r.Header.Get("Upgrade"), "websocket")) {
			http.Error(w, "invalid upgrade", 400)
			return
		}
		// Never let caller-supplied idempotency keys make a POST replayable.
		r.Header.Del("Idempotency-Key")
		r.Header.Del("X-Idempotency-Key")
		s.proxy.ServeHTTP(w, r)
	default:
		http.NotFound(w, r)
	}
}

func (s *relay) connect(network, address string) {
	dial := net.Dialer{Timeout: 2 * time.Second}
	transport := &http.Transport{
		DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
			return dial.DialContext(ctx, network, address)
		},
		DisableCompression: true, IdleConnTimeout: 12 * time.Second, ResponseHeaderTimeout: 10 * time.Second, MaxResponseHeaderBytes: 16 << 10,
	}
	s.proxy = &httputil.ReverseProxy{
		Transport: transport, FlushInterval: -1, ErrorLog: log.New(io.Discard, "", 0),
		Rewrite: func(p *httputil.ProxyRequest) {
			p.Out.URL.Scheme = "http"
			p.Out.URL.Host = s.public
			p.Out.Host = s.public
		},
		ModifyResponse: func(resp *http.Response) error {
			if resp.StatusCode == http.StatusOK && resp.Request.URL.Path == "/stream" && resp.Header.Get("X-iFruit-Framing") == "jpeg-v1" {
				// Limit bytes already queued in the kernel as well as pending JPEGs.
				if c, ok := resp.Request.Context().Value(clientKey{}).(*client); ok {
					if tcp, ok := c.Conn.(*net.TCPConn); ok {
						_ = tcp.SetWriteBuffer(48 << 10)
					}
				}
				body := latestStream(resp.Body)
				// Preserve exact byte framing for non-MIME consumers.
				body.preamble = resp.Request.Header.Get("Accept") == "multipart/x-mixed-replace" && resp.ContentLength < 0
				resp.Body = body
			}
			if resp.StatusCode == 200 && resp.Request.URL.Path == "/api/status" && s.paired != nil {
				s.paired()
			}
			if resp.StatusCode >= 300 && resp.StatusCode < 400 {
				return errors.New("unexpected redirect")
			}
			return nil
		},
		ErrorHandler: func(w http.ResponseWriter, _ *http.Request, _ error) { http.Error(w, "game unavailable", 503) },
	}
}
