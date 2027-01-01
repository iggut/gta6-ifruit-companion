// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"crypto/tls"
	"encoding/json"
	"errors"
	"log"
	"net"
	"net/http"
	"os"
	"strconv"
	"strings"
	"sync/atomic"
)

const defaultWebPort = 8768

// Every browser connection belongs to one listener and one ticket. A late
// request on a retiring connection must never consume a replacement's QR.
type webBinding struct {
	listener      net.Listener
	address, host string
	port          int // port returned to the client (may belong to an existing relay)
	qr            *ticket
	temporary     bool
	unavailable   bool
}

type webPorts struct {
	current   atomic.Pointer[webBinding]
	editable  bool
	tlsConfig *tls.Config
	done      chan error
}

type webInfo struct {
	Address     string `json:"address"`
	Port        int    `json:"port"`
	Default     int    `json:"default"`
	Locked      bool   `json:"locked"`
	Temporary   bool   `json:"temporary"`
	Unavailable bool   `json:"unavailable"`
}

func (s *relay) webBinding() *webBinding {
	if b := s.browser.current.Load(); b != nil {
		return b
	}
	host := s.publicHost
	if host == "" {
		host = s.public
	}
	return &webBinding{address: s.public, host: host, port: s.port, qr: &s.qr}
}

func (s *relay) webInfo(b *webBinding) webInfo {
	_, raw, _ := net.SplitHostPort(b.address)
	port, _ := strconv.Atoi(raw)
	return webInfo{b.host, port, defaultWebPort, !s.browser.editable, b.temporary, b.unavailable}
}

func parseWebPort(raw string) (int, error) {
	port, err := strconv.ParseUint(raw, 10, 16)
	if len(raw) > 5 || err != nil || port < 1024 {
		return 0, errors.New("invalid web port")
	}
	return int(port), nil
}

// Read only the managed game's preference. An explicit --port always wins.
// Never claim the configured Android port, even if its listener starts later.
func (s *relay) bindWeb(ips []string, base int, android string) (*webBinding, error) {
	if len(ips) == 0 {
		return nil, errors.New("no private IPv4 address available")
	}
	requested := base
	var err error
	if s.browser.editable {
		data, readErr := os.ReadFile(s.configPath + ".web-port")
		if readErr == nil {
			port, parseErr := parseWebPort(strings.TrimSpace(string(data)))
			if parseErr != nil {
				err = parseErr
			} else {
				requested = port
			}
		} else if !os.IsNotExist(readErr) {
			err = readErr
		}
		if mobile, _ := configuredAndroid(base, android); requested == mobile {
			err = errors.New("web and Android port conflict")
		}
	}
	var l net.Listener
	var external bool
	if err == nil {
		l, external, err = bind(ips, requested, s.browser.tlsConfig != nil)
	}
	if err != nil {
		if !s.browser.editable {
			return nil, err
		}
		// Do not launch an unexpected public endpoint, or point QR codes at
		// another service. Keep local recovery and encrypted Android available.
		log.Printf("Web port unavailable: %v. Open desktop setup to change it.", err)
		addr := endpoint(ips[0], requested)
		return &webBinding{address: addr, host: addr, port: requested, qr: new(ticket), unavailable: true}, nil
	}
	port := l.Addr().(*net.TCPAddr).Port
	if external {
		port = requested
	}
	return s.makeWeb(l, port, external), nil
}

func (b *webBinding) close() {
	if b.listener != nil {
		b.listener.Close()
	}
}

func (s *relay) makeWeb(l net.Listener, port int, temporary bool) *webBinding {
	addr := l.Addr().String()
	host := addr
	if s.tsDomain != "" {
		host = net.JoinHostPort(s.tsDomain, strconv.Itoa(l.Addr().(*net.TCPAddr).Port))
	}
	return &webBinding{listener: l, address: addr, host: host, port: port, qr: new(ticket), temporary: temporary}
}

func (s *relay) serveWeb(b *webBinding) {
	err := serveWithTLS(b.listener, s.browser.tlsConfig, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		s.serveAt(b, w, r)
	}))
	// Closing a retired listener also closes its streams and upgraded sockets.
	// Only the current listener can ask the supervisor to restart.
	if s.browser.current.Load() == b {
		s.browser.done <- err
	}
}

// Serialise both port editors. No live endpoint changes until binding AND
// persisting have succeeded. Browser changes never restart the game or Android.
func (s *relay) changeWeb(w http.ResponseWriter, r *http.Request) {
	m := &s.mobile
	m.mu.Lock()
	defer m.mu.Unlock()
	if !s.browser.editable {
		http.Error(w, "Port set by launcher", 409)
		return
	}
	if m.ctx == nil || m.ctx.Err() != nil || !s.pairingCurrent() {
		http.Error(w, "Reopen setup", 503)
		return
	}
	b := s.browser.current.Load()
	values := r.URL.Query()["port"]
	if len(values) != 1 || b == nil {
		http.Error(w, "Enter one port", 400)
		return
	}
	value := values[0]
	if value == "default" {
		value = strconv.Itoa(defaultWebPort)
	}
	port, err := parseWebPort(value)
	if err != nil || port == m.port {
		http.Error(w, "Choose a different web port", 400)
		return
	}
	if port != b.port || b.temporary || b.unavailable {
		l, err := net.Listen("tcp4", endpoint(m.ip, port))
		if err != nil {
			http.Error(w, "Port unavailable", 409)
			return
		}
		if err := savePort(s.configPath+".web-port", port, defaultWebPort); err != nil {
			l.Close()
			http.Error(w, "Cannot save web port", 500)
			return
		}
		next := s.makeWeb(l, port, false)
		s.browser.current.Store(next)
		m.remembered = false
		go s.serveWeb(next)
		b.qr.invalidate()
		b.close()
		b = next
		log.Printf("Web and installation listening on %s", b.address)
		s.refreshMDNS()
	}
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(s.webInfo(b))
}
