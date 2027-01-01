package main

import (
	"bytes"
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"crypto/subtle"
	"crypto/tls"
	"crypto/x509"
	"encoding/hex"
	"errors"
	"image"
	"image/draw"
	"image/jpeg"
	"io"
	"net"
	"net/http"
	"net/url"
	"strconv"
	"sync"
	"sync/atomic"
	"time"

	"github.com/skip2/go-qrcode"
)

// The Android listener is pinned and has its own credentials. A previously
// paired HTTP browser can neither redeem a tile QR nor upload a screen.
type androidRelay struct {
	copies              cameraCopies
	videoContext        context.Context
	videoMu             sync.Mutex
	share               atomic.Pointer[screenShare]
	udp                 *packetVideo
	parent              *relay
	public, cert, pubFP string
	creds               credentials
	ticket              ticket
	mu                  sync.Mutex
	generation          string
	decoder             chan struct{}
	videoClock          freshness
}

// Only videoMu publishes or replaces a share. Stop and device revocation
// must be able to interrupt a game write while that write holds videoMu.
// A pipelined HTTP/1.1 upload can keep its request context alive even after
// the phone has closed the upload socket.
type screenShare struct {
	owner, id string
	ctx       context.Context
	cancel    context.CancelFunc
}

// Tie the game request to both the transport and this specific share.
// Queued TCP and UDP frames must not outlive a stop or a replacement.
func (s *screenShare) upload(ctx context.Context) (context.Context, func()) {
	if s.ctx.Err() != nil {
		return s.ctx, func() {}
	}
	upload, cancel := context.WithCancel(ctx)
	unregister := context.AfterFunc(s.ctx, cancel)
	return upload, func() { unregister(); cancel() }
}

func newAndroid(s *relay, addr string, cfg *tls.Config) (*androidRelay, error) {
	leaf := cfg.Certificates[0]
	key, err := x509.MarshalPKCS8PrivateKey(leaf.PrivateKey)
	if err != nil {
		return nil, err
	}
	mac := hmac.New(sha256.New, key)
	mac.Write([]byte("ifruit-android-v1\x00" + s.creds.Token + "\x00" + s.creds.PIN))
	secret := mac.Sum(nil)
	digest := sha256.Sum256(leaf.Certificate[0])
	pubFP := ""
	if parsed, err := x509.ParseCertificate(leaf.Certificate[0]); err == nil {
		pubFP = certSPKIFingerprint(parsed)
	}
	return &androidRelay{
		parent: s, public: addr, cert: hex.EncodeToString(digest[:]), pubFP: pubFP,
		creds:   credentials{hex.EncodeToString(secret[:24]), hex.EncodeToString(secret[24:])},
		decoder: make(chan struct{}, 1),
	}, nil
}

func (a *androidRelay) bearer() string { return "Bearer " + a.creds.Token + ":" + a.creds.PIN }

func (a *androidRelay) issue(generation string) (link, id string, err error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	code, id, err := a.ticket.issue(time.Now(), time.Minute)
	if err != nil {
		return "", "", err
	}
	a.generation = generation
	return a.pairLink(code), id, nil
}

// Reveal only the pending desktop QR. A second tab or the in-game tile
// can replace it between the last status poll and an explicit reveal.
func (a *androidRelay) desktopLink(id string) (string, bool) {
	a.mu.Lock()
	defer a.mu.Unlock()
	t := &a.ticket
	t.mu.Lock()
	defer t.mu.Unlock()
	if a.generation != "0" || id == "" || id != t.id || t.code == "" || !time.Now().Before(t.expires) {
		return "", false
	}
	return a.pairLink(t.code), true
}

func (a *androidRelay) pairLink(code string) string {
	q := url.Values{"host": {"https://" + a.public}, "cert": {a.cert}, "code": {code}}
	return "ifruit://pair?" + q.Encode()
}

func (a *androidRelay) redeem(ctx context.Context, auth string) string {
	a.mu.Lock()
	defer a.mu.Unlock()
	id := a.ticket.consume(auth, time.Now())
	if id == "" || !a.parent.pairingCurrent() {
		a.ticket.finish(id, false)
		return ""
	}
	// Closing the tile, starting a share or rotating the QR revokes the offer.
	if a.generation != "0" {
		resp, err := a.game(ctx, "POST", "/paired", a.generation, nil)
		if err == nil {
			defer resp.Body.Close()
		}
		if err != nil || resp.StatusCode != http.StatusNoContent {
			a.ticket.finish(id, false)
			return ""
		}
	}
	return id
}

func (a *androidRelay) game(ctx context.Context, method, path, id string, pixels []byte) (*http.Response, error) {
	req, err := http.NewRequestWithContext(ctx, method, "http://game/internal/android"+path, bytes.NewReader(pixels))
	if err != nil {
		return nil, err
	}
	req.Header.Set("Authorization", "Bearer "+a.parent.creds.Token+":"+a.parent.creds.PIN)
	req.Header.Set("X-iFruit-Share", id)
	return a.parent.proxy.Transport.RoundTrip(req)
}

func (a *androidRelay) pending(ctx context.Context) string {
	resp, err := a.game(ctx, "GET", "", "", nil)
	if err != nil {
		return ""
	}
	defer resp.Body.Close()
	if resp.StatusCode != 200 {
		return ""
	}
	data, err := io.ReadAll(io.LimitReader(resp.Body, 21))
	if err != nil {
		return ""
	}
	if _, err = strconv.ParseUint(string(data), 10, 64); err != nil {
		return ""
	}
	return string(data)
}

func (a *androidRelay) poll(ctx context.Context) {
	ticker := time.NewTicker(750 * time.Millisecond)
	defer ticker.Stop()
	last := ""
	for {
		select {
		case <-ctx.Done():
			return
		case <-ticker.C:
			id := a.pending(ctx)
			if id == "" || id == "0" || id == last || !a.parent.pairingCurrent() {
				continue
			}
			link, _, err := a.issue(id)
			if err != nil {
				continue
			}
			code, err := qrcode.New(link, qrcode.Medium)
			if err != nil {
				continue
			}
			// Include the QR quiet zone and let the game overlay it on the setup card.
			gray := image.NewGray(image.Rect(0, 0, 432, 432))
			draw.Draw(gray, gray.Bounds(), code.Image(432), image.Point{}, draw.Src)
			resp, err := a.game(ctx, "POST", "/qr", id, gray.Pix)
			if err == nil {
				resp.Body.Close()
				if resp.StatusCode == 204 {
					last = id
				}
			}
		}
	}
}

func androidPixels(data []byte) ([]byte, error) {
	c, err := jpeg.DecodeConfig(bytes.NewReader(data))
	if err != nil || c.Width != 512 || c.Height != 1024 {
		return nil, errors.New("expected 512x1024 JPEG")
	}
	src, err := jpeg.Decode(bytes.NewReader(data))
	if err != nil {
		return nil, err
	}
	out := image.NewRGBA(src.Bounds())
	draw.Draw(out, out.Bounds(), src, image.Point{}, draw.Src)
	return out.Pix, nil
}

func (a *androidRelay) allowedHost(host string) bool {
	if host == a.public {
		return true
	}
	if a.parent == nil || !a.parent.usbActive() {
		return false
	}
	_, port, err := net.SplitHostPort(a.public)
	return err == nil && port != "" && host == net.JoinHostPort("127.0.0.1", port)
}

func (a *androidRelay) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	protect(w)
	if r.TLS == nil || !a.allowedHost(r.Host) || r.Header.Get("Origin") != "" || r.URL.RawPath != "" || r.URL.IsAbs() || len(r.TransferEncoding) != 0 {
		http.Error(w, "invalid transport", 403)
		return
	}
	if r.Method == "POST" && r.URL.Path == "/pair" {
		id := a.redeem(r.Context(), r.Header.Get("Authorization"))
		if id == "" {
			http.Error(w, "invalid pairing", 403)
			return
		}
		_, p, _ := net.SplitHostPort(a.public)
		port, _ := strconv.Atoi(p)
		a.parent.pairDevice(w, r, "android", port, &a.ticket, id)
		return
	}
	owner := ""
	auth := r.Header.Get("Authorization")
	if subtle.ConstantTimeCompare([]byte(auth), []byte(a.bearer())) != 1 {
		var detach func()
		r, owner, detach = a.parent.useDevice(r, "android", auth)
		if detach == nil {
			http.Error(w, "invalid pairing", 403)
			return
		}
		defer detach()
	}
	if r.Method == "GET" && r.URL.Path == "/api/gps/background" {
		a.parent.sendGPSMap(w, r)
		return
	}
	if r.Method == "POST" && (r.URL.Path == "/api/clip/start" || r.URL.Path == "/api/clip/finish" || r.URL.Path == "/api/clip/cancel") {
		if !a.parent.pairingCurrent() {
			w.WriteHeader(403)
			return
		}
		a.copies.serve(w, r)
		return
	}
	if r.Method == "GET" && r.URL.Path == "/stream" && r.Header.Get("X-iFruit-Camera-Timing") == "1" {
		choice := ""
		if values := r.Header.Values(cameraPacingHeader); len(values) == 1 {
			choice = values[0]
		}
		// ReverseProxy clears Close on its upstream request. Remember the
		// paired Android viewer's dedicated HTTP/1.1 connection here.
		dedicated := r.Close && r.ProtoMajor == 1 && r.ProtoMinor == 1 &&
			r.Header.Get("Accept") == "multipart/x-mixed-replace"
		r = r.WithContext(context.WithValue(r.Context(), cameraPacingKey{}, cameraRequest{
			choice: choice, dedicated: dedicated,
			pack: len(r.Header.Values(cameraPackHeader)) == 1 && r.Header.Get(cameraPackHeader) == cameraPackVersion,
		}))
		var detach func()
		r, detach = a.copies.subscribe(r)
		defer detach()
	}
	if companionRoute(r.Method, r.URL.Path) {
		// Reuse normal allowlisting, stream framing, WS handling and unpair.
		b := a.parent.webBinding()
		r.Host = b.address
		r.Header.Set("Authorization", "Bearer "+a.parent.creds.Token+":"+a.parent.creds.PIN)
		a.parent.serveAt(b, w, r)
		return
	}
	video := r.URL.Path == "/api/share/avc"
	if r.Method != "POST" || (!video && r.URL.Path != "/api/share/start" && r.URL.Path != "/api/share/frame" && r.URL.Path != "/api/share/stop") {
		http.NotFound(w, r)
		return
	}
	id := r.Header.Get("X-iFruit-Share")
	if _, err := hex.DecodeString(id); len(id) != 32 || err != nil || r.URL.RawQuery != "" {
		http.Error(w, "invalid session", 400)
		return
	}
	if r.ContentLength > 512<<10 || (r.ContentLength != 0 && !video && r.URL.Path != "/api/share/frame") {
		http.Error(w, "invalid length", 413)
		return
	}
	offer := r.URL.Path == "/api/share/frame" && r.ContentLength == 0 && r.Header.Get(datagramHeader) == "1"
	var pixels []byte
	if r.ContentLength != 0 {
		select {
		case a.decoder <- struct{}{}:
			defer func() { <-a.decoder }()
		default:
			w.WriteHeader(429)
			return
		}
		data, err := io.ReadAll(http.MaxBytesReader(w, r.Body, 512<<10))
		if err != nil {
			w.WriteHeader(400)
			return
		}
		if video {
			pixels = data // Annex B goes directly to the per-session decoder in the game plugin.
		} else {
			pixels, err = androidPixels(data)
			if err != nil {
				w.WriteHeader(400)
				return
			}
		}
	}
	start, stop := r.URL.Path == "/api/share/start", r.URL.Path == "/api/share/stop"
	if stop && r.Context().Err() == nil {
		if share := a.share.Load(); share != nil && share.id == id && share.owner == owner {
			share.cancel()
		}
	}
	a.videoMu.Lock()
	defer a.videoMu.Unlock()
	share := a.share.Load()
	if r.Context().Err() != nil || (share != nil && share.id == id && owner != share.owner) {
		w.WriteHeader(http.StatusForbidden)
		return
	}
	if !start && (share == nil || share.id != id || (!stop && share.ctx.Err() != nil)) {
		w.WriteHeader(http.StatusConflict)
		return
	}
	if a.udp != nil && a.udp.id == id && (offer || len(pixels) != 0 || stop) {
		a.closeVideo()
	}
	if video {
		switch a.videoClock.accept(id, r.Header.Get("X-iFruit-Frame-Ms"), pixels, time.Now()) {
		case requestRefresh:
			// The entire body has been consumed. Preserve the TLS stream
			// without forwarding expired or dependent frames to the game.
			w.Header().Set("X-iFruit-Sync", "1")
			w.WriteHeader(http.StatusNoContent)
			return
		case endStream:
			w.WriteHeader(http.StatusConflict)
			return
		}
	}
	ctx := r.Context()
	if !start && !stop {
		var done func()
		ctx, done = share.upload(ctx)
		defer done()
	}
	resp, err := a.game(ctx, "POST", r.URL.Path[len("/api/share"):], id, pixels)
	if err != nil {
		w.WriteHeader(503)
		return
	}
	defer resp.Body.Close()
	if resp.StatusCode == http.StatusNoContent && (start || stop) {
		if share != nil {
			share.cancel()
		}
		a.closeVideo()
		if start {
			lifetime, cancel := context.WithCancel(context.Background())
			a.share.Store(&screenShare{owner: owner, id: id, ctx: lifetime, cancel: cancel})
		} else {
			a.share.Store(nil)
		}
	}
	if start && resp.Header.Get("X-iFruit-AVC") == "1" {
		if resp.StatusCode == http.StatusNoContent {
			a.videoClock.begin(id, r.Header.Get("X-iFruit-Frame-Ms"), time.Now())
		}
		w.Header().Set("X-iFruit-AVC", "1")
	}
	if offer && resp.StatusCode == http.StatusNoContent {
		if key := a.offerVideo(r, id); key != "" {
			w.Header().Set(datagramHeader, key)
		}
	}
	w.WriteHeader(resp.StatusCode)
}

// Keep the web and desktop listeners independent of the Android HTTPS and
// video port. An invalid override must not silently open a different port.
func androidPort(base int, override string) (int, error) {
	if override == "" {
		if base < 1 || base > 64535 {
			return 0, errors.New("Android port outside range")
		}
		return base + 1000, nil
	}
	port, err := strconv.ParseUint(override, 10, 16)
	if err != nil || port < 1024 || int(port) == base {
		return 0, errors.New("IFRUIT_ANDROID_PORT must be 1024–65535 and different from the web port")
	}
	return int(port), nil
}
