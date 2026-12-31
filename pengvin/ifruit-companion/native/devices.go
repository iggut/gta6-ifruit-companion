// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"time"
	"unicode"
	"unicode/utf8"
)

// A device is a single code redemption, not an IP address, phone model or
// hardware ID. The short reference shown in setup is never a credential.
type deviceInfo struct {
	ID       string `json:"id"`
	Kind     string `json:"kind"`
	Name     string `json:"name"`
	PairedAt int64  `json:"pairedAt"`
}

type pairedDevice struct {
	deviceInfo
	Digest string `json:"digest"`
}

type deviceFile struct {
	Scope   string         `json:"scope"`
	Devices []pairedDevice `json:"devices"`
}

type deviceStore struct {
	mu      sync.Mutex
	loaded  bool
	entries []pairedDevice
	active  map[*deviceUse]string
}

type deviceUse struct {
	cancel context.CancelFunc
	socket *client
}

const devicePrefix = "d1."
const maxDevices = 256

func deviceDigest(kind, auth string) string {
	return fmt.Sprintf("%x", sha256.Sum256([]byte(kind+"\x00"+auth)))
}

func (s *relay) deviceScope() string {
	return deviceDigest("game", s.creds.Token+"\x00"+s.creds.PIN)
}

func deviceName(name string) string {
	name = strings.TrimSpace(name)
	if len(name) > 128 || !utf8.ValidString(name) || utf8.RuneCountInString(name) > 40 || strings.IndexFunc(name, func(r rune) bool { return !unicode.IsPrint(r) }) >= 0 {
		return ""
	}
	return name
}

// Caller holds devices.mu. A rotated game config starts with an empty list,
// even if an external unpair interrupted the relay before it could restart.
func (s *relay) loadDevices() error {
	db := &s.devices
	if db.loaded {
		return nil
	}
	if s.configPath != "" {
		path := s.configPath + ".devices.json"
		info, err := os.Lstat(path)
		if err == nil {
			if !info.Mode().IsRegular() || info.Size() > 512<<10 {
				return errors.New("invalid pairing list")
			}
			data, err := os.ReadFile(path)
			if err != nil {
				return err
			}
			var f deviceFile
			if json.Unmarshal(data, &f) != nil || len(f.Scope) != 64 || len(f.Devices) > maxDevices {
				return errors.New("invalid pairing list")
			}
			if f.Scope == s.deviceScope() {
				seen := make(map[string]bool)
				for _, d := range f.Devices {
					if len(d.ID) != 24 || seen[d.ID] || len(d.Digest) != 64 || seen[d.Digest] || (d.Kind != "android" && d.Kind != "browser") || deviceName(d.Name) == "" {
						return errors.New("invalid device")
					}
					seen[d.ID], seen[d.Digest] = true, true
				}
				db.entries = f.Devices
			}
		} else if !os.IsNotExist(err) {
			return err
		}
	}
	db.loaded = true
	return nil
}

// Commit the new list before granting access or acknowledging removal.
// Persist only verifiers for independently random bearer credentials.
func (s *relay) saveDevices(entries []pairedDevice) error {
	if s.configPath != "" {
		if !s.pairingCurrent() {
			return errors.New("pairing changed")
		}
		path := s.configPath + ".devices.json"
		if info, err := os.Lstat(path); err == nil && !info.Mode().IsRegular() {
			return errors.New("not a device list file")
		}
		f, err := os.CreateTemp(filepath.Dir(path), ".ifruit-devices-*")
		if err != nil {
			return err
		}
		defer os.Remove(f.Name())
		err = json.NewEncoder(f).Encode(deviceFile{Scope: s.deviceScope(), Devices: entries})
		if err == nil {
			err = f.Sync()
		}
		if closeErr := f.Close(); err == nil {
			err = closeErr
		}
		if err != nil {
			return err
		}
		if err = os.Rename(f.Name(), path); err != nil {
			return err
		}
	}
	s.devices.entries = entries
	return nil
}

func (s *relay) pairDevice(w http.ResponseWriter, r *http.Request, kind string, port int, t *ticket, claim string) {
	var secret [44]byte
	if _, err := rand.Read(secret[:]); err != nil {
		t.finish(claim, false)
		http.Error(w, "pairing unavailable", 503)
		return
	}
	c := credentials{devicePrefix + hex.EncodeToString(secret[:24]), hex.EncodeToString(secret[24:32])}
	id := hex.EncodeToString(secret[32:])
	name := deviceName(r.Header.Get("X-iFruit-Device"))
	if name == "" {
		if kind == "android" {
			name = "Android"
		} else {
			name = "Browser"
		}
	}
	d := pairedDevice{deviceInfo{id, kind, name, time.Now().Unix()}, deviceDigest(kind, "Bearer "+c.Token+":"+c.PIN)}
	db := &s.devices
	db.mu.Lock()
	err := s.loadDevices()
	if err == nil {
		if len(db.entries) >= maxDevices {
			err = errors.New("too many devices")
		} else {
			err = s.saveDevices(append(db.entries, d))
		}
	}
	db.mu.Unlock()
	t.finish(claim, err == nil)
	if err != nil {
		http.Error(w, "unable to save pairing", 503)
		return
	}
	s.paired()
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(struct {
		credentials
		Port     int    `json:"port"`
		DeviceID string `json:"deviceID"`
	}{c, port, id})
}

// Authorize and attach cancellation under the same lock as removal. Both
// the request context and the client socket matter for upgraded connections.
func (s *relay) useDevice(r *http.Request, kind, auth string) (*http.Request, string, func()) {
	digest := deviceDigest(kind, auth)
	db := &s.devices
	db.mu.Lock()
	defer db.mu.Unlock()
	if s.loadDevices() != nil {
		return r, "", nil
	}
	for _, d := range db.entries {
		if d.Kind != kind || subtle.ConstantTimeCompare([]byte(d.Digest), []byte(digest)) != 1 {
			continue
		}
		ctx, cancel := context.WithCancel(r.Context())
		conn, _ := ctx.Value(clientKey{}).(*client)
		op := &deviceUse{cancel, conn}
		if db.active == nil {
			db.active = make(map[*deviceUse]string)
		}
		db.active[op] = d.ID
		return r.WithContext(ctx), d.ID, func() {
			cancel()
			db.mu.Lock()
			delete(db.active, op)
			db.mu.Unlock()
		}
	}
	return r, "", nil
}

// WebSocket and image tags use query credentials. Preserve the game's
// header-only rule for handset media and its auth checks for legacy clients.
func browserDeviceAuth(r *http.Request) string {
	auth := r.Header.Get("Authorization")
	if strings.HasPrefix(auth, "Bearer "+devicePrefix) {
		return auth
	}
	if auth != "" {
		return ""
	}
	if token := r.Header.Get("X-iFruit-Token"); strings.HasPrefix(token, devicePrefix) {
		return "Bearer " + token + ":" + r.Header.Get("X-iFruit-Pin")
	}
	if r.URL.RawQuery == "" || r.URL.Path == "/api/handset" || r.URL.Path == "/api/gps/tile" || r.URL.Path == "/api/gps/icon" {
		return ""
	}
	q := r.URL.Query()
	if !strings.HasPrefix(q.Get("t"), devicePrefix) {
		return ""
	}
	auth = "Bearer " + q.Get("t") + ":" + q.Get("pin")
	q.Del("t")
	q.Del("pin")
	r.URL.RawQuery = q.Encode()
	return auth
}

func (s *relay) deviceAdmin(w http.ResponseWriter, r *http.Request) {
	id := r.URL.Query().Get("id")
	var name string
	if r.URL.Path == "/devices/rename" {
		body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, 128))
		name = deviceName(string(body))
		if err != nil || name == "" {
			http.Error(w, "invalid name", 400)
			return
		}
	}
	db := &s.devices
	db.mu.Lock()
	if !s.pairingCurrent() || s.loadDevices() != nil {
		db.mu.Unlock()
		http.Error(w, "device list unavailable", 503)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	if r.URL.Path == "/devices" {
		type item struct {
			deviceInfo
			Active bool `json:"active"`
		}
		devices := make([]item, 0, len(db.entries))
		for _, d := range db.entries {
			active := false
			for _, owner := range db.active {
				if owner == d.ID {
					active = true
					break
				}
			}
			devices = append(devices, item{d.deviceInfo, active})
		}
		db.mu.Unlock()
		json.NewEncoder(w).Encode(map[string]any{"devices": devices})
		return
	}
	i := slices.IndexFunc(db.entries, func(d pairedDevice) bool { return d.ID == id })
	if i < 0 || len(r.URL.Query()["id"]) != 1 {
		db.mu.Unlock()
		http.Error(w, "unknown device", 404)
		return
	}
	next := slices.Clone(db.entries)
	if name != "" {
		next[i].Name = name
	} else {
		next = slices.Delete(next, i, i+1)
	}
	if s.saveDevices(next) != nil {
		db.mu.Unlock()
		http.Error(w, "could not update devices", 503)
		return
	}
	if name != "" {
		db.mu.Unlock()
		json.NewEncoder(w).Encode(map[string]bool{"ok": true, "renamed": true})
		return
	}
	var closeList []*client
	for op, owner := range db.active {
		if owner == id {
			op.cancel()
			if op.socket != nil {
				closeList = append(closeList, op.socket)
			}
		}
	}
	db.mu.Unlock()
	for _, c := range closeList {
		c.Close()
	}
	if a, _ := s.mobileSnapshot(); a != nil {
		a.revokeShare(id)
	}
	json.NewEncoder(w).Encode(map[string]bool{"ok": true, "revoked": true})
}

// Stop only this phone's upload. No further UDP frames can reach the game
// after closeVideo. If the game is unavailable its own share lease expires.
func (a *androidRelay) revokeShare(owner string) {
	if share := a.share.Load(); share != nil && share.owner == owner {
		share.cancel()
	}
	a.videoMu.Lock()
	defer a.videoMu.Unlock()
	share := a.share.Load()
	if share == nil || share.owner != owner {
		return
	}
	share.cancel()
	a.closeVideo()
	id := share.id
	a.share.Store(nil)
	ctx, cancel := context.WithTimeout(context.Background(), time.Second)
	defer cancel()
	if resp, err := a.game(ctx, "POST", "/stop", id, nil); err == nil {
		resp.Body.Close()
	}
}

func pairingPort(b *webBinding) int {
	// A temporary listener belongs to this relay. A concurrent relay on
	// the configured port cannot authenticate our browser credentials.
	if b.temporary {
		if addr, ok := b.listener.Addr().(*net.TCPAddr); ok {
			return addr.Port
		}
	}
	return b.port
}
