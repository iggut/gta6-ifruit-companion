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
	"os"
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

//go:embed assets/icon.svg
var iconSVG []byte

var pwaManifest = []byte(`{"name":"iFruit Companion","short_name":"iFruit","start_url":"/","display":"standalone","orientation":"portrait","background_color":"#090d17","theme_color":"#090d17","icons":[{"src":"/icon.svg","sizes":"any","type":"image/svg+xml","purpose":"any maskable"}]}`)

var pwaSW = []byte(`'use strict';
self.addEventListener('install', function(){ self.skipWaiting(); });
self.addEventListener('activate', function(e){ e.waitUntil(self.clients.claim()); });
self.addEventListener('fetch', function(e){
  var u = new URL(e.request.url);
  if (e.request.method !== 'GET' || u.origin !== self.location.origin) return;
  if (u.pathname.startsWith('/api/') || u.pathname === '/stream' || u.pathname === '/pair' || u.pathname === '/setup' || u.pathname === '/iFruitCompanion.apk') return;
  e.respondWith(fetch(e.request).catch(function(){ return new Response('Offline', {status: 503}); }));
});
`)

const lifetime = 5 * time.Minute

type credentials struct {
	Token string `json:"token"`
	PIN   string `json:"pin"`
}

type ticket struct {
	mu      sync.Mutex
	code    string
	id      string // Independent of the redemption code. Identifies one desktop QR.
	expires time.Time
	used    bool
}

func (t *ticket) issue(now time.Time, ttl time.Duration) (code, id string, err error) {
	var b [32]byte
	if _, err := rand.Read(b[:]); err != nil {
		return "", "", err
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	t.code, t.id = hex.EncodeToString(b[:16]), hex.EncodeToString(b[16:])
	t.expires, t.used = now.Add(ttl), false
	return t.code, t.id, nil
}

// Claim a code once. Do not report success to setup until its new device
// has been persisted. A replacement code owns a different ticket ID.
func (t *ticket) consume(header string, now time.Time) string {
	t.mu.Lock()
	defer t.mu.Unlock()
	if t.code == "" || !now.Before(t.expires) || subtle.ConstantTimeCompare([]byte(header), []byte("Pair "+t.code)) != 1 {
		return ""
	}
	t.code = ""
	return t.id
}

func (t *ticket) finish(id string, paired bool) {
	t.mu.Lock()
	defer t.mu.Unlock()
	if id != "" && t.id == id {
		t.used = paired
		if !paired {
			t.expires = time.Time{}
		}
	}
}

func (t *ticket) invalidate() {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.code, t.id, t.expires, t.used = "", "", time.Time{}, false
}

type relay struct {
	gps           gpsMap
	devices       deviceStore
	browser       webPorts
	cameraPool    viewerPool
	cameraReports cameraReports
	mobile        mobilePorts
	mdns          mdnsState
	usb           usbState
	telemetry     telemetryState
	creds         credentials
	configPath    string
	public, local string
	publicHost    string
	scheme        string
	tlsMode       string
	tsDomain      string
	port          int
	qr            ticket
	proxy         *httputil.ReverseProxy
	onUnpair      func()
	unpair        func() error
	ips           []string
	choose        func(string) error
	chooseTLS     func(string) error
}

func (s *relay) effScheme() string {
	if s.scheme == "https" {
		return "https"
	}
	return "http"
}

func (s *relay) origin() string {
	return s.effScheme() + "://" + s.webBinding().host
}

func (b *webBinding) accepts(scheme, host, origin string) bool {
	return (host == b.address || host == b.host) && (origin == "" || origin == scheme+"://"+b.address || origin == scheme+"://"+b.host)
}

func validAPK(data []byte) bool {
	return fmt.Sprintf("%x", sha256.Sum256(data)) == strings.Fields(manifest)[0]
}

func protect(w http.ResponseWriter) {
	h := w.Header()
	h.Set("Cache-Control", "no-store")
	h.Set("Referrer-Policy", "no-referrer")
	h.Set("X-Content-Type-Options", "nosniff")
	h.Set("Content-Security-Policy", "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' blob: data:; connect-src 'self' ws: wss:; worker-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")
}

func serveAPK(w http.ResponseWriter, r *http.Request) {
	if !validAPK(apk) {
		http.Error(w, "APK verification failed", 500)
		return
	}
	w.Header().Set("Content-Type", "application/vnd.android.package-archive")
	w.Header().Set("Content-Disposition", `attachment; filename="iFruitCompanion.apk"`)
	http.ServeContent(w, r, "iFruitCompanion.apk", time.Time{}, bytes.NewReader(apk))
}

func page(w http.ResponseWriter, b []byte) {
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	w.Write(b)
}

// Never exchange a one-time code for credentials from a previous pairing.
// The check runs at setup boundaries only, outside the input and video paths.
func (s *relay) pairingCurrent() bool {
	if s.configPath == "" {
		return true
	}
	current, err := readCredentials(s.configPath)
	return err == nil && current == s.creds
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
	if r.Method == "POST" && (r.URL.Path == "/devices" || r.URL.Path == "/devices/revoke" || r.URL.Path == "/devices/rename") {
		s.deviceAdmin(w, r)
		return
	}
	if r.Method == "POST" && (r.URL.Path == "/gps-map" || r.URL.Path == "/gps-map/clear") {
		s.updateGPSMap(w, r)
		return
	}
	if r.Method == "POST" && r.URL.Path == "/camera-trace" {
		s.cameraReports.serve(w, r)
		return
	}
	if r.Method == "POST" && r.URL.Path == "/web-port" {
		s.changeWeb(w, r)
		return
	}
	if r.Method == "POST" && r.URL.Path == "/android-port" {
		s.changeMobile(w, r)
		return
	}
	if r.Method == "POST" && r.URL.Path == "/mdns" {
		s.changeMDNS(w, r)
		return
	}
	if r.Method == "POST" && r.URL.Path == "/usb" {
		s.changeUSB(w, r)
		return
	}
	if r.Method == "POST" && r.URL.Path == "/telemetry" {
		s.changeTelemetry(w, r)
		return
	}
	if r.Method == "GET" && r.URL.Path == "/iFruitCompanion.apk" {
		serveAPK(w, r)
		return
	}
	a, mobile := s.mobileSnapshot()
	b := s.webBinding()
	origin := s.effScheme() + "://" + b.host
	switch {
	case r.Method == "POST" && (r.URL.Path == "/qr" || r.URL.Path == "/secure-qr" || r.URL.Path == "/android-link") && !s.pairingCurrent():
		http.Error(w, "pairing unavailable, reopen setup", http.StatusServiceUnavailable)
	case r.Method == "POST" && r.URL.Path == "/interface" && s.choose != nil:
		if s.choose(r.URL.Query().Get("address")) != nil {
			http.Error(w, "invalid network", 400)
			return
		}
		w.WriteHeader(204)
	case r.Method == "GET" && r.URL.Path == "/interfaces":
		json.NewEncoder(w).Encode(s.availableIPs())
	case r.Method == "GET" && r.URL.Path == "/network":
		mode := s.tlsMode
		if mode == "" {
			mode = tlsModeHTTP
		}
		json.NewEncoder(w).Encode(map[string]any{
			"ips":       s.availableIPs(),
			"android":   mobile,
			"address":   b.address,
			"web":       s.webInfo(b),
			"mdns":      s.mdnsInfo(),
			"usb":       s.usbInfo(),
			"telemetry": s.telemetryInfo(),
			"scheme":    s.effScheme(),
			"tlsMode":   mode,
			"tsDomain":  s.tsDomain,
			"origin":    origin,
		})
	case r.Method == "POST" && r.URL.Path == "/tls" && s.chooseTLS != nil:
		if s.chooseTLS(r.URL.Query().Get("mode")) != nil {
			http.Error(w, "invalid TLS mode", 400)
			return
		}
		w.WriteHeader(204)
	case r.Method == "POST" && r.URL.Path == "/unpair" && s.unpair != nil:
		if err := s.unpair(); err != nil {
			http.Error(w, "unpair failed", 503)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		json.NewEncoder(w).Encode(map[string]any{"ok": true})
	case r.Method == "GET" && r.URL.Path == "/":
		setup := bytes.ReplaceAll(desktop, []byte("PUBLIC_ADDRESS"), []byte(b.host))
		address := "Unavailable. Open Android connection help."
		if mobile.Locked {
			address = "Unavailable. Check IFRUIT_ANDROID_PORT and restart the relay."
		}
		if a != nil {
			address = a.public
		} else {
			setup = bytes.ReplaceAll(setup, []byte(`id="secure"`), []byte(`id="secure" disabled`))
		}
		page(w, bytes.ReplaceAll(setup, []byte("ANDROID_ADDRESS"), []byte(address)))
	case r.Method == "POST" && r.URL.Path == "/android-link" && a != nil:
		link, ok := a.desktopLink(r.Header.Get("X-iFruit-Ticket"))
		if !ok {
			http.Error(w, "link no longer available", http.StatusConflict)
			return
		}
		w.Header().Set("Content-Type", "text/plain; charset=utf-8")
		io.WriteString(w, link)
	case r.Method == "POST" && r.URL.Path == "/secure-qr" && a != nil:
		link, id, err := a.issue("0")
		if err != nil {
			http.Error(w, "QR unavailable", 500)
			return
		}
		w.Header().Set("X-iFruit-Ticket", id)
		png, err := qrcode.Encode(link, qrcode.Medium, -8)
		if err != nil {
			http.Error(w, "QR unavailable", 500)
			return
		}
		w.Header().Set("Content-Type", "image/png")
		w.Write(png)
	case r.Method == "POST" && (r.URL.Path == "/qr" || r.URL.Path == "/install-qr"):
		if b.unavailable {
			http.Error(w, "Web port unavailable", 503)
			return
		}
		link := origin + "/setup"
		if r.URL.Path == "/qr" {
			code, id, err := b.qr.issue(time.Now(), lifetime)
			if err != nil {
				http.Error(w, "randomness unavailable", 500)
				return
			}
			w.Header().Set("X-iFruit-Ticket", id)
			link += "#" + code
		}
		png, err := qrcode.Encode(link, qrcode.Medium, -8)
		if err != nil {
			http.Error(w, "QR unavailable", 500)
			return
		}
		w.Header().Set("Content-Type", "image/png")
		w.Write(png)
	case r.Method == "GET" && r.URL.Path == "/state":
		ticket := b.qr
		if r.URL.Query().Get("android") == "1" {
			if a == nil {
				http.Error(w, "Android unavailable", http.StatusServiceUnavailable)
				return
			}
			ticket = &a.ticket
		}
		ticket.mu.Lock()
		id := r.Header.Get("X-iFruit-Ticket")
		replaced := id != "" && id != ticket.id
		paired, seconds := ticket.used, max(0, int(time.Until(ticket.expires).Seconds()))
		ticket.mu.Unlock()
		if replaced {
			paired, seconds = false, 0
		}
		json.NewEncoder(w).Encode(map[string]any{"paired": paired, "seconds": seconds, "replaced": replaced})
	default:
		http.NotFound(w, r)
	}
}

func companionRoute(method, path string) bool {
	switch path {
	case "/api/ws", "/api/status", "/api/handset", "/api/gps/tile", "/api/gps/icon", "/stream", "/api/mods", "/api/gallery", "/api/gallery/photo":
		return method == "GET"
	case "/api/unlock", "/api/lock", "/api/input", "/api/input/seq", "/api/resync", "/api/touch", "/api/look", "/api/camera", "/api/config", "/api/unpair", "/api/quick/messages":
		return method == "POST"
	}
	return false
}

func (s *relay) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	s.serveAt(s.webBinding(), w, r)
}

func (s *relay) serveAt(b *webBinding, w http.ResponseWriter, r *http.Request) {
	protect(w)
	if r.URL.IsAbs() || r.URL.RawPath != "" || !b.accepts(s.effScheme(), r.Host, r.Header.Get("Origin")) {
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
	case r.Method == "GET" && r.URL.Path == "/manifest.json":
		w.Header().Set("Content-Type", "application/manifest+json; charset=utf-8")
		w.Write(pwaManifest)
	case r.Method == "GET" && r.URL.Path == "/sw.js":
		w.Header().Set("Content-Type", "application/javascript; charset=utf-8")
		w.Header().Set("Service-Worker-Allowed", "/")
		w.Write(pwaSW)
	case r.Method == "GET" && r.URL.Path == "/icon.svg":
		w.Header().Set("Content-Type", "image/svg+xml; charset=utf-8")
		w.Write(iconSVG)
	case r.Method == "GET" && r.URL.Path == "/iFruitCompanion.apk":
		serveAPK(w, r)
	case r.Method == "POST" && r.URL.Path == "/pair":
		id := b.qr.consume(r.Header.Get("Authorization"), time.Now())
		if id == "" || !s.pairingCurrent() {
			b.qr.finish(id, false)
			http.Error(w, "invalid or expired pairing", 403)
			return
		}
		s.pairDevice(w, r, "browser", pairingPort(b), b.qr, id)
	case companionRoute(r.Method, r.URL.Path):
		if r.Header.Get("Upgrade") != "" && (r.URL.Path != "/api/ws" || !strings.EqualFold(r.Header.Get("Upgrade"), "websocket")) {
			http.Error(w, "invalid upgrade", 400)
			return
		}
		if auth := browserDeviceAuth(r); auth != "" {
			var detach func()
			r, _, detach = s.useDevice(r, "browser", auth)
			if detach == nil {
				http.Error(w, "invalid pairing", 403)
				return
			}
			defer detach()
			r.Header.Set("Authorization", "Bearer "+s.creds.Token+":"+s.creds.PIN)
			r.Header.Del("X-iFruit-Token")
			r.Header.Del("X-iFruit-Pin")
		}
		// Never let caller-supplied idempotency keys make a POST replayable.
		r.Header.Del("Idempotency-Key")
		r.Header.Del("X-Idempotency-Key")
		if r.URL.Path == "/stream" {
			if c, _ := r.Context().Value(clientKey{}).(*client); c != nil {
				defer func() {
					if f := c.flow.Swap(nil); f != nil {
						s.cameraReports.finish(f)
						f.report()
					}
				}()
			}
		}
		s.proxy.ServeHTTP(w, r)
	default:
		http.NotFound(w, r)
	}
}

// Both supported games confirm rotation only after replacing the saved
// credentials. A status object, an empty 200 or an error page proves nothing.
func checkUnpair(resp *http.Response) error {
	if resp.StatusCode != http.StatusOK {
		return errors.New("game did not confirm unpair")
	}
	const limit = 4096
	body, err := io.ReadAll(io.LimitReader(resp.Body, limit+1))
	_ = resp.Body.Close()
	var result map[string]json.RawMessage
	if err != nil || len(body) > limit || json.Unmarshal(body, &result) != nil ||
		string(result["ok"]) != "true" || string(result["unpaired"]) != "true" {
		return errors.New("invalid unpair reply")
	}
	// The public proxy still needs to forward the acknowledgement.
	resp.Body = io.NopCloser(bytes.NewReader(body))
	return nil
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
			p.Out.Header.Del(cameraPacingHeader)
			p.Out.Header.Del(cameraPackHeader)
			p.Out.Header.Del(cameraRecoveryHeader)
			p.Out.Header.Del(forwardVideoHeader)
			if p.In.URL.Path == "/stream" &&
				strings.TrimSpace(p.In.Header.Get("Accept")) == "application/octet-stream" &&
				strings.EqualFold(strings.TrimSpace(p.In.Header.Get(forwardVideoHeader)), videoModeAVC) {
				p.Out.Header.Set(forwardVideoHeader, videoModeAVC)
			}
			if wantsCameraRecovery(p.In) {
				p.Out = p.Out.WithContext(context.WithValue(p.Out.Context(), recoveryKey{}, true))
			}
			host := p.In.Host
			if host == "" {
				host = s.public
			}
			p.Out.URL.Scheme = "http"
			p.Out.URL.Host = host
			p.Out.Host = host
		},
		ModifyResponse: func(resp *http.Response) error {
			resp.Header.Del(cameraPacingHeader)
			resp.Header.Del(cameraPackHeader)
			// WebKit cannot fetch multipart responses as a readable byte stream.
			if resp.StatusCode == http.StatusOK && resp.Request.URL.Path == "/stream" && resp.Request.Header.Get("Accept") == "application/octet-stream" {
				resp.Header.Set("Content-Type", "application/octet-stream")
			}
			if resp.StatusCode == http.StatusOK && resp.Request.URL.Path == "/stream" && resp.Header.Get("X-iFruit-Framing") == "jpeg-v1" {
				// Limit bytes already queued in the kernel as well as pending JPEGs.
				camera := resp.Request.Header.Get("X-iFruit-Camera-Timing") == "1"
				var flow *cameraFlow
				if c, _ := resp.Request.Context().Value(clientKey{}).(*client); c != nil {
					if camera {
						flow = newCameraFlow()
						if flow != nil && flow.adaptive {
							flow.recovery, _ = resp.Request.Context().Value(recoveryKey{}).(bool)
						}
						if capture, ok := resp.Request.Context().Value(captureKey{}).(*captureStream); ok {
							if flow == nil {
								flow = &cameraFlow{started: time.Now()}
							}
							flow.capture = capture
						}
						flow.attachBudget(&s.cameraPool, c.secure)
						viewer, android := resp.Request.Context().Value(cameraPacingKey{}).(cameraRequest)
						policy := flow.attachGuard(c.secure, viewer.choice)
						if android && c.secure {
							resp.Header.Set(cameraPacingHeader, policy)
							if viewer.pack && viewer.dedicated && resp.ContentLength < 0 && os.Getenv("IFRUIT_CAMERA_PACK") == "1" {
								if flow == nil {
									flow = &cameraFlow{started: time.Now()}
								}
								flow.pack = true
								resp.Header.Set(cameraPackHeader, cameraPackVersion)
							}
							// Each JPEG already has a length. For a dedicated
							// response, ask net/http to delimit the body by
							// close and avoid flushing a separate chunk suffix.
							if viewer.dedicated && resp.ContentLength < 0 && os.Getenv("IFRUIT_CAMERA_CHUNKED") == "0" {
								resp.Header.Set("Transfer-Encoding", "identity")
							}
						}
						if flow != nil && flow.trace && c.secure {
							flow.decisions = new(decisionLog)
						}
						c.flow.Store(flow)
					}
					if tcp, ok := c.Conn.(*net.TCPConn); ok && flow.limitBuffer(c.secure) {
						_ = tcp.SetWriteBuffer(48 << 10)
					}
				}
				body := startStream(resp.Body, camera, flow)
				// Preserve exact byte framing for non-MIME consumers.
				body.preamble = resp.Request.Header.Get("Accept") == "multipart/x-mixed-replace" && resp.ContentLength < 0
				resp.Body = body
			} else if resp.StatusCode == http.StatusOK && resp.Request.URL.Path == "/stream" && resp.Header.Get("X-iFruit-Framing") == "ifv1" {
				reqHost := resp.Request.Host
				if reqHost == "" {
					reqHost = s.public
				}
				authHdr := resp.Request.Header.Get("Authorization")
				tokHdr := resp.Request.Header.Get("X-iFruit-Token")
				pinHdr := resp.Request.Header.Get("X-iFruit-Pin")
				requestIDR := func() {
					ctx, cancel := context.WithTimeout(context.Background(), 1500*time.Millisecond)
					defer cancel()
					req, err := http.NewRequestWithContext(ctx, http.MethodPost, "http://"+reqHost+"/api/resync?idr=1", nil)
					if err != nil {
						return
					}
					if authHdr != "" {
						req.Header.Set("Authorization", authHdr)
					} else {
						if tokHdr != "" {
							req.Header.Set("X-iFruit-Token", tokHdr)
						}
						if pinHdr != "" {
							req.Header.Set("X-iFruit-Pin", pinHdr)
						}
					}
					r, err := transport.RoundTrip(req)
					if err == nil && r != nil {
						_, _ = io.Copy(io.Discard, r.Body)
						_ = r.Body.Close()
					}
				}
				resp.Body = startIFV1Stream(resp.Body, requestIDR)
			}
			if resp.StatusCode == 200 && resp.Request.URL.Path == "/api/status" {
				s.paired()
			}
			if resp.Request.URL.Path == "/api/unpair" && resp.StatusCode >= 200 && resp.StatusCode < 300 {
				if err := checkUnpair(resp); err != nil {
					return err
				}
				s.webBinding().qr.invalidate()
				if s.onUnpair != nil {
					fn := s.onUnpair
					time.AfterFunc(150*time.Millisecond, fn)
				}
			}
			if resp.StatusCode >= 300 && resp.StatusCode < 400 {
				return errors.New("unexpected redirect")
			}
			return nil
		},
		ErrorHandler: func(w http.ResponseWriter, _ *http.Request, _ error) { http.Error(w, "game unavailable", 503) },
	}
}
