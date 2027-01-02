// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"crypto/tls"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
)

// Only desktop setup and successful pairings need this lock. Video and input
// keep using the immutable listener that accepted their connection.
type mobilePorts struct {
	mu         sync.Mutex
	ctx        context.Context
	ip         string
	locked     bool
	port       int
	active     *androidRelay
	tlsConfig  *tls.Config
	stop       func()
	remembered bool
}

type mobileInfo struct {
	Address string `json:"address"`
	Port    int    `json:"port"`
	Default int    `json:"default"`
	Locked  bool   `json:"locked"`
}

func (s *relay) mobileSnapshot() (*androidRelay, mobileInfo) {
	m := &s.mobile
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.active, s.mobileInfoLocked()
}

func (s *relay) mobileInfoLocked() mobileInfo {
	m := &s.mobile
	def, _ := androidPort(s.port, "")
	info := mobileInfo{Port: m.port, Default: def, Locked: m.locked}
	if m.active != nil {
		info.Address = m.active.public
	}
	return info
}

func (s *relay) mobileFingerprint() [32]byte {
	// Preserve the marker format used before desktop port selection.
	identity := fmt.Sprintf("%s/%s/%s", s.origin(), s.creds.Token, s.creds.PIN)
	if s.mobile.port == 0 {
		identity += "/android-unavailable"
	} else if s.mobile.port != s.port+1000 {
		identity += "/android-" + strconv.Itoa(s.mobile.port)
	}
	return sha256.Sum256([]byte(identity))
}

func (s *relay) mobileOverride(override string) string {
	if override == "" {
		if data, err := os.ReadFile(s.configPath + ".android-port"); err == nil {
			return strings.TrimSpace(string(data))
		}
	}
	return override
}

// The Android default is derived from the launch port, not a later browser
// edit. Validate explicit overrides against the active web endpoint instead.
func (s *relay) androidChoice(value string) (int, error) {
	port, err := configuredAndroid(s.port, value)
	b := s.webBinding()
	if !b.unavailable && port == b.port {
		return 0, errors.New("port already used by web")
	}
	return port, err
}

func configuredAndroid(base int, value string) (int, error) {
	if value != "" {
		return androidPort(0, value)
	}
	return androidPort(base, "")
}

func (s *relay) initializeMobile(ctx context.Context, ip, override string) bool {
	m := &s.mobile
	m.mu.Lock()
	defer m.mu.Unlock()
	m.ctx, m.ip, m.locked = ctx, ip, override != ""
	port, err := s.androidChoice(s.mobileOverride(override))
	if err == nil {
		m.port = port
		err = s.activateMobile(port, false)
	}
	if err != nil {
		log.Printf("Android HTTPS unavailable: %v", err)
	}
	marker := s.configPath + ".paired"
	last, _ := os.ReadFile(marker)
	fp := s.mobileFingerprint()
	m.remembered = bytes.Equal(last, fp[:])
	return m.remembered && m.active != nil
}

func (s *relay) paired() {
	m := &s.mobile
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.remembered || m.ctx == nil {
		return
	}
	current := s.mobileFingerprint()
	if err := os.WriteFile(s.configPath+".paired", current[:], 0600); err != nil {
		log.Print("Unable to remember paired device")
		return
	}
	m.remembered = true
}

func (m *mobilePorts) close() {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.ctx = nil
	if m.stop != nil {
		m.stop()
		m.stop = nil
	}
	m.active = nil
}

func savePort(path string, port, defaultPort int) error {
	info, err := os.Lstat(path)
	if err == nil && !info.Mode().IsRegular() {
		return errors.New("not a port settings file")
	}
	if err != nil && !os.IsNotExist(err) {
		return err
	}
	if port == defaultPort {
		if os.IsNotExist(err) {
			return nil
		}
		return os.Remove(path)
	}
	f, err := os.CreateTemp(filepath.Dir(path), ".ifruit-port-*")
	if err != nil {
		return err
	}
	defer os.Remove(f.Name())
	_, err = fmt.Fprintln(f, port)
	if closeErr := f.Close(); err == nil {
		err = closeErr
	}
	if err != nil {
		return err
	}
	return os.Rename(f.Name(), path)
}

var errMobileBusy = errors.New("Android port unavailable")

// Caller owns mobile.mu or is initializing the relay. Reserve and prepare a
// replacement before persisting anything or disconnecting the old clients.
func (s *relay) activateMobile(port int, persist bool) error {
	m := &s.mobile
	listener, err := net.Listen("tcp4", endpoint(m.ip, port))
	if err != nil {
		return fmt.Errorf("%w: %v", errMobileBusy, err)
	}
	installed := false
	defer func() {
		if !installed {
			listener.Close()
		}
	}()
	cfg := m.tlsConfig
	if cfg == nil {
		certIPs := append(append([]string(nil), s.availableIPs()...), m.ip)
		cfg, err = ensureSelfSignedTLS(certDirForConfig(s.configPath), certIPs)
		if err != nil {
			return err
		}
	}
	a, err := newAndroid(s, listener.Addr().String(), cfg)
	if err != nil {
		return err
	}
	if persist {
		if err := savePort(s.configPath+".android-port", port, s.port+1000); err != nil {
			return err
		}
	}
	if m.stop != nil {
		m.stop()
	}
	ctx, cancel := context.WithCancel(m.ctx)
	a.videoContext = ctx
	m.active, m.port, m.remembered = a, port, false
	m.tlsConfig = cfg
	m.stop = func() { cancel(); listener.Close() }
	installed = true
	go serveWithTLS(listener, cfg, a)
	go a.poll(ctx)
	log.Printf("Android HTTPS listening on %s", listener.Addr())
	return nil
}

func (s *relay) changeMobile(w http.ResponseWriter, r *http.Request) {
	m := &s.mobile
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.locked {
		http.Error(w, "Port set by IFRUIT_ANDROID_PORT", http.StatusConflict)
		return
	}
	if m.ctx == nil || m.ctx.Err() != nil || !s.pairingCurrent() {
		http.Error(w, "Reopen setup", 503)
		return
	}
	values := r.URL.Query()["port"]
	if len(values) != 1 || values[0] == "" {
		http.Error(w, "Enter one port", 400)
		return
	}
	value := values[0]
	if value == "default" {
		value = ""
	}
	port, err := s.androidChoice(value)
	if err != nil {
		http.Error(w, "Choose a port from 1024 to 65535 other than the web port", 400)
		return
	}
	if m.active == nil || port != m.port {
		if err = s.activateMobile(port, true); err != nil {
			if errors.Is(err, errMobileBusy) {
				http.Error(w, "Port unavailable", 409)
			} else {
				http.Error(w, "Cannot save Android port", 500)
			}
			return
		}
		s.refreshMDNS()
		s.refreshUSB()
	}
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(s.mobileInfoLocked())
}
