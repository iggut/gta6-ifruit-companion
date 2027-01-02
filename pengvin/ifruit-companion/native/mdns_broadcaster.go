// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"context"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"log"
	"net"
	"net/http"
	"net/netip"
	"os"
	"strings"
	"sync"
	"time"
)

const (
	mdnsMulticastAddr  = "224.0.0.251:5353"
	mdnsDefaultTTL     = uint32(120)
	mdnsReplyCooldown  = 250 * time.Millisecond
	mdnsRefreshTick    = 15 * time.Second
	mdnsBurstDelay     = 1 * time.Second
	mdnsMaxPacketBytes = 1500
)

func loadOrCreateHostID(configPath string) string {
	if configPath != "" {
		path := configPath + ".hostid"
		if data, err := os.ReadFile(path); err == nil {
			id := strings.TrimSpace(string(data))
			if validHostID(id) {
				return id
			}
		}
	}
	var raw [8]byte
	if _, err := rand.Read(raw[:]); err != nil {
		return "ifruit-host"
	}
	id := hex.EncodeToString(raw[:])
	if configPath != "" {
		_ = writeFileAtomic(configPath+".hostid", []byte(id), 0600)
	}
	return id
}

func resolveMDNSEnabled(configPath string, flagDisabled bool) (enabled, locked bool) {
	if flagDisabled {
		return false, true
	}
	if configPath != "" {
		if data, err := os.ReadFile(configPath + ".mdns"); err == nil {
			switch strings.ToLower(strings.TrimSpace(string(data))) {
			case "off", "0", "false", "disabled":
				return false, false
			case "on", "1", "true", "enabled":
				return true, false
			}
		}
	}
	return true, false
}

func saveMDNSEnabled(configPath string, enabled bool) error {
	if configPath == "" {
		return errors.New("no config path")
	}
	val := "on"
	if !enabled {
		val = "off"
	}
	return writeFileAtomic(configPath+".mdns", []byte(val), 0600)
}

func sanitizeLocalHostLabel(raw string) string {
	var b strings.Builder
	prevDash := false
	for _, r := range strings.ToLower(strings.TrimSpace(raw)) {
		if r == '.' {
			break
		}
		if (r >= 'a' && r <= 'z') || (r >= '0' && r <= '9') {
			b.WriteRune(r)
			prevDash = false
		} else if !prevDash && b.Len() > 0 {
			b.WriteByte('-')
			prevDash = true
		}
		if b.Len() >= 32 {
			break
		}
	}
	out := strings.Trim(b.String(), "-")
	if out == "" {
		return "ifruit"
	}
	return out
}

func lanMulticastIPv4s(ips []string) []net.IP {
	return mergeMulticastIPv4s(ips, nil)
}

func mergeMulticastIPv4s(ips []string, extra []net.IP) []net.IP {
	var out []net.IP
	seen := make(map[netip.Addr]bool)
	add := func(addr netip.Addr) {
		addr = addr.Unmap()
		if !addr.Is4() || tailnet.Contains(addr) || addr.IsLoopback() {
			return
		}
		if !addr.IsPrivate() && !addr.IsLinkLocalUnicast() {
			return
		}
		if !seen[addr] {
			seen[addr] = true
			out = append(out, net.IP(addr.AsSlice()))
		}
	}
	for _, s := range ips {
		if addr, err := netip.ParseAddr(strings.TrimSpace(s)); err == nil {
			add(addr)
		}
	}
	for _, ip := range extra {
		if v4 := ip.To4(); v4 != nil {
			if addr, ok := netip.AddrFromSlice(v4); ok {
				add(addr)
			}
		}
	}
	return out
}

type mdnsBroadcaster struct {
	conn     net.PacketConn
	dst      *net.UDPAddr
	provider func() (mdnsAdvertisement, bool)

	mu         sync.Mutex
	started    bool
	closed     bool
	lastPacket []byte
	lastAdv    mdnsAdvertisement
	hasAdv     bool
	lastReply  time.Time
	cancel     context.CancelFunc
	refreshCh  chan struct{}
	wg         sync.WaitGroup
}

func newMDNSBroadcaster(provider func() (mdnsAdvertisement, bool)) (*mdnsBroadcaster, error) {
	addr, err := net.ResolveUDPAddr("udp4", mdnsMulticastAddr)
	if err != nil {
		return nil, err
	}
	// ListenMulticastUDP uses SO_REUSEADDR so other mDNS responders (avahi,
	// systemd-resolved, Bonjour) can coexist on port 5353.
	conn, err := net.ListenMulticastUDP("udp4", nil, addr)
	if err != nil {
		return nil, err
	}
	return newMDNSBroadcasterWithConn(conn, addr, provider), nil
}

func newMDNSBroadcasterWithConn(conn net.PacketConn, dst *net.UDPAddr, provider func() (mdnsAdvertisement, bool)) *mdnsBroadcaster {
	return &mdnsBroadcaster{
		conn:      conn,
		dst:       dst,
		provider:  provider,
		refreshCh: make(chan struct{}, 1),
	}
}

func (b *mdnsBroadcaster) Start(parent context.Context) {
	b.mu.Lock()
	if b.started || b.closed {
		b.mu.Unlock()
		return
	}
	ctx, cancel := context.WithCancel(parent)
	b.started = true
	b.cancel = cancel
	b.mu.Unlock()

	b.announceIfChanged(true)

	b.wg.Add(2)
	go b.readLoop(ctx)
	go b.maintainLoop(ctx)
}

func (b *mdnsBroadcaster) Refresh() {
	select {
	case b.refreshCh <- struct{}{}:
	default:
	}
}

func (b *mdnsBroadcaster) Active() bool {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.started && !b.closed
}

func (b *mdnsBroadcaster) Close() {
	b.mu.Lock()
	if b.closed {
		b.mu.Unlock()
		return
	}
	b.closed = true
	cancel := b.cancel
	adv := b.lastAdv
	hasAdv := b.hasAdv
	b.mu.Unlock()

	if cancel != nil {
		cancel()
	}
	if hasAdv {
		if goodbye, err := adv.EncodeDNSAnnouncement(0); err == nil {
			_ = b.conn.SetWriteDeadline(time.Now().Add(200 * time.Millisecond))
			_, _ = b.conn.WriteTo(goodbye, b.dst)
		}
	}
	_ = b.conn.Close()
	b.wg.Wait()
}

func (b *mdnsBroadcaster) announceIfChanged(force bool) {
	adv, ok := b.provider()
	if !ok {
		return
	}
	pkt, err := adv.EncodeDNSAnnouncement(mdnsDefaultTTL)
	if err != nil {
		return
	}
	b.mu.Lock()
	if b.closed {
		b.mu.Unlock()
		return
	}
	if !force && bytes.Equal(b.lastPacket, pkt) {
		b.mu.Unlock()
		return
	}
	b.lastPacket = pkt
	b.lastAdv = adv
	b.hasAdv = true
	b.lastReply = time.Now()
	b.mu.Unlock()

	_ = b.conn.SetWriteDeadline(time.Now().Add(250 * time.Millisecond))
	_, _ = b.conn.WriteTo(pkt, b.dst)
}

func (b *mdnsBroadcaster) maintainLoop(ctx context.Context) {
	defer b.wg.Done()
	burst := time.NewTimer(mdnsBurstDelay)
	defer burst.Stop()
	tick := time.NewTicker(mdnsRefreshTick)
	defer tick.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-burst.C:
			b.announceIfChanged(true)
		case <-b.refreshCh:
			b.announceIfChanged(false)
		case <-tick.C:
			b.announceIfChanged(false)
		}
	}
}

func (b *mdnsBroadcaster) readLoop(ctx context.Context) {
	defer b.wg.Done()
	buf := make([]byte, mdnsMaxPacketBytes)
	for {
		if ctx.Err() != nil {
			return
		}
		_ = b.conn.SetReadDeadline(time.Now().Add(500 * time.Millisecond))
		n, _, err := b.conn.ReadFrom(buf)
		if err != nil {
			if ctx.Err() != nil || errors.Is(err, net.ErrClosed) {
				return
			}
			var ne net.Error
			if errors.As(err, &ne) && ne.Timeout() {
				continue
			}
			return
		}
		questions, err := DecodeDNSQuestions(buf[:n])
		if err != nil || len(questions) == 0 {
			continue
		}
		b.mu.Lock()
		if b.closed || !b.hasAdv || time.Since(b.lastReply) < mdnsReplyCooldown {
			b.mu.Unlock()
			continue
		}
		adv := b.lastAdv
		pkt := b.lastPacket
		b.mu.Unlock()

		matched := false
		for _, q := range questions {
			if matchesMDNSQuery(q, adv) {
				matched = true
				break
			}
		}
		if !matched || len(pkt) == 0 {
			continue
		}
		b.mu.Lock()
		if b.closed || time.Since(b.lastReply) < mdnsReplyCooldown {
			b.mu.Unlock()
			continue
		}
		b.lastReply = time.Now()
		b.mu.Unlock()

		_ = b.conn.SetWriteDeadline(time.Now().Add(250 * time.Millisecond))
		_, _ = b.conn.WriteTo(pkt, b.dst)
	}
}

type mdnsState struct {
	mu          sync.Mutex
	ctx         context.Context
	enabled     bool
	locked      bool
	hostID      string
	runner      string
	instance    string
	hostName    string
	broadcaster *mdnsBroadcaster
}

func (s *relay) mdnsSnapshot() (mdnsAdvertisement, bool) {
	s.mdns.mu.Lock()
	hostID := s.mdns.hostID
	runner := s.mdns.runner
	instance := s.mdns.instance
	hostName := s.mdns.hostName
	s.mdns.mu.Unlock()

	if runner == "" {
		runner = "unknown"
	}
	if instance == "" {
		instance = "iFruit PC"
	}
	if hostName == "" {
		hostName = "ifruit.local."
	}
	if hostID == "" {
		return mdnsAdvertisement{}, false
	}

	addrs := mergeMulticastIPv4s(s.ips, s.usbTetherIPs())
	if len(addrs) == 0 {
		return mdnsAdvertisement{}, false
	}

	a, mobile := s.mobileSnapshot()
	tlsPort, certFP, pubFP := 0, "", ""
	if a != nil && mobile.Port > 0 && validSHA256Hex(a.cert) {
		tlsPort = mobile.Port
		certFP = a.cert
		pubFP = a.pubFP
	}
	httpPort := 0
	b := s.webBinding()
	if !b.unavailable && s.effScheme() == "http" && b.port > 0 {
		httpPort = b.port
	}
	if tlsPort == 0 && httpPort == 0 {
		return mdnsAdvertisement{}, false
	}
	adv := mdnsAdvertisement{
		InstanceName:          instance,
		HostName:              hostName,
		Runner:                runner,
		TLSPort:               tlsPort,
		HTTPPort:              httpPort,
		CertFingerprintSHA256: certFP,
		PubFingerprintSHA256:  pubFP,
		HostID:                hostID,
		Addrs:                 addrs,
	}
	if err := adv.Validate(); err != nil {
		return mdnsAdvertisement{}, false
	}
	return adv, true
}

func (s *relay) mdnsInfo() map[string]any {
	s.mdns.mu.Lock()
	defer s.mdns.mu.Unlock()
	active := s.mdns.broadcaster != nil && s.mdns.broadcaster.Active()
	return map[string]any{
		"enabled": s.mdns.enabled,
		"active":  active,
		"locked":  s.mdns.locked,
		"service": mdnsServiceType,
		"hostId":  s.mdns.hostID,
	}
}

func (s *relay) refreshMDNS() {
	s.mdns.mu.Lock()
	b := s.mdns.broadcaster
	s.mdns.mu.Unlock()
	if b != nil {
		b.Refresh()
	}
}

func (s *relay) prepareMDNSLocked() (*mdnsBroadcaster, context.Context) {
	if s.mdns.broadcaster != nil || !s.mdns.enabled || s.mdns.ctx == nil {
		return nil, nil
	}
	b, err := newMDNSBroadcaster(s.mdnsSnapshot)
	if err != nil {
		log.Printf("LAN auto-discovery (mDNS) unavailable: %v", err)
		return nil, nil
	}
	s.mdns.broadcaster = b
	return b, s.mdns.ctx
}

func (s *relay) detachMDNSLocked() *mdnsBroadcaster {
	b := s.mdns.broadcaster
	s.mdns.broadcaster = nil
	return b
}

func (s *relay) initializeMDNS(ctx context.Context, runner string, flagDisabled bool) {
	hostname, _ := os.Hostname()
	label := sanitizeInstanceLabel(hostname)
	if label == "" {
		label = "iFruit PC"
	}
	switch runner {
	case "pengvin":
		label = sanitizeInstanceLabel(label + " (PengVIn)")
	case "vodka":
		label = sanitizeInstanceLabel(label + " (Vodka)")
	}
	hostName := sanitizeLocalHostLabel(hostname) + ".local."
	enabled, locked := resolveMDNSEnabled(s.configPath, flagDisabled)

	s.mdns.mu.Lock()
	s.mdns.ctx = ctx
	s.mdns.enabled = enabled
	s.mdns.locked = locked
	s.mdns.runner = runner
	s.mdns.instance = label
	s.mdns.hostName = hostName
	s.mdns.hostID = loadOrCreateHostID(s.configPath)
	b, bctx := s.prepareMDNSLocked()
	s.mdns.mu.Unlock()
	if b != nil {
		// Never call Start while holding s.mdns.mu: Start invokes mdnsSnapshot.
		b.Start(bctx)
		log.Printf("LAN auto-discovery (mDNS) advertising %s", mdnsServiceType)
	}
}

func (s *relay) closeMDNS() {
	s.mdns.mu.Lock()
	b := s.detachMDNSLocked()
	s.mdns.mu.Unlock()
	if b != nil {
		b.Close()
	}
}

func (s *relay) changeMDNS(w http.ResponseWriter, r *http.Request) {
	val := strings.TrimSpace(r.URL.Query().Get("enabled"))
	var enabled bool
	switch val {
	case "1", "true":
		enabled = true
	case "0", "false":
		enabled = false
	default:
		http.Error(w, "Invalid enabled value", http.StatusBadRequest)
		return
	}
	s.mdns.mu.Lock()
	if s.mdns.locked {
		s.mdns.mu.Unlock()
		http.Error(w, "mDNS disabled by launcher", http.StatusConflict)
		return
	}
	if s.configPath != "" {
		if err := saveMDNSEnabled(s.configPath, enabled); err != nil {
			s.mdns.mu.Unlock()
			http.Error(w, "Cannot save mDNS setting", http.StatusInternalServerError)
			return
		}
	}
	s.mdns.enabled = enabled
	var toStart, toStop *mdnsBroadcaster
	var bctx context.Context
	if enabled {
		toStart, bctx = s.prepareMDNSLocked()
	} else {
		toStop = s.detachMDNSLocked()
	}
	s.mdns.mu.Unlock()
	if toStop != nil {
		toStop.Close()
	}
	if toStart != nil {
		toStart.Start(bctx)
		log.Printf("LAN auto-discovery (mDNS) advertising %s", mdnsServiceType)
	}
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(s.mdnsInfo())
}
