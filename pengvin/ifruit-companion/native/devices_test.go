// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bufio"
	"bytes"
	"context"
	"crypto/tls"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

type deviceReply struct {
	credentials
	ID string `json:"deviceID"`
}

func (d deviceReply) auth() string { return "Bearer " + d.Token + ":" + d.PIN }

func pairFixture(t *testing.T, s *relay, mobile bool, name string) deviceReply {
	t.Helper()
	a := s.mobile.active
	var code string
	var err error
	if mobile {
		_, _, err = a.issue("0")
		code = a.ticket.code
	} else {
		code, _, err = s.webBinding().qr.issue(time.Now(), lifetime)
	}
	if err != nil {
		t.Fatal(err)
	}
	r := httptest.NewRequest("POST", "/pair", nil)
	r.Header.Set("Authorization", "Pair "+code)
	r.Header.Set("X-iFruit-Device", name)
	w := httptest.NewRecorder()
	if mobile {
		r.Host, r.TLS = a.public, &tls.ConnectionState{}
		a.ServeHTTP(w, r)
	} else {
		r.Host = s.public
		s.ServeHTTP(w, r)
	}
	var d deviceReply
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &d) != nil || d.Token == "" || d.PIN == "" {
		t.Fatalf("pair got %d or no credentials", w.Code)
	}
	return d
}

func desktopDevice(s *relay, path, body string) *httptest.ResponseRecorder {
	r := httptest.NewRequest("POST", path, strings.NewReader(body))
	r.Host = s.local
	r.Header.Set("Origin", "http://"+s.local)
	r.Header.Set("X-iFruit-Setup", "1")
	w := httptest.NewRecorder()
	s.admin(w, r)
	return w
}

func deviceRelay(t *testing.T, path string, endpoint string) *relay {
	t.Helper()
	creds, err := readCredentials(path)
	if err != nil {
		t.Fatal(err)
	}
	s := &relay{configPath: path, creds: creds, local: "127.0.0.1:18767", public: "127.0.0.1:8768", port: 8768}
	s.mobile.active = &androidRelay{parent: s, public: "127.0.0.1:9768", creds: credentials{"legacy-android", "legacy-pin"}}
	s.connect("tcp4", endpoint)
	return s
}

func deviceConfig(t *testing.T) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "game.json")
	if err := os.WriteFile(path, []byte(`{"token":"fixture-token-1234","pin":"1234"}`), 0600); err != nil {
		t.Fatal(err)
	}
	return path
}

func TestPairingsAreIndependentAcrossRestarts(t *testing.T) {
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer fixture-token-1234:1234" || r.URL.Query().Has("t") || r.URL.Query().Has("pin") {
			t.Error("unexpected upstream credential")
			w.WriteHeader(401)
			return
		}
		w.WriteHeader(200)
	}))
	defer game.Close()
	path := deviceConfig(t)
	s := deviceRelay(t, path, game.Listener.Addr().String())
	a := pairFixture(t, s, true, "Fold")
	b := pairFixture(t, s, true, "Fold")
	c := pairFixture(t, s, false, "")
	if a.auth() == b.auth() || a.auth() == s.mobile.active.bearer() || c.credentials == s.creds || a.ID == b.ID || len(c.ID) != 24 {
		t.Fatal("each pairing needs its own credentials and a public ID")
	}
	verify := func(d deviceReply, mode string, want int) {
		t.Helper()
		r := httptest.NewRequest("GET", "/api/status", nil)
		r.Host = s.public
		w := httptest.NewRecorder()
		if mode == "query" {
			r.URL.RawQuery = "t=" + url.QueryEscape(d.Token) + "&pin=" + url.QueryEscape(d.PIN)
		} else {
			r.Header.Set("Authorization", d.auth())
		}
		if mode == "android" {
			r.Host = s.mobile.active.public
			r.TLS = &tls.ConnectionState{}
			s.mobile.active.ServeHTTP(w, r)
		} else {
			s.ServeHTTP(w, r)
		}
		if w.Code != want {
			t.Fatalf("%s got %d, want %d", mode, w.Code, want)
		}
	}
	verify(a, "android", 200)
	verify(b, "android", 200)
	verify(c, "browser", 200)
	verify(c, "query", 200)
	verify(c, "android", 403)
	verify(a, "browser", 403)
	verify(deviceReply{s.creds, ""}, "browser", 200)
	verify(deviceReply{s.mobile.active.creds, ""}, "android", 200)
	rename := desktopDevice(s, "/devices/rename?id="+b.ID, "Second phone")
	if rename.Code != 200 {
		t.Fatal("rename failed", rename.Code)
	}
	s = deviceRelay(t, path, game.Listener.Addr().String())
	list := desktopDevice(s, "/devices", "")
	var items struct {
		Devices []struct {
			ID, Kind, Name string
			PairedAt       int64
		}
	}
	if list.Code != 200 || json.Unmarshal(list.Body.Bytes(), &items) != nil || len(items.Devices) != 3 {
		t.Fatal("missing persisted devices")
	}
	names := map[string]string{a.ID: "Fold", b.ID: "Second phone", c.ID: "Browser"}
	for _, item := range items.Devices {
		if names[item.ID] != item.Name || item.PairedAt <= 0 || (item.Kind == "android") != (item.ID != c.ID) {
			t.Fatal("bad device metadata")
		}
		delete(names, item.ID)
	}
	if len(names) > 0 {
		t.Fatal("missing device")
	}
	data, err := os.ReadFile(path + ".devices.json")
	if err != nil {
		t.Fatal(err)
	}
	for _, d := range []deviceReply{a, b, c} {
		if bytes.Contains(data, []byte(d.Token)) || bytes.Contains(data, []byte(d.PIN)) || strings.Contains(list.Body.String(), d.Token) || strings.Contains(list.Body.String(), d.PIN) {
			t.Fatal("stored or disclosed pairing secrets")
		}
	}
	revoke := desktopDevice(s, "/devices/revoke?id="+a.ID, "")
	var result struct{ OK, Revoked bool }
	if revoke.Code != 200 || json.Unmarshal(revoke.Body.Bytes(), &result) != nil || !result.OK || !result.Revoked {
		t.Fatal("missing confirmation")
	}
	if desktopDevice(s, "/devices/revoke?id="+a.ID, "").Code != 404 {
		t.Fatal("repeated revoke confirmed a stale action")
	}
	verify(a, "android", 403)
	verify(b, "android", 200)
	if desktopDevice(s, "/devices/revoke?id="+c.ID, "").Code != 200 {
		t.Fatal("browser revocation failed")
	}
	s = deviceRelay(t, path, game.Listener.Addr().String())
	verify(a, "android", 403)
	verify(b, "android", 200)
	verify(c, "query", 403)
	verify(c, "browser", 403)
	// Selective removal leaves older manual pairings usable until Unpair all.
	verify(deviceReply{s.creds, ""}, "browser", 200)
	verify(deviceReply{s.mobile.active.creds, ""}, "android", 200)
	if err := os.WriteFile(path, []byte(`{"token":"rotated-token-1234","pin":"5678"}`), 0600); err != nil {
		t.Fatal(err)
	}
	s = deviceRelay(t, path, game.Listener.Addr().String())
	verify(b, "android", 403)
	list = desktopDevice(s, "/devices", "")
	if list.Code != 200 || json.Unmarshal(list.Body.Bytes(), &items) != nil || len(items.Devices) != 0 {
		t.Fatal("old devices still listed after unpair all")
	}
}

func TestDevicesLoopbackOnly(t *testing.T) {
	s := deviceRelay(t, deviceConfig(t), "127.0.0.1:1")
	for _, path := range []string{"/devices", "/devices/revoke?id=abc", "/devices/rename?id=abc"} {
		r := httptest.NewRequest("POST", path, nil)
		r.Host = s.public
		w := httptest.NewRecorder()
		s.ServeHTTP(w, r)
		if w.Code != 404 {
			t.Fatal("public device handler")
		}
		r.Host = s.local
		w = httptest.NewRecorder()
		s.admin(w, r)
		if w.Code != 403 {
			t.Fatal("missing desktop authorization")
		}
		r.Header.Set("X-iFruit-Setup", "1")
		r.Header.Set("Origin", "http://invalid.test")
		w = httptest.NewRecorder()
		s.admin(w, r)
		if w.Code != 403 {
			t.Fatal("foreign device management")
		}
	}
}

func TestDeviceRevokeStopsOnlySelectedSocket(t *testing.T) {
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer fixture-token-1234:1234" {
			w.WriteHeader(401)
			return
		}
		c, _, err := w.(http.Hijacker).Hijack()
		if err != nil {
			t.Error(err)
			return
		}
		defer c.Close()
		io.WriteString(c, "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n")
		io.Copy(c, c)
	}))
	defer game.Close()
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	s := deviceRelay(t, deviceConfig(t), game.Listener.Addr().String())
	s.public = ln.Addr().String()
	go serve(ln, s)
	connect := func(d deviceReply) net.Conn {
		t.Helper()
		c, err := net.DialTimeout("tcp4", s.public, 2*time.Second)
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { c.Close() })
		c.SetDeadline(time.Now().Add(3 * time.Second))
		fmt.Fprintf(c, "GET /api/ws?t=%s&pin=%s HTTP/1.1\r\nHost: %s\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n", url.QueryEscape(d.Token), url.QueryEscape(d.PIN), s.public)
		resp, err := http.ReadResponse(bufio.NewReader(c), nil)
		if err != nil || resp.StatusCode != 101 {
			t.Fatal("device websocket handshake failed", err)
		}
		return c
	}
	d := pairFixture(t, s, false, "")
	first := connect(d)
	second := connect(pairFixture(t, s, false, ""))
	if desktopDevice(s, "/devices/revoke?id="+d.ID, "").Code != 200 {
		t.Fatal("revoke failed")
	}
	msg := []byte("ping")
	if _, err := first.Read(msg); err != io.EOF {
		t.Fatal("selected websocket not closed", err)
	}
	if _, err := second.Write(msg); err != nil {
		t.Fatal(err)
	}
	if _, err := io.ReadFull(second, msg); err != nil || string(msg) != "ping" {
		t.Fatal("unrelated websocket interrupted", err)
	}
}

func TestDeviceRevocationStopsOnlyOwnedShare(t *testing.T) {
	stopped := make(chan string, 1)
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/internal/android/stop" {
			stopped <- r.Header.Get("X-iFruit-Share")
		}
		w.Header().Set("X-iFruit-AVC", "1")
		w.WriteHeader(204)
	}))
	defer game.Close()
	s := deviceRelay(t, deviceConfig(t), game.Listener.Addr().String())
	a := s.mobile.active
	a.public = "127.0.0.1:0"
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	a.videoContext = ctx
	first := pairFixture(t, s, true, "one")
	second := pairFixture(t, s, true, "two")
	id := strings.Repeat("c", 32)
	share := func(d deviceReply, path string, want int) {
		t.Helper()
		r := httptest.NewRequest("POST", "/api/share/"+path, nil)
		r.Host = a.public
		r.TLS = &tls.ConnectionState{}
		r.Header.Set("Authorization", d.auth())
		r.Header.Set("X-iFruit-Share", id)
		r.Header.Set(datagramHeader, "1")
		r.RemoteAddr = "127.0.0.1:12345"
		w := httptest.NewRecorder()
		a.ServeHTTP(w, r)
		if w.Code != want {
			t.Fatalf("share %s got %d want %d", path, w.Code, want)
		}
	}
	share(first, "start", 204)
	share(first, "frame", 204)
	share(second, "stop", 403)
	isLive := func() bool { a.videoMu.Lock(); defer a.videoMu.Unlock(); return a.udp != nil }
	if desktopDevice(s, "/devices/revoke?id="+second.ID, "").Code != 200 || !isLive() {
		t.Fatal("other device stopped video")
	}
	if desktopDevice(s, "/devices/revoke?id="+first.ID, "").Code != 200 || isLive() {
		t.Fatal("video survived revocation")
	}
	select {
	case got := <-stopped:
		if got != id {
			t.Fatal("wrong share stopped")
		}
	case <-time.After(time.Second):
		t.Fatal("game share not stopped")
	}
	share(first, "frame", 403)
}

func TestFailedDeviceSaveKeepsExistingAccessAndDoesNotConfirmPair(t *testing.T) {
	path := deviceConfig(t)
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { w.WriteHeader(200) }))
	defer game.Close()
	s := deviceRelay(t, path, game.Listener.Addr().String())
	d := pairFixture(t, s, false, "")
	if err := os.Rename(path+".devices.json", path+".original"); err != nil {
		t.Fatal(err)
	}
	if err := os.Mkdir(path+".devices.json", 0700); err != nil {
		t.Fatal(err)
	}
	if desktopDevice(s, "/devices/revoke?id="+d.ID, "").Code != 503 {
		t.Fatal("failed revoke acknowledged")
	}
	r := httptest.NewRequest("GET", "/api/status", nil)
	r.Host = s.public
	r.Header.Set("Authorization", d.auth())
	w := httptest.NewRecorder()
	s.ServeHTTP(w, r)
	if w.Code != 200 {
		t.Fatal("failed revoke discarded a pairing")
	}
	code, ticket, err := s.qr.issue(time.Now(), lifetime)
	if err != nil {
		t.Fatal(err)
	}
	r = httptest.NewRequest("POST", "/pair", nil)
	r.Host = s.public
	r.Header.Set("Authorization", "Pair "+code)
	w = httptest.NewRecorder()
	s.ServeHTTP(w, r)
	if w.Code != 503 {
		t.Fatal("failed to reject unpersisted pairing")
	}
	r = httptest.NewRequest("GET", "/state", nil)
	r.Host = s.local
	r.Header.Set("X-iFruit-Ticket", ticket)
	w = httptest.NewRecorder()
	s.admin(w, r)
	var state struct {
		Paired  bool
		Seconds int
	}
	if json.Unmarshal(w.Body.Bytes(), &state) != nil || state.Paired || state.Seconds != 0 {
		t.Fatal("desktop confirmed or offered an unsaved pairing")
	}
}

func TestDeviceRevokeCancelsStream(t *testing.T) {
	done := make(chan struct{})
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		defer close(done)
		w.WriteHeader(200)
		w.(http.Flusher).Flush()
		<-r.Context().Done()
	}))
	defer game.Close()
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	s := deviceRelay(t, deviceConfig(t), game.Listener.Addr().String())
	s.public = ln.Addr().String()
	go serve(ln, s)
	d := pairFixture(t, s, false, "")
	r, _ := http.NewRequest("GET", "http://"+s.public+"/stream", nil)
	r.Header.Set("Authorization", d.auth())
	c := http.Client{Timeout: 4 * time.Second}
	resp, err := c.Do(r)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != 200 {
		t.Fatal("could not start stream")
	}
	if !strings.Contains(desktopDevice(s, "/devices", "").Body.String(), `"active":true`) {
		t.Fatal("viewer absent from device list")
	}
	if desktopDevice(s, "/devices/revoke?id="+d.ID, "").Code != 200 {
		t.Fatal("revoke failed")
	}
	select {
	case <-done:
	case <-time.After(time.Second):
		t.Fatal("game stream stayed open")
	}
	if n, err := resp.Body.Read(make([]byte, 1)); n != 0 || err == nil {
		t.Fatal("viewer still receiving data")
	}
}
