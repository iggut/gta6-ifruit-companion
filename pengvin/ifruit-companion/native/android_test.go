package main

import (
	"bytes"
	"context"
	"crypto/tls"
	"image"
	"image/jpeg"
	"io"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"testing"
)

func TestAndroidFrameBounds(t *testing.T) {
	for _, w := range []int{1, 510, 512, 513} {
		var b bytes.Buffer
		jpeg.Encode(&b, image.NewRGBA(image.Rect(0, 0, w, 1024)), nil)
		p, err := androidPixels(b.Bytes())
		if (err == nil) != (w == 512) || err == nil && len(p) != 512*1024*4 {
			t.Fatal(w)
		}
	}
	if _, err := androidPixels([]byte("bad")); err == nil {
		t.Fatal("bad jpeg accepted")
	}
}
func TestAndroidPairAndRoute(t *testing.T) {
	s := &relay{creds: credentials{"game-credential", "pin"}, public: "127.0.0.1:1234"}
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer game-credential:pin" {
			t.Error("upstream authorization")
		}
		if r.URL.Path == "/internal/android" {
			w.Write([]byte("0"))
			return
		}
		if r.URL.Path == "/internal/android/paired" {
			if r.Header.Get("X-iFruit-Share") != "42" {
				w.WriteHeader(409)
				return
			}
			w.WriteHeader(204)
			return
		}
		if r.URL.Path == "/internal/android/avc" {
			data, err := io.ReadAll(r.Body)
			if err != nil || string(data) != "encoded" {
				t.Error("changed AVC data")
			}
			w.WriteHeader(422)
			return
		}
		w.Header().Set("X-iFruit-AVC", "1")
		if r.URL.Path != "/internal/android/start" {
			t.Error(r.URL.Path)
		}
		w.WriteHeader(204)
	}))
	defer server.Close()
	s.connect("tcp4", server.Listener.Addr().String())
	cfg, err := ensureSelfSignedTLS(t.TempDir(), nil)
	if err != nil {
		t.Fatal(err)
	}
	a, err := newAndroid(s, "127.0.0.1:9768", cfg)
	if err != nil {
		t.Fatal(err)
	}
	link, _, err := a.issue("0")
	if err != nil {
		t.Fatal(err)
	}
	u, err := url.Parse(link)
	if err != nil || u.Query().Get("host") != "https://127.0.0.1:9768" || len(u.Query().Get("cert")) != 64 {
		t.Fatal("pin missing")
	}
	request := func(path, auth string, secure bool) int {
		var body io.Reader
		if path == "/api/share/avc" {
			body = strings.NewReader("encoded")
		}
		r := httptest.NewRequest("POST", path, body)
		r.Host = "127.0.0.1:9768"
		r.TLS = &tls.ConnectionState{}
		if !secure {
			r.TLS = nil
		}
		r.Header.Set("Authorization", auth)
		r.Header.Set("X-iFruit-Share", strings.Repeat("1", 32))
		w := httptest.NewRecorder()
		a.ServeHTTP(w, r)
		if w.Code == 204 && path == "/api/share/start" && w.Header().Get("X-iFruit-AVC") != "1" {
			t.Error("missing hardware negotiation")
		}
		return w.Code
	}
	code := "Pair " + u.Query().Get("code")
	if request("/pair", code, false) != 403 || request("/pair", code, true) != 200 || request("/pair", code, true) != 403 {
		t.Fatal("pair must be encrypted and single use")
	}
	if request("/api/share/start", "Bearer game-credential:pin", true) != 403 || request("/api/share/start", a.bearer(), true) != 204 {
		t.Fatal("bearer separation")
	}
	if request("/api/share/avc", a.bearer(), false) != 403 || request("/api/share/avc", "Bearer wrong", true) != 403 || request("/api/share/avc", a.bearer(), true) != 422 {
		t.Fatal("AVC authorization or JPEG fallback signal")
	}
	if request("/internal/android/start", a.bearer(), true) != 404 {
		t.Fatal("exposed private route")
	}
	if _, _, err = a.issue("41"); err != nil {
		t.Fatal(err)
	}
	if a.redeem(context.Background(), "Pair "+a.ticket.code) != "" {
		t.Fatal("expired QR accepted")
	}
	if _, _, err = a.issue("42"); err != nil {
		t.Fatal(err)
	}
	if a.redeem(context.Background(), "Pair "+a.ticket.code) == "" {
		t.Fatal("live tile QR refused")
	}
	if request("/api/share/frame", a.bearer(), false) != 403 {
		t.Fatal("cleartext frame accepted")
	}
}

func TestAndroidPortSelection(t *testing.T) {
	for _, tc := range []struct {
		base     int
		override string
		want     int
	}{
		{8768, "", 9768}, {64535, "", 65535}, {64536, "", 0},
		{8768, "53317", 53317}, {65535, "1024", 1024}, {8768, "65535", 65535},
		{8768, "1023", 0}, {8768, "8768", 0}, {8768, "65536", 0}, {8768, "0", 0},
		{8768, "-1", 0}, {8768, "12x34", 0}, {8768, " 9768", 0},
	} {
		got, err := androidPort(tc.base, tc.override)
		if got != tc.want || (err != nil) != (tc.want == 0) {
			t.Errorf("androidPort(%d, %q) = %d, %v, want %d", tc.base, tc.override, got, err, tc.want)
		}
	}
}
