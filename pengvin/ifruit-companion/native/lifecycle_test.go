// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"io"
	"net"
	"net/http"
	"testing"
	"time"
)

// Hijacked connections, including WebSockets, outlive http.Server.Close.
// They must still be revoked when the in-process relay switches addresses.
func TestServeClosesHijackedClients(t *testing.T) {
	l, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer l.Close()
	hijacked := make(chan error, 1)
	stopped := make(chan struct{})
	go func() {
		defer close(stopped)
		serve(l, http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
			_, _, err := w.(http.Hijacker).Hijack()
			hijacked <- err
		}))
	}()
	c, err := net.DialTimeout("tcp4", l.Addr().String(), 2*time.Second)
	if err != nil {
		t.Fatal(err)
	}
	defer c.Close()
	c.SetDeadline(time.Now().Add(5 * time.Second))
	if _, err := io.WriteString(c, "GET /api/ws HTTP/1.1\r\nHost: localhost\r\n\r\n"); err != nil {
		t.Fatal(err)
	}
	select {
	case err := <-hijacked:
		if err != nil {
			t.Fatal(err)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("handler never ran")
	}
	l.Close()
	select {
	case <-stopped:
	case <-time.After(2 * time.Second):
		t.Fatal("relay did not stop")
	}
	if _, err := c.Read(make([]byte, 1)); err != io.EOF {
		t.Fatalf("expected closed client, got %v", err)
	}
}
