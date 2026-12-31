// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bufio"
	"bytes"
	"crypto/tls"
	"crypto/x509"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

func TestAndroidStopDuringUpload(t *testing.T) {
	t.Run("one-picture", func(t *testing.T) { androidStopDuringUpload(t, false) })
	t.Run("second-picture-in-flight", func(t *testing.T) { androidStopDuringUpload(t, true) })
}

func androidStopDuringUpload(t *testing.T, pipelined bool) {
	const timeout = 2 * time.Second
	old, next := strings.Repeat("a", 32), strings.Repeat("b", 32)
	arrived, canceled, release := make(chan struct{}), make(chan struct{}), make(chan struct{})
	replacing, resume := make(chan struct{}), make(chan struct{})
	var stopped atomic.Bool
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer fixture-token-1234:1234" {
			t.Error("wrong game authentication")
			w.WriteHeader(401)
			return
		}
		id := r.Header.Get("X-iFruit-Share")
		switch r.URL.Path {
		case "/internal/android/start":
			if id == next && !stopped.Load() {
				t.Error("replacement started before the old game session stopped")
			}
			w.Header().Set("X-iFruit-AVC", "1")
		case "/internal/android/avc":
			if _, err := io.Copy(io.Discard, r.Body); err != nil {
				t.Error(err)
				return
			}
			if id == old {
				select {
				case <-arrived:
					t.Error("queued video from the closed connection reached the game")
					w.WriteHeader(409)
					return
				default:
					close(arrived)
				}
				select {
				case <-r.Context().Done():
					close(canceled)
				case <-release:
				}
				return
			}
			close(replacing)
			select {
			case <-r.Context().Done():
				t.Error("an unrelated Stop canceled the replacement upload")
			case <-resume:
			case <-release:
			}
		case "/internal/android/stop":
			if id == old && stopped.Swap(true) {
				t.Error("old Stop reached the replacement session")
				w.WriteHeader(409)
				return
			}
		default:
			t.Errorf("unexpected game path %q", r.URL.Path)
		}
		w.WriteHeader(204)
	}))
	defer game.Close()
	defer close(release)

	s := deviceRelay(t, deviceConfig(t), game.Listener.Addr().String())
	cfg, err := ensureSelfSignedTLS(t.TempDir(), nil)
	if err != nil {
		t.Fatal(err)
	}
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	a, err := newAndroid(s, ln.Addr().String(), cfg)
	if err != nil {
		t.Fatal(err)
	}
	s.mobile.active = a
	phone := pairFixture(t, s, true, "sender")
	other := pairFixture(t, s, true, "second phone")
	probes := make(chan struct{}, 2)
	go serveWithTLS(ln, cfg, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/api/share/stop" && stopped.Load() {
			probes <- struct{}{}
		}
		a.ServeHTTP(w, r)
	}))
	leaf, err := x509.ParseCertificate(cfg.Certificates[0].Certificate[0])
	if err != nil {
		t.Fatal(err)
	}
	roots := x509.NewCertPool()
	roots.AddCert(leaf)
	connect := func() *tls.Conn {
		t.Helper()
		conn, err := tls.DialWithDialer(&net.Dialer{Timeout: timeout}, "tcp4", a.public, &tls.Config{RootCAs: roots})
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { conn.NetConn().Close() })
		return conn
	}
	epoch := time.Now()
	send := func(conn *tls.Conn, device deviceReply, id, action string) {
		t.Helper()
		var body []byte
		if action == "avc" {
			body = []byte{0, 0, 1, 0x65}
		}
		req, err := http.NewRequest("POST", "https://"+a.public+"/api/share/"+action, bytes.NewReader(body))
		if err != nil {
			t.Fatal(err)
		}
		req.Header.Set("Authorization", device.auth())
		req.Header.Set("X-iFruit-Share", id)
		if action != "stop" {
			req.Header.Set("X-iFruit-Frame-Ms", strconv.FormatInt(time.Since(epoch).Milliseconds()+1, 10))
		}
		conn.SetDeadline(time.Now().Add(timeout))
		if err := req.Write(conn); err != nil {
			t.Fatal(err)
		}
	}
	want := func(conn *tls.Conn, code int) {
		t.Helper()
		resp, err := http.ReadResponse(bufio.NewReader(conn), nil)
		if err != nil {
			t.Fatalf("waiting for share response: %v", err)
		}
		resp.Body.Close()
		if resp.StatusCode != code {
			t.Fatalf("got %d want %d", resp.StatusCode, code)
		}
	}
	await := func(signal <-chan struct{}, reason string) {
		t.Helper()
		select {
		case <-signal:
		case <-time.After(timeout):
			t.Fatal(reason)
		}
	}

	stream := connect()
	send(stream, phone, old, "start")
	want(stream, 204)
	send(stream, phone, old, "avc")
	await(arrived, "first upload did not reach game")
	if pipelined {
		// ShareWire.video writes the next picture before draining the previous reply.
		send(stream, phone, old, "avc")
	}
	// ShareLink.close aborts the raw socket and sends Stop over fresh TLS.
	// The game cannot answer the stalled upload until it sees cancellation.
	start := time.Now()
	stream.NetConn().Close()
	stop := connect()
	send(stop, phone, old, "stop")
	want(stop, 204)
	t.Logf("stop completed in %v", time.Since(start))
	await(canceled, "upstream upload not canceled")

	replacement := connect()
	send(replacement, phone, next, "start")
	want(replacement, 204)
	send(replacement, phone, next, "avc")
	await(replacing, "replacement upload did not reach game")

	// Both requests reach the real relay while the replacement is blocked.
	// Neither the ID alone nor the owner alone may interrupt a frame.
	wrong, late := connect(), connect()
	send(wrong, other, next, "stop")
	send(late, phone, old, "stop")
	await(probes, "first Stop missing")
	await(probes, "second Stop missing")
	close(resume)
	want(replacement, 204)
	want(wrong, 403)
	want(late, 409)
	share := a.share.Load()
	if share == nil || share.id != next || share.owner != phone.ID || share.ctx.Err() != nil {
		t.Fatal("replacement session changed after stale or unrelated Stop")
	}
	send(replacement, phone, next, "stop")
	want(replacement, 204)
}
