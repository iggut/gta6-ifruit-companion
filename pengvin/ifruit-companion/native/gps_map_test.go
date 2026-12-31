// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"crypto/tls"
	"image"
	"image/jpeg"
	"math/rand"
	"net/http"
	"net/http/httptest"
	"os"
	"strconv"
	"testing"
)

func gpsFixture(t *testing.T, width, height int, gray byte) []byte {
	t.Helper()
	im := image.NewGray(image.Rect(0, 0, width, height))
	for i := range im.Pix {
		im.Pix[i] = gray
	}
	var out bytes.Buffer
	if err := jpeg.Encode(&out, im, nil); err != nil {
		t.Fatal(err)
	}
	return out.Bytes()
}

func gpsUpload(s *relay, data []byte) *http.Request {
	r := httptest.NewRequest("POST", "/gps-map", bytes.NewReader(data))
	r.Host = s.local
	r.Header.Set("Origin", "http://"+s.local)
	r.Header.Set("X-iFruit-Setup", "1")
	r.Header.Set("Content-Type", "image/jpeg")
	return r
}

func gpsGet(s *relay, auth string) *http.Request {
	r := httptest.NewRequest("GET", "/api/gps/background", nil)
	r.Host, r.TLS = s.mobile.active.public, &tls.ConnectionState{}
	r.Header.Set("Authorization", auth)
	return r
}

func gpsCheck(t *testing.T, handler http.HandlerFunc, r *http.Request, want int) *httptest.ResponseRecorder {
	t.Helper()
	w := httptest.NewRecorder()
	handler(w, r)
	if w.Code != want {
		t.Fatalf("%s %s: got %d, want %d", r.Method, r.URL.Path, w.Code, want)
	}
	return w
}

func TestGPSMapLifecycle(t *testing.T) {
	path := deviceConfig(t)
	s := deviceRelay(t, path, "127.0.0.1:1")
	a := s.mobile.active
	d := pairFixture(t, s, true, "test")
	gpsCheck(t, a.ServeHTTP, gpsGet(s, d.auth()), 404)
	sample := append(gpsFixture(t, 640, 640, 50), []byte("remove this metadata")...)
	gpsCheck(t, s.admin, gpsUpload(s, sample), 204)
	check := func(side int, gray byte) {
		t.Helper()
		w := gpsCheck(t, a.ServeHTTP, gpsGet(s, d.auth()), 200)
		data := w.Body.Bytes()
		if w.Header().Get("Content-Type") != "image/jpeg" || w.Header().Get("Cache-Control") != "no-store" ||
			w.Header().Get("Content-Length") != strconv.Itoa(len(data)) || len(data) > 2<<20 || bytes.Contains(data, []byte("metadata")) {
			t.Fatal("expected bounded raw JPEG, without metadata or caching")
		}
		im, err := jpeg.Decode(bytes.NewReader(data))
		if err != nil || im.Bounds() != image.Rect(0, 0, side, side) {
			t.Fatal("wrong JPEG size")
		}
		red, _, _, _ := im.At(side/2, side/2).RGBA()
		if delta := int(red>>8) - int(gray); delta < -2 || delta > 2 {
			t.Fatal("wrong image")
		}
	}
	check(640, 50)
	// A second relay with the same configuration must have no image.
	fresh := deviceRelay(t, path, "127.0.0.1:1")
	gpsCheck(t, fresh.mobile.active.ServeHTTP, gpsGet(fresh, d.auth()), 404)
	gpsCheck(t, s.admin, gpsUpload(s, gpsFixture(t, 2048, 2048, 200)), 204)
	check(2048, 200)
	for _, bad := range [][]byte{nil, []byte("invalid"), gpsFixture(t, 32, 16, 5), gpsFixture(t, 2049, 2049, 5), sample[:len(sample)/2]} {
		gpsCheck(t, s.admin, gpsUpload(s, bad), 400)
	}
	r := gpsUpload(s, sample)
	r.Header.Set("Content-Type", "image/png")
	gpsCheck(t, s.admin, r, 415)
	big := gpsUpload(s, append(sample, make([]byte, 2<<20)...))
	gpsCheck(t, s.admin, big, 413)
	check(2048, 200)
	if desktopDevice(s, "/gps-map/clear", "").Code != 204 {
		t.Fatal("clear failed")
	}
	gpsCheck(t, a.ServeHTTP, gpsGet(s, d.auth()), 404)
}

func TestGPSMapAccess(t *testing.T) {
	path := deviceConfig(t)
	s := deviceRelay(t, path, "127.0.0.1:1")
	a := s.mobile.active
	first, second := pairFixture(t, s, true, "one"), pairFixture(t, s, true, "two")
	web := pairFixture(t, s, false, "web")
	sample := gpsFixture(t, 320, 320, 78)
	for _, path := range []string{"/gps-map", "/gps-map/clear"} {
		for _, header := range []string{"Origin", "X-iFruit-Setup"} {
			r := gpsUpload(s, sample)
			r.URL.Path = path
			r.Header.Del(header)
			gpsCheck(t, s.admin, r, 403)
		}
		r := gpsUpload(s, sample)
		r.Host, r.URL.Path = s.public, path
		gpsCheck(t, s.admin, r, 403)
		r.Header.Del("Origin")
		gpsCheck(t, s.ServeHTTP, r, 404)
	}
	gpsCheck(t, s.admin, gpsUpload(s, sample), 204)
	for _, path := range []string{"/gps-map", "/api/gps/background"} {
		r := gpsGet(s, first.auth())
		r.URL.Path, r.Host = path, s.public
		gpsCheck(t, s.ServeHTTP, r, 404)
		r.Host = s.local
		gpsCheck(t, s.admin, r, 404)
	}
	gpsCheck(t, a.ServeHTTP, gpsGet(s, ""), 403)
	gpsCheck(t, a.ServeHTTP, gpsGet(s, web.auth()), 403)
	r := gpsGet(s, first.auth())
	r.TLS = nil
	gpsCheck(t, a.ServeHTTP, r, 403)
	r = gpsGet(s, first.auth())
	r.Header.Set("Origin", "http://"+s.public)
	gpsCheck(t, a.ServeHTTP, r, 403)
	gpsCheck(t, a.ServeHTTP, gpsGet(s, first.auth()), 200)
	if desktopDevice(s, "/devices/revoke?id="+first.ID, "").Code != 200 {
		t.Fatal("revoke failed")
	}
	gpsCheck(t, a.ServeHTTP, gpsGet(s, first.auth()), 403)
	gpsCheck(t, a.ServeHTTP, gpsGet(s, second.auth()), 200)
	gpsCheck(t, a.ServeHTTP, gpsGet(s, a.bearer()), 200)
	if err := os.WriteFile(path, []byte(`{"token":"rotated-token-1234","pin":"5678"}`), 0600); err != nil {
		t.Fatal(err)
	}
	gpsCheck(t, a.ServeHTTP, gpsGet(s, second.auth()), 403)
	gpsCheck(t, a.ServeHTTP, gpsGet(s, a.bearer()), 403)
	gpsCheck(t, s.admin, gpsUpload(s, sample), 503)
}

// A large, detailed crop may fit on upload but grow past the limit if encoded
// at a higher quality. Generate noise to exercise this without any map assets.
func TestGPSMapDetailedCrop(t *testing.T) {
	s := deviceRelay(t, deviceConfig(t), "127.0.0.1:1")
	img := image.NewGray(image.Rect(0, 0, 2048, 2048))
	rng := rand.New(rand.NewSource(1))
	rng.Read(img.Pix)
	var in bytes.Buffer
	if err := jpeg.Encode(&in, img, &jpeg.Options{Quality: 45}); err != nil || in.Len() > 2<<20 {
		t.Fatalf("invalid generated fixture: %v, %d", err, in.Len())
	}
	gpsCheck(t, s.admin, gpsUpload(s, in.Bytes()), 204)
	a := s.mobile.active
	w := gpsCheck(t, a.ServeHTTP, gpsGet(s, a.bearer()), 200)
	cfg, err := jpeg.DecodeConfig(bytes.NewReader(w.Body.Bytes()))
	if err != nil || cfg.Width != 2048 || cfg.Height != 2048 || w.Body.Len() > 2<<20 {
		t.Fatal("approved large image is missing or too large")
	}
}
