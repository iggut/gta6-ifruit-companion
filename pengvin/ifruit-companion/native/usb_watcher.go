// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"log"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"
)

const usbPollInterval = 5 * time.Second

type usbOptions struct {
	enabled bool
	serial  string
}

type usbConfig struct {
	Enabled bool   `json:"enabled"`
	Serial  string `json:"serial,omitempty"`
}

type usbInfo struct {
	SelectedSerial string      `json:"selectedSerial,omitempty"`
	Enabled        bool        `json:"enabled"`
	Active         bool        `json:"active"`
	Locked         bool        `json:"locked"`
	ADBAvailable   bool        `json:"adbAvailable"`
	Serial         string      `json:"serial,omitempty"`
	RemotePort     int         `json:"remotePort,omitempty"`
	Reason         string      `json:"reason"`
	Devices        []adbDevice `json:"devices,omitempty"`
	TetherAddrs    []string    `json:"tetherAddrs,omitempty"`
}

type usbState struct {
	// Serialize watcher replacement with shutdown without blocking status callbacks.
	lifecycle sync.Mutex
	mu        sync.Mutex
	ctx       context.Context
	enabled   bool
	locked    bool
	serial    string
	watcher   *usbWatcher
}

func usbConfigPath(configPath string) string {
	if configPath == "" {
		return ""
	}
	return configPath + ".usb"
}

func loadUSBConfig(configPath string) usbConfig {
	p := usbConfigPath(configPath)
	if p == "" {
		return usbConfig{}
	}
	data, err := os.ReadFile(p)
	if err != nil {
		return usbConfig{}
	}
	var cfg usbConfig
	if json.Unmarshal(data, &cfg) != nil {
		return usbConfig{}
	}
	if cfg.Serial != "" && !validSerial(cfg.Serial) {
		cfg.Serial = ""
	}
	return cfg
}

func saveUSBConfig(configPath string, cfg usbConfig) error {
	p := usbConfigPath(configPath)
	if p == "" {
		return nil
	}
	if cfg.Serial != "" && !validSerial(cfg.Serial) {
		return errors.New("invalid adb serial")
	}
	data, err := json.Marshal(cfg)
	if err != nil {
		return err
	}
	f, err := os.CreateTemp(filepath.Dir(p), ".ifruit-usb-*")
	if err != nil {
		return err
	}
	name := f.Name()
	if err := f.Chmod(0o600); err != nil {
		_ = f.Close()
		_ = os.Remove(name)
		return err
	}
	if _, err := f.Write(data); err != nil {
		_ = f.Close()
		_ = os.Remove(name)
		return err
	}
	if err := f.Close(); err != nil {
		_ = os.Remove(name)
		return err
	}
	return os.Rename(name, p)
}

func collectUSBTetherAddrs() []net.IP {
	ifaces, err := net.Interfaces()
	if err != nil {
		return nil
	}
	var out []net.IP
	for _, iface := range ifaces {
		if iface.Flags&net.FlagUp == 0 || iface.Flags&net.FlagLoopback != 0 {
			continue
		}
		addrs, err := iface.Addrs()
		if err != nil {
			continue
		}
		for _, a := range addrs {
			ipNet, ok := a.(*net.IPNet)
			if !ok {
				continue
			}
			if ip4 := ipNet.IP.To4(); ip4 != nil && IsUsbTetherInterface(iface.Name, ip4) {
				out = append(out, ip4)
			}
		}
	}
	return out
}

type usbTarget struct {
	addr       string
	remotePort int
}

type loopbackBridge struct {
	cancel context.CancelFunc
	ln     net.Listener
	target string
	done   chan struct{}
}

func startLoopbackBridge(target string) (*loopbackBridge, error) {
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		return nil, err
	}
	ctx, cancel := context.WithCancel(context.Background())
	b := &loopbackBridge{cancel: cancel, ln: ln, target: target, done: make(chan struct{})}
	go func() {
		defer close(b.done)
		var streams sync.WaitGroup
		defer streams.Wait()
		for {
			client, err := ln.Accept()
			if err != nil {
				return
			}
			streams.Add(1)
			go func() {
				defer streams.Done()
				spliceTCP(ctx, client, target)
			}()
		}
	}()
	return b, nil
}

func spliceTCP(ctx context.Context, client net.Conn, target string) {
	defer client.Close()
	dialer := net.Dialer{Timeout: 2 * time.Second}
	upstream, err := dialer.DialContext(ctx, "tcp4", target)
	if err != nil {
		return
	}
	defer upstream.Close()
	stop := context.AfterFunc(ctx, func() {
		_ = client.Close()
		_ = upstream.Close()
	})
	defer stop()
	if tc, ok := client.(*net.TCPConn); ok {
		_ = tc.SetNoDelay(true)
	}
	if tu, ok := upstream.(*net.TCPConn); ok {
		_ = tu.SetNoDelay(true)
	}
	done := make(chan struct{}, 2)
	go func() {
		_, _ = io.Copy(upstream, client)
		if tu, ok := upstream.(*net.TCPConn); ok {
			_ = tu.CloseWrite()
		}
		done <- struct{}{}
	}()
	go func() {
		_, _ = io.Copy(client, upstream)
		if tc, ok := client.(*net.TCPConn); ok {
			_ = tc.CloseWrite()
		}
		done <- struct{}{}
	}()
	<-done
	<-done
}

func (b *loopbackBridge) port() int {
	if b == nil || b.ln == nil {
		return 0
	}
	return b.ln.Addr().(*net.TCPAddr).Port
}

func (b *loopbackBridge) close() {
	if b == nil {
		return
	}
	b.cancel()
	_ = b.ln.Close()
	<-b.done
}

type adbRunnerFunc func(ctx context.Context, args ...string) ([]byte, error)

type usbWatcher struct {
	targetFn        func() usbTarget
	preferredSerial string
	adbAvailable    bool
	runADB          adbRunnerFunc
	tetherFn        func() []net.IP
	onTetherChange  func()
	pollInterval    time.Duration

	wake   chan struct{}
	cancel context.CancelFunc
	done   chan struct{}
	once   sync.Once

	mu           sync.Mutex
	bridge       *loopbackBridge
	mappedSerial string
	mappedRemote int
	mappedLocal  int
	prevTether   []string
	status       usbInfo
}

func newUSBWatcher(targetFn func() usbTarget, preferredSerial string, adbPath string, runADB adbRunnerFunc) *usbWatcher {
	available := adbPath != "" || runADB != nil
	if runADB == nil && adbPath != "" {
		runADB = func(ctx context.Context, args ...string) ([]byte, error) {
			return exec.CommandContext(ctx, adbPath, args...).Output()
		}
	}
	reason := "starting"
	if !available {
		reason = "adb_missing"
	}
	return &usbWatcher{
		targetFn:        targetFn,
		preferredSerial: preferredSerial,
		adbAvailable:    available,
		runADB:          runADB,
		tetherFn:        collectUSBTetherAddrs,
		pollInterval:    usbPollInterval,
		wake:            make(chan struct{}, 1),
		done:            make(chan struct{}),
		status: usbInfo{
			Enabled:      true,
			ADBAvailable: available,
			Reason:       reason,
		},
	}
}

func (w *usbWatcher) start(parent context.Context) {
	ctx, cancel := context.WithCancel(parent)
	w.cancel = cancel
	go w.loop(ctx)
}

func (w *usbWatcher) trigger() {
	select {
	case w.wake <- struct{}{}:
	default:
	}
}

func (w *usbWatcher) snapshot() usbInfo {
	w.mu.Lock()
	defer w.mu.Unlock()
	cp := w.status
	if len(w.status.Devices) > 0 {
		cp.Devices = append([]adbDevice(nil), w.status.Devices...)
	}
	if len(w.status.TetherAddrs) > 0 {
		cp.TetherAddrs = append([]string(nil), w.status.TetherAddrs...)
	}
	return cp
}

func (w *usbWatcher) loop(ctx context.Context) {
	defer close(w.done)
	w.reconcile(ctx)
	interval := w.pollInterval
	if interval <= 0 {
		interval = usbPollInterval
	}
	tick := time.NewTicker(interval)
	defer tick.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-w.wake:
			w.reconcile(ctx)
		case <-tick.C:
			w.reconcile(ctx)
		}
	}
}

// A device can reconnect or another ADB client can replace a reverse between
// polls. The ephemeral bridge port is part of the identity of our mapping.
func (w *usbWatcher) ownsMapping(ctx context.Context, serial string, remotePort, localPort int) bool {
	if !validSerial(serial) || remotePort < 1 || localPort < 1 || w.runADB == nil {
		return false
	}
	ctx, cancel := context.WithTimeout(ctx, 2*time.Second)
	defer cancel()
	out, err := w.runADB(ctx, "-s", serial, "reverse", "--list")
	if err != nil {
		return false
	}
	remote, local := "tcp:"+strconv.Itoa(remotePort), "tcp:"+strconv.Itoa(localPort)
	for _, line := range strings.Split(string(out), "\n") {
		fields := strings.Fields(line)
		if len(fields) == 3 && fields[1] == remote && fields[2] == local {
			return true
		}
	}
	return false
}

func (w *usbWatcher) removeMapping(ctx context.Context, serial string, remotePort, localPort int) {
	if !w.ownsMapping(ctx, serial, remotePort, localPort) {
		return
	}
	args, err := AdbReverseRemoveArgs(serial, remotePort)
	if err != nil {
		return
	}
	rctx, cancel := context.WithTimeout(ctx, 2*time.Second)
	defer cancel()
	_, _ = w.runADB(rctx, args...)
}

func (w *usbWatcher) reconcile(ctx context.Context) {
	var tethers []net.IP
	if w.tetherFn != nil {
		tethers = w.tetherFn()
	}
	tetherStrs := make([]string, 0, len(tethers))
	for _, ip := range tethers {
		tetherStrs = append(tetherStrs, ip.String())
	}
	slices.Sort(tetherStrs)
	w.mu.Lock()
	tetherChanged := !slices.Equal(w.prevTether, tetherStrs)
	if tetherChanged {
		w.prevTether = append([]string(nil), tetherStrs...)
	}
	cb := w.onTetherChange
	w.mu.Unlock()
	if tetherChanged && cb != nil {
		defer cb()
	}
	if !w.adbAvailable || w.runADB == nil {
		w.clearMapping(nil, tetherStrs, "adb_missing")
		return
	}
	dctx, cancel := context.WithTimeout(ctx, 2*time.Second)
	out, err := w.runADB(dctx, "devices")
	cancel()
	if err != nil {
		w.clearMapping(nil, tetherStrs, "adb_error")
		return
	}
	devs := ParseAdbDevices(string(out))
	plan := SelectUsbTransport(devs, w.preferredSerial, tethers)
	if !plan.UseADB {
		w.clearMapping(devs, tetherStrs, plan.Reason)
		return
	}
	target := w.targetFn()
	if target.addr == "" || target.remotePort < 1 || target.remotePort > 65535 {
		w.clearMapping(devs, tetherStrs, "no_listener")
		return
	}

	w.mu.Lock()
	curBridge := w.bridge
	oldSerial, oldRemote, oldLocal := w.mappedSerial, w.mappedRemote, w.mappedLocal
	w.mu.Unlock()

	if curBridge == nil || curBridge.target != target.addr {
		newBridge, berr := startLoopbackBridge(target.addr)
		if berr != nil {
			w.clearMapping(devs, tetherStrs, "bridge_error")
			return
		}
		if curBridge != nil {
			curBridge.close()
		}
		curBridge = newBridge
		w.mu.Lock()
		w.bridge = curBridge
		w.mu.Unlock()
	}
	localPort := curBridge.port()
	same := oldSerial == plan.Serial && oldRemote == target.remotePort && oldLocal == localPort
	if !same || !w.ownsMapping(ctx, oldSerial, oldRemote, oldLocal) {
		if !same {
			w.removeMapping(ctx, oldSerial, oldRemote, oldLocal)
		}
		args, err := AdbReverseArgs(plan.Serial, localPort, target.remotePort)
		if err != nil {
			w.clearMapping(devs, tetherStrs, "invalid_args")
			return
		}
		rctx, rcancel := context.WithTimeout(ctx, 2*time.Second)
		_, err = w.runADB(rctx, args...)
		rcancel()
		if err != nil {
			w.clearMapping(devs, tetherStrs, "reverse_failed")
			return
		}
		log.Printf("USB ADB tunnel active: %s tcp:%d -> %s (via 127.0.0.1:%d)", plan.Serial, target.remotePort, target.addr, localPort)
	}
	w.mu.Lock()
	w.mappedSerial = plan.Serial
	w.mappedRemote = target.remotePort
	w.mappedLocal = localPort
	w.status = usbInfo{
		Enabled:      true,
		Active:       true,
		ADBAvailable: true,
		Serial:       plan.Serial,
		RemotePort:   target.remotePort,
		Reason:       plan.Reason,
		Devices:      devs,
		TetherAddrs:  tetherStrs,
	}
	w.mu.Unlock()
}

func (w *usbWatcher) clearMapping(devs []adbDevice, tetherStrs []string, reason string) {
	w.mu.Lock()
	oldSerial, oldRemote, oldLocal := w.mappedSerial, w.mappedRemote, w.mappedLocal
	oldBridge := w.bridge
	w.mappedSerial = ""
	w.mappedRemote = 0
	w.mappedLocal = 0
	w.bridge = nil
	w.mu.Unlock()
	// Close the loopback splice before marking Active=false so in-flight USB
	// sockets disconnect cleanly instead of receiving a spurious HTTP 403.
	if oldBridge != nil {
		oldBridge.close()
	}
	if oldSerial != "" && oldRemote > 0 {
		w.removeMapping(context.Background(), oldSerial, oldRemote, oldLocal)
	}
	w.mu.Lock()
	w.status = usbInfo{
		Enabled:      true,
		Active:       false,
		ADBAvailable: w.adbAvailable,
		Reason:       reason,
		Devices:      devs,
		TetherAddrs:  tetherStrs,
	}
	w.mu.Unlock()
}

func (w *usbWatcher) close() {
	if w == nil {
		return
	}
	w.once.Do(func() {
		if w.cancel != nil {
			w.cancel()
		}
		<-w.done
		w.clearMapping(nil, nil, "disabled")
	})
}

func (s *relay) usbTarget() usbTarget {
	a, mobile := s.mobileSnapshot()
	if a != nil && mobile.Address != "" && mobile.Port > 0 {
		return usbTarget{addr: mobile.Address, remotePort: mobile.Port}
	}
	b := s.webBinding()
	if b.host != "" && b.port > 0 && !b.unavailable {
		return usbTarget{addr: b.host, remotePort: b.port}
	}
	return usbTarget{}
}

func (s *relay) initializeUSB(ctx context.Context, opts usbOptions) {
	s.usb.lifecycle.Lock()
	defer s.usb.lifecycle.Unlock()
	cfg := loadUSBConfig(s.configPath)
	enabled := cfg.Enabled
	serial := cfg.Serial
	locked := false
	if opts.enabled {
		enabled = true
	}
	if opts.serial != "" && validSerial(opts.serial) {
		serial = opts.serial
	}

	var w *usbWatcher
	s.usb.mu.Lock()
	s.usb.ctx = ctx
	s.usb.enabled = enabled
	s.usb.locked = locked
	s.usb.serial = serial
	if enabled {
		adbPath, _ := exec.LookPath("adb")
		w = newUSBWatcher(s.usbTarget, serial, adbPath, nil)
		w.onTetherChange = s.refreshMDNS
		s.usb.watcher = w
	}
	s.usb.mu.Unlock()
	if w != nil {
		w.start(ctx)
	}
}

func (s *relay) usbActive() bool {
	s.usb.mu.Lock()
	w := s.usb.watcher
	s.usb.mu.Unlock()
	return w != nil && w.snapshot().Active
}

func (s *relay) usbInfo() usbInfo {
	s.usb.mu.Lock()
	enabled := s.usb.enabled
	locked := s.usb.locked
	serial := s.usb.serial
	w := s.usb.watcher
	s.usb.mu.Unlock()
	if w != nil {
		info := w.snapshot()
		info.SelectedSerial = serial
		info.Enabled = enabled
		info.Locked = locked
		if info.Serial == "" && serial != "" {
			info.Serial = serial
		}
		return info
	}
	_, err := exec.LookPath("adb")
	tethers := collectUSBTetherAddrs()
	tetherStrs := make([]string, 0, len(tethers))
	for _, ip := range tethers {
		tetherStrs = append(tetherStrs, ip.String())
	}
	slices.Sort(tetherStrs)
	return usbInfo{
		Enabled:        enabled,
		Active:         false,
		Locked:         locked,
		ADBAvailable:   err == nil,
		Serial:         serial,
		SelectedSerial: serial,
		Reason:         "disabled",
		TetherAddrs:    tetherStrs,
	}
}

func (s *relay) usbTetherIPs() []net.IP {
	s.usb.mu.Lock()
	w := s.usb.watcher
	s.usb.mu.Unlock()
	if w != nil {
		snap := w.snapshot()
		out := make([]net.IP, 0, len(snap.TetherAddrs))
		for _, raw := range snap.TetherAddrs {
			if ip := net.ParseIP(raw); ip != nil {
				out = append(out, ip)
			}
		}
		return out
	}
	return collectUSBTetherAddrs()
}

func (s *relay) availableIPs() []string {
	out := make([]string, 0, len(s.ips)+2)
	seen := make(map[string]bool, len(s.ips)+2)
	for _, raw := range s.ips {
		if raw != "" && !seen[raw] {
			seen[raw] = true
			out = append(out, raw)
		}
	}
	for _, ip := range s.usbTetherIPs() {
		addr := ip.String()
		if addr != "" && !seen[addr] {
			seen[addr] = true
			out = append(out, addr)
		}
	}
	return out
}

func (s *relay) refreshUSB() {
	s.usb.mu.Lock()
	w := s.usb.watcher
	s.usb.mu.Unlock()
	if w != nil {
		w.trigger()
	}
}

func (s *relay) closeUSB() {
	s.usb.lifecycle.Lock()
	defer s.usb.lifecycle.Unlock()
	s.usb.mu.Lock()
	w := s.usb.watcher
	s.usb.watcher = nil
	s.usb.mu.Unlock()
	if w != nil {
		w.close()
	}
}

func (s *relay) changeUSB(w http.ResponseWriter, r *http.Request) {
	s.usb.lifecycle.Lock()
	defer s.usb.lifecycle.Unlock()
	if !s.pairingCurrent() {
		http.Error(w, "pairing unavailable", http.StatusServiceUnavailable)
		return
	}
	q := r.URL.Query()
	enabledRaw := strings.TrimSpace(q.Get("enabled"))
	serialRaw := strings.TrimSpace(q.Get("serial"))
	if serialRaw != "" && !validSerial(serialRaw) {
		http.Error(w, "invalid serial", http.StatusBadRequest)
		return
	}

	s.usb.mu.Lock()
	if s.usb.locked {
		s.usb.mu.Unlock()
		http.Error(w, "USB mode locked", http.StatusConflict)
		return
	}
	enabled := s.usb.enabled
	if enabledRaw != "" {
		enabled = enabledRaw == "1" || strings.EqualFold(enabledRaw, "true")
	}
	serial := s.usb.serial
	if q.Has("serial") {
		serial = serialRaw
	}
	cfg := usbConfig{Enabled: enabled, Serial: serial}
	if err := saveUSBConfig(s.configPath, cfg); err != nil {
		s.usb.mu.Unlock()
		http.Error(w, "could not save USB setting", http.StatusServiceUnavailable)
		return
	}
	old := s.usb.watcher
	s.usb.watcher = nil
	s.usb.enabled = enabled
	s.usb.serial = serial
	ctx := s.usb.ctx
	var next *usbWatcher
	if enabled && ctx != nil {
		adbPath, _ := exec.LookPath("adb")
		next = newUSBWatcher(s.usbTarget, serial, adbPath, nil)
		next.onTetherChange = s.refreshMDNS
		s.usb.watcher = next
	}
	s.usb.mu.Unlock()

	if old != nil {
		old.close()
	}
	if next != nil {
		next.start(ctx)
		// Brief best-effort settle so immediate UI reply reflects connected state.
		deadline := time.Now().Add(300 * time.Millisecond)
		for time.Now().Before(deadline) {
			if st := next.snapshot(); st.Reason != "starting" {
				break
			}
			time.Sleep(15 * time.Millisecond)
		}
	}
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(s.usbInfo())
}
