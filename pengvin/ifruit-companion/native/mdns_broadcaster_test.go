// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"context"
	"encoding/json"
	"net"
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"sync/atomic"
	"testing"
	"time"
)

func TestMDNSBroadcasterLoopbackLifecycle(t *testing.T) {
	recv, err := net.ListenUDP("udp4", &net.UDPAddr{IP: net.IPv4(127, 0, 0, 1), Port: 0})
	if err != nil {
		t.Fatal(err)
	}
	defer recv.Close()
	send, err := net.ListenUDP("udp4", &net.UDPAddr{IP: net.IPv4(127, 0, 0, 1), Port: 0})
	if err != nil {
		t.Fatal(err)
	}

	var port atomic.Int32
	port.Store(9768)
	b := newMDNSBroadcasterWithConn(send, recv.LocalAddr().(*net.UDPAddr), func() (mdnsAdvertisement, bool) {
		adv := sampleMDNS()
		adv.TLSPort = int(port.Load())
		return adv, true
	})

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	b.Start(ctx)

	readPkt := func() []dnsRecord {
		t.Helper()
		buf := make([]byte, mdnsMaxPacketBytes)
		_ = recv.SetReadDeadline(time.Now().Add(2 * time.Second))
		n, _, err := recv.ReadFromUDP(buf)
		if err != nil {
			t.Fatalf("read announcement failed: %v", err)
		}
		recs, err := DecodeDNSRecords(buf[:n])
		if err != nil {
			t.Fatalf("decode announcement failed: %v", err)
		}
		return recs
	}

	// 1. Initial announcement.
	recs := readPkt()
	if len(recs) != 4 || recs[0].TTL != mdnsDefaultTTL {
		t.Fatalf("unexpected initial announcement: %+v", recs)
	}

	// 2. Query reply after cooldown.
	time.Sleep(mdnsReplyCooldown + 25*time.Millisecond)
	query := make([]byte, 12)
	query[5] = 1
	query, err = appendDNSName(query, mdnsServiceType)
	if err != nil {
		t.Fatal(err)
	}
	query = append(query, 0, byte(dnsTypePTR), 0, byte(dnsClassIN))
	if _, err := recv.WriteToUDP(query, send.LocalAddr().(*net.UDPAddr)); err != nil {
		t.Fatal(err)
	}
	qRecs := readPkt()
	if len(qRecs) != 4 || qRecs[0].TTL != mdnsDefaultTTL {
		t.Fatalf("unexpected query reply: %+v", qRecs)
	}

	// 3. Refresh after port change emits new SRV port.
	port.Store(9876)
	b.Refresh()
	var gotPort uint16
	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		r := readPkt()
		for _, rec := range r {
			if rec.Type == dnsTypeSRV {
				gotPort = rec.Port
			}
		}
		if gotPort == 9876 {
			break
		}
	}
	if gotPort != 9876 {
		t.Fatalf("expected refreshed SRV port 9876, got %d", gotPort)
	}

	// 4. Close emits TTL=0 goodbye packet.
	b.Close()
	var sawGoodbye bool
	deadline = time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		r := readPkt()
		if len(r) > 0 && r[0].TTL == 0 {
			sawGoodbye = true
			break
		}
	}
	if !sawGoodbye {
		t.Fatal("expected TTL=0 goodbye packet on Close")
	}
}

func TestMDNSHostIDPersistenceAndAdminToggle(t *testing.T) {
	dir := t.TempDir()
	cfgPath := filepath.Join(dir, "companion.json")
	id1 := loadOrCreateHostID(cfgPath)
	id2 := loadOrCreateHostID(cfgPath)
	if id1 == "" || id1 != id2 {
		t.Fatalf("hostID not persisted: %q != %q", id1, id2)
	}

	enabled, locked := resolveMDNSEnabled(cfgPath, false)
	if !enabled || locked {
		t.Fatalf("expected default enabled, got enabled=%t locked=%t", enabled, locked)
	}
	if err := saveMDNSEnabled(cfgPath, false); err != nil {
		t.Fatal(err)
	}
	if enabled, _ = resolveMDNSEnabled(cfgPath, false); enabled {
		t.Fatal("expected persisted off")
	}
	if enabled, locked = resolveMDNSEnabled(cfgPath, true); enabled || !locked {
		t.Fatalf("expected flag lock, got enabled=%t locked=%t", enabled, locked)
	}

	s := &relay{configPath: cfgPath, local: "127.0.0.1:18767", public: "127.0.0.1:8768"}
	s.mdns.ctx = context.Background()
	s.mdns.hostID = id1

	// Reject CSRF without X-iFruit-Setup header.
	badReq := httptest.NewRequest("POST", "/mdns?enabled=1", nil)
	badReq.Host = s.local
	badReq.Header.Set("Origin", "http://"+s.local)
	badW := httptest.NewRecorder()
	s.admin(badW, badReq)
	if badW.Code != http.StatusForbidden {
		t.Fatalf("expected 403 without setup header, got %d", badW.Code)
	}

	// Toggle off succeeds with valid headers.
	okReq := httptest.NewRequest("POST", "/mdns?enabled=0", nil)
	okReq.Host = s.local
	okReq.Header.Set("Origin", "http://"+s.local)
	okReq.Header.Set("X-iFruit-Setup", "1")
	okW := httptest.NewRecorder()
	s.admin(okW, okReq)
	if okW.Code != http.StatusOK {
		t.Fatalf("expected 200 on /mdns?enabled=0, got %d %s", okW.Code, okW.Body.String())
	}

	netReq := httptest.NewRequest("GET", "/network", nil)
	netReq.Host = s.local
	netW := httptest.NewRecorder()
	s.admin(netW, netReq)
	var payload map[string]any
	if err := json.Unmarshal(netW.Body.Bytes(), &payload); err != nil {
		t.Fatal(err)
	}
	mdnsObj, ok := payload["mdns"].(map[string]any)
	if !ok || mdnsObj["enabled"] != false || mdnsObj["service"] != mdnsServiceType {
		t.Fatalf("unexpected /network mdns payload: %#v", payload["mdns"])
	}
}
