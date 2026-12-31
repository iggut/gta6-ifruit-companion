// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"context"
	"net"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strconv"
	"testing"
	"time"
)

func reserveTCP(t *testing.T) net.Listener {
	t.Helper()
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { ln.Close() })
	return ln
}

func TestPortEditRollbackAndVideoRetirement(t *testing.T) {
	config := filepath.Join(t.TempDir(), "companion.json")
	if err := os.WriteFile(config, []byte(`{"token":"fixture-0123456789","pin":"1234"}`), 0600); err != nil {
		t.Fatal(err)
	}
	creds, err := readCredentials(config)
	if err != nil {
		t.Fatal(err)
	}
	initial := reserveTCP(t)
	replacement := reserveTCP(t)
	oldPort := initial.Addr().(*net.TCPAddr).Port
	nextPort := replacement.Addr().(*net.TCPAddr).Port
	setting := config + ".android-port"
	if err = os.WriteFile(setting, []byte(strconv.Itoa(oldPort)), 0600); err != nil {
		t.Fatal(err)
	}
	s := &relay{local: "127.0.0.1:18767", public: "127.0.0.1:8768", port: 8768, creds: creds, configPath: config}
	s.connect("tcp4", "127.0.0.1:0")
	s.initializeMobile(context.Background(), "127.0.0.1", "")
	defer s.mobile.close()
	if active, _ := s.mobileSnapshot(); active != nil {
		t.Fatal("unexpectedly bound an occupied saved port")
	}
	origin := "http://" + s.local
	change := func(port int, source string, want int) {
		t.Helper()
		r := httptest.NewRequest("POST", "/android-port?port="+strconv.Itoa(port), nil)
		r.Host = s.local
		r.Header.Set("Origin", source)
		r.Header.Set("X-iFruit-Setup", "1")
		w := httptest.NewRecorder()
		s.admin(w, r)
		if w.Code != want {
			t.Fatalf("change got %d, want %d", w.Code, want)
		}
	}
	initial.Close()
	change(oldPort, "http://other", 403)
	change(oldPort, origin, 200)
	old, _ := s.mobileSnapshot()
	if old == nil {
		t.Fatal("could not retry the configured port")
	}
	if _, _, err = old.issue("0"); err != nil {
		t.Fatal(err)
	}
	r := httptest.NewRequest("POST", "/api/share/start", nil)
	r.RemoteAddr = "127.0.0.1:50001"
	old.videoMu.Lock()
	offer := old.offerVideo(r, "0123456789abcdef0123456789abcdef")
	old.videoMu.Unlock()
	if offer == "" {
		t.Fatal("missing UDP offer")
	}
	change(nextPort, origin, 409)
	replacement.Close()
	if err = os.Remove(setting); err != nil {
		t.Fatal(err)
	}
	if err = os.Mkdir(setting, 0700); err != nil {
		t.Fatal(err)
	}
	change(nextPort, origin, 500)
	active, _ := s.mobileSnapshot()
	if active != old || old.videoContext.Err() != nil || old.redeem(r.Context(), "Pair "+old.ticket.code) == "" {
		t.Fatal("failed edit interrupted the original connection or invalidated its QR")
	}
	if err = os.Remove(setting); err != nil {
		t.Fatal(err)
	}
	change(nextPort, origin, 200)
	next, info := s.mobileSnapshot()
	if next == nil || next == old || info.Port != nextPort || next.cert != old.cert || old.videoContext.Err() == nil {
		t.Fatal("switch did not preserve the pin and retire the old relay")
	}
	for deadline := time.Now().Add(time.Second); ; {
		old.videoMu.Lock()
		closed := old.udp == nil
		old.videoMu.Unlock()
		if closed {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("old video socket survived port change")
		}
		time.Sleep(time.Millisecond)
	}
	public := httptest.NewRequest(http.MethodPost, "/android-port?port=9999", nil)
	public.Host = s.public
	w := httptest.NewRecorder()
	s.ServeHTTP(w, public)
	if w.Code != 404 {
		t.Fatalf("unexpected public port control status %d", w.Code)
	}
}
