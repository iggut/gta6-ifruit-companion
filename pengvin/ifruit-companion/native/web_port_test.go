// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strconv"
	"testing"
	"time"
)

func webFixture(t *testing.T) *relay {
	t.Helper()
	path := filepath.Join(t.TempDir(), "companion.json")
	if err := os.WriteFile(path, []byte("{\"token\":\"fixture-0123456789\",\"pin\":\"1234\"}"), 0600); err != nil {
		t.Fatal(err)
	}
	creds, err := readCredentials(path)
	if err != nil {
		t.Fatal(err)
	}
	s := &relay{configPath: path, creds: creds, port: defaultWebPort, local: "127.0.0.1:18767"}
	s.browser.editable = true
	s.browser.done = make(chan error, 2)
	s.connect("tcp4", "127.0.0.1:0")
	return s
}

func TestWebReplacementAndRollback(t *testing.T) {
	s := webFixture(t)
	initial, next, mobile := reserveTCP(t), reserveTCP(t), reserveTCP(t)
	port := func(l net.Listener) int { return l.Addr().(*net.TCPAddr).Port }
	num := func(l net.Listener) string { return strconv.Itoa(port(l)) }
	setting := s.configPath + ".web-port"
	old := s.makeWeb(initial, port(initial), false)
	s.browser.current.Store(old)
	s.public = old.address
	defer func() { s.webBinding().close() }()
	mobile.Close()
	s.initializeMobile(context.Background(), "127.0.0.1", num(mobile))
	defer s.mobile.close()
	a, info := s.mobileSnapshot()
	if a == nil || info.Default != 9768 {
		t.Fatal(info)
	}
	if _, _, err := a.issue("0"); err != nil {
		t.Fatal(err)
	}
	androidCode := a.ticket.code
	go s.serveWeb(old)
	origin := "http://" + s.local
	edit := func(value, from string, code int) {
		t.Helper()
		r := httptest.NewRequest("POST", "/web-port?port="+value, nil)
		r.Host = s.local
		r.Header.Set("Origin", from)
		r.Header.Set("X-iFruit-Setup", "1")
		w := httptest.NewRecorder()
		s.admin(w, r)
		if w.Code != code {
			t.Fatalf("port %s: got %d want %d", value, w.Code, code)
		}
		if code == 200 {
			var reply webInfo
			if err := json.Unmarshal(w.Body.Bytes(), &reply); err != nil || reply != s.webInfo(s.webBinding()) {
				t.Fatal("bad reply")
			}
		}
	}
	public := httptest.NewRequest("POST", "/web-port?port=8888", nil)
	public.Host = old.address
	w := httptest.NewRecorder()
	s.ServeHTTP(w, public)
	if w.Code != 404 {
		t.Fatal("public port editor")
	}
	s.browser.editable = false
	edit(num(next), origin, 409)
	s.browser.editable = true
	edit(num(next), "http://elsewhere", 403)
	for _, bad := range []string{"", "80", "0", "65536", "2e4", "9000&port=9001", num(mobile)} {
		edit(bad, origin, 400)
	}
	code, _, err := old.qr.issue(time.Now(), lifetime)
	if err != nil {
		t.Fatal(err)
	}
	edit(num(next), origin, 409)
	next.Close()
	if err = os.Mkdir(setting, 0700); err != nil {
		t.Fatal(err)
	}
	edit(num(next), origin, 500)
	if old != s.webBinding() || !existing(old.address) || old.qr.code != code {
		t.Fatal("failed change interrupted original browser")
	}
	if err = os.Remove(setting); err != nil {
		t.Fatal(err)
	}
	client := &http.Client{Timeout: 3 * time.Second}
	conn, err := net.DialTimeout("tcp4", old.address, time.Second)
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	// Confirm the old listener actually accepted this keep-alive client.
	conn.SetDeadline(time.Now().Add(4 * time.Second))
	fmt.Fprintf(conn, "GET / HTTP/1.1\r\nHost: %s\r\n\r\n", old.address)
	if _, err = io.ReadFull(conn, make([]byte, 12)); err != nil {
		t.Fatal(err)
	}
	edit(num(next), origin, 200)
	current := s.webBinding()
	if old.qr.code != "" || current.port != port(next) || current.address != next.Addr().String() || !existing(current.address) {
		t.Fatal("new web port unavailable")
	}
	if data, err := os.ReadFile(setting); err != nil || string(data) != num(next)+"\n" {
		t.Fatalf("web setting: %v", err)
	}
	if _, err := io.Copy(io.Discard, conn); err != nil {
		if e, ok := err.(net.Error); ok && e.Timeout() {
			t.Fatal("old client survived")
		}
	}
	if active, now := s.mobileSnapshot(); active != a || info != now || active.redeem(context.Background(), "Pair "+androidCode) == "" {
		t.Fatal("Android listener or code changed")
	}
	if s.mobile.port != port(mobile) {
		t.Fatal("Android moved")
	}
	if _, _, err := current.qr.issue(time.Now(), lifetime); err != nil {
		t.Fatal(err)
	}
	edit(num(next), origin, 200)
	fresh := current.qr.code
	redeem := func(code, from string, want int) {
		t.Helper()
		req, _ := http.NewRequest("POST", s.origin()+"/pair", nil)
		req.Header.Set("Origin", from)
		req.Header.Set("Authorization", "Pair "+code)
		resp, err := client.Do(req)
		if err != nil {
			t.Fatal(err)
		}
		defer resp.Body.Close()
		if resp.StatusCode != want {
			t.Fatalf("pair got %d, want %d", resp.StatusCode, want)
		}
		if want == 200 {
			var msg struct{ Port int }
			if err = json.NewDecoder(resp.Body).Decode(&msg); err != nil || msg.Port != port(next) {
				t.Fatal("stale web port")
			}
		}
	}
	redeem(code, s.origin(), 403)
	redeem(fresh, "http://"+old.address, 403)
	redeem(fresh, s.origin(), 200)
	select {
	case <-s.browser.done:
		t.Fatal("retired listener stopped relay")
	default:
	}
}

func TestSavedWebPortAndOccupiedStartup(t *testing.T) {
	s := webFixture(t)
	port := reserveTCP(t)
	name := s.configPath + ".web-port"
	value := port.Addr().(*net.TCPAddr).Port
	if err := savePort(name, value, defaultWebPort); err != nil {
		t.Fatal(err)
	}
	open := func(mobile string, wantUnavailable bool) *webBinding {
		t.Helper()
		b, err := s.bindWeb([]string{"127.0.0.1"}, defaultWebPort, mobile)
		if err != nil || b.port != value || b.unavailable != wantUnavailable {
			t.Fatalf("saved port %v %v", b, err)
		}
		return b
	}
	// Return a non-relay reply to the compatibility check.
	go func() {
		if c, e := port.Accept(); e == nil {
			c.Close()
		}
	}()
	b := open("", true)
	port.Close()
	open(strconv.Itoa(value), true)
	s.browser.current.Store(b)
	s.mobile.ctx = context.Background()
	s.mobile.ip = "127.0.0.1"
	s.mobile.port = 9768
	defer func() { s.webBinding().close() }()
	post := func(path string, want int) {
		t.Helper()
		req := httptest.NewRequest("POST", path, nil)
		req.Host = s.local
		req.Header.Set("Origin", "http://"+s.local)
		req.Header.Set("X-iFruit-Setup", "1")
		w := httptest.NewRecorder()
		s.admin(w, req)
		if w.Code != want {
			t.Fatalf("%s: got %d", path, w.Code)
		}
	}
	post("/install-qr", 503)
	post("/qr", 503)
	post("/web-port?port="+strconv.Itoa(value), 200)
	post("/install-qr", 200)
	s.webBinding().close()
	restored := open("", false)
	restored.close()
	if err := savePort(name, defaultWebPort, defaultWebPort); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(name); !os.IsNotExist(err) {
		t.Fatal("default override left on disk")
	}
}
