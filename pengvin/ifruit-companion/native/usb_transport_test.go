// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"context"
	"crypto/x509"
	"encoding/json"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"
)

func TestParseAdbDevicesAndSelect(t *testing.T) {
	sample := "List of devices attached\r\n" +
		"* daemon started successfully\r\n" +
		"R5CW123456\tdevice\r\n" +
		"OLD999\tunauthorized\r\n"
	devs := ParseAdbDevices(sample)
	if len(devs) != 2 {
		t.Fatalf("expected 2 devices, got %+v", devs)
	}
	plan := SelectUsbTransport(devs, "", nil)
	if !plan.UseADB || plan.Serial != "R5CW123456" {
		t.Fatalf("unexpected plan: %+v", plan)
	}

	multi := []adbDevice{{Serial: "A", State: "device"}, {Serial: "B", State: "device"}}
	if p := SelectUsbTransport(multi[:1], "B", nil); p.UseADB || p.Reason != "selected_unavailable" {
		t.Fatalf("must wait for selected device B, got %+v", p)
	}
	if p := SelectUsbTransport(multi, "", nil); p.UseADB || p.Reason != "multiple_devices" {
		t.Fatalf("expected ambiguity refusal, got %+v", p)
	}
	if p := SelectUsbTransport(multi, "B", nil); !p.UseADB || p.Serial != "B" {
		t.Fatalf("expected preferred serial B, got %+v", p)
	}
	if p := SelectUsbTransport([]adbDevice{{Serial: "X", State: "unauthorized"}}, "", nil); p.UseADB || p.Reason != "unauthorized" {
		t.Fatalf("expected unauthorized state, got %+v", p)
	}
}

func TestAdbReverseArgsAndTetherInterfaces(t *testing.T) {
	args, err := AdbReverseArgs("R5CW123456", 9768, 9768)
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	want := []string{"-s", "R5CW123456", "reverse", "--no-rebind", "tcp:9768", "tcp:9768"}
	if !slices.Equal(args, want) {
		t.Fatalf("got %v, want %v", args, want)
	}
	if _, err := AdbReverseArgs("", 9768, 9768); err == nil {
		t.Fatal("expected empty serial error")
	}
	if _, err := AdbReverseRemoveArgs("R5CW123456", 0); err == nil {
		t.Fatal("expected invalid port error")
	}
	if !IsUsbTetherInterface("usb0", net.ParseIP("192.168.42.10")) {
		t.Fatal("expected usb0 private IPv4 to match")
	}
	if !IsUsbTetherInterface("enp0s20f0u2", net.ParseIP("10.0.0.5")) {
		t.Fatal("expected enp*u* private IPv4 to match")
	}
	if IsUsbTetherInterface("usb0", net.ParseIP("8.8.8.8")) {
		t.Fatal("expected public IP to be rejected")
	}
	if IsUsbTetherInterface("wlan0", net.ParseIP("192.168.1.5")) {
		t.Fatal("expected wlan0 to be rejected")
	}
}

func TestTLSCertIncludesLoopbackSAN(t *testing.T) {
	dir := t.TempDir()
	cfg, err := ensureSelfSignedTLS(dir, []string{"192.168.2.37"})
	if err != nil {
		t.Fatalf("ensureSelfSignedTLS: %v", err)
	}
	leaf, err := x509.ParseCertificate(cfg.Certificates[0].Certificate[0])
	if err != nil {
		t.Fatalf("parse leaf: %v", err)
	}
	found := false
	for _, ip := range leaf.IPAddresses {
		if ip.Equal(net.ParseIP("127.0.0.1")) {
			found = true
			break
		}
	}
	if !found {
		t.Fatalf("expected 127.0.0.1 SAN in leaf cert, got %v", leaf.IPAddresses)
	}
}

func TestUSBWatcherLifecycleAndPortChange(t *testing.T) {
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	go func() {
		for {
			c, err := ln.Accept()
			if err != nil {
				return
			}
			go func(conn net.Conn) {
				defer conn.Close()
				_, _ = io.Copy(conn, conn)
			}(c)
		}
	}()

	var mu sync.Mutex
	adbOut := "List of devices attached\nSER1\tdevice\n"
	var cmds []string
	var lastLocalPort int
	var mapping string
	runner := func(_ context.Context, args ...string) ([]byte, error) {
		mu.Lock()
		defer mu.Unlock()
		cmds = append(cmds, strings.Join(args, " "))
		if len(args) == 1 && args[0] == "devices" {
			return []byte(adbOut), nil
		}
		switch {
		case len(args) == 4 && args[3] == "--list":
			return []byte(mapping), nil
		case len(args) == 5 && args[3] == "--remove":
			mapping = ""
		case len(args) == 6 && args[3] == "--no-rebind":
			mapping = "UsbFfs " + args[4] + " " + args[5] + "\r\n"
			lastLocalPort, _ = strconv.Atoi(strings.TrimPrefix(args[5], "tcp:"))
		default:
			t.Errorf("unexpected ADB command: %v", args)
		}
		return nil, nil
	}

	var tmu sync.Mutex
	curTarget := usbTarget{addr: ln.Addr().String(), remotePort: 53317}
	w := newUSBWatcher(func() usbTarget {
		tmu.Lock()
		defer tmu.Unlock()
		return curTarget
	}, "", "adb", runner)
	w.tetherFn = func() []net.IP { return nil }
	w.pollInterval = 200 * time.Millisecond
	w.start(context.Background())

	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if st := w.snapshot(); st.Active && st.Serial == "SER1" && st.RemotePort == 53317 {
			break
		}
		time.Sleep(15 * time.Millisecond)
	}
	st := w.snapshot()
	if !st.Active || st.Serial != "SER1" || st.RemotePort != 53317 {
		t.Fatalf("expected active SER1:53317, got %+v", st)
	}

	// Verify real TCP traffic flows through the loopback splice.
	mu.Lock()
	lp := lastLocalPort
	mu.Unlock()
	conn, err := net.DialTimeout("tcp4", "127.0.0.1:"+strconv.Itoa(lp), time.Second)
	if err != nil {
		t.Fatalf("dial loopback bridge: %v", err)
	}
	_, _ = conn.Write([]byte("ping"))
	buf := make([]byte, 4)
	if _, err := io.ReadFull(conn, buf); err != nil || string(buf) != "ping" {
		_ = conn.Close()
		t.Fatalf("loopback echo failed: %q err=%v", buf, err)
	}
	_ = conn.Close()

	// Port change should remove old reverse mapping and add new one.
	tmu.Lock()
	curTarget.remotePort = 54444
	tmu.Unlock()
	w.trigger()
	deadline = time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if st := w.snapshot(); st.RemotePort == 54444 {
			break
		}
		time.Sleep(15 * time.Millisecond)
	}
	if w.snapshot().RemotePort != 54444 {
		t.Fatalf("expected port updated to 54444, got %+v", w.snapshot())
	}

	// Multiple devices without preferred serial must deactivate & remove mapping.
	mu.Lock()
	adbOut = "List of devices attached\nSER1\tdevice\nSER2\tdevice\n"
	mu.Unlock()
	w.trigger()
	deadline = time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if st := w.snapshot(); !st.Active && st.Reason == "multiple_devices" {
			break
		}
		time.Sleep(15 * time.Millisecond)
	}
	if st := w.snapshot(); st.Active || st.Reason != "multiple_devices" {
		t.Fatalf("expected multiple_devices refusal, got %+v", st)
	}

	// Close must never call kill-server.
	w.close()
	mu.Lock()
	defer mu.Unlock()
	sawAdd53317 := false
	sawRm53317 := false
	sawRm54444 := false
	for _, c := range cmds {
		if strings.Contains(c, "kill-server") {
			t.Fatalf("must never invoke adb kill-server: %s", c)
		}
		if strings.Contains(c, "-s SER1 reverse --no-rebind tcp:53317 tcp:") {
			sawAdd53317 = true
		}
		if c == "-s SER1 reverse --remove tcp:53317" {
			sawRm53317 = true
		}
		if c == "-s SER1 reverse --remove tcp:54444" {
			sawRm54444 = true
		}
	}
	if !sawAdd53317 || !sawRm53317 || !sawRm54444 {
		t.Fatalf("missing expected reverse lifecycle commands: %v", cmds)
	}
}

func TestUSBAdminEndpointCSRFAndPersistence(t *testing.T) {
	// This test toggles a real watcher. Never touch a developer's ADB server.
	t.Setenv("PATH", t.TempDir())
	cfgPath := filepath.Join(t.TempDir(), "companion.json")
	if err := os.WriteFile(cfgPath, []byte(`{"token":"0123456789abcdef","pin":"123456"}`), 0o600); err != nil {
		t.Fatal(err)
	}
	s := &relay{configPath: cfgPath, local: "127.0.0.1:18767", creds: credentials{Token: "0123456789abcdef", PIN: "123456"}}
	s.usb.ctx = context.Background()
	defer s.closeUSB()

	// Missing CSRF header rejected.
	bad := httptest.NewRequest("POST", "http://127.0.0.1:18767/usb?enabled=1", nil)
	bad.Host = s.local
	bw := httptest.NewRecorder()
	s.admin(bw, bad)
	if bw.Code != http.StatusForbidden {
		t.Fatalf("expected 403 without CSRF headers, got %d", bw.Code)
	}

	// Valid POST persists serial & enabled state.
	req := httptest.NewRequest("POST", "http://127.0.0.1:18767/usb?enabled=1&serial=TEST123", nil)
	req.Host = s.local
	req.Header.Set("Origin", "http://"+s.local)
	req.Header.Set("X-iFruit-Setup", "1")
	rw := httptest.NewRecorder()
	s.admin(rw, req)
	if rw.Code != http.StatusOK {
		t.Fatalf("expected 200, got %d: %s", rw.Code, rw.Body.String())
	}
	var info usbInfo
	if err := json.Unmarshal(rw.Body.Bytes(), &info); err != nil {
		t.Fatal(err)
	}
	if !info.Enabled || info.Serial != "TEST123" {
		t.Fatalf("unexpected info: %+v", info)
	}
	loaded := loadUSBConfig(cfgPath)
	if !loaded.Enabled || loaded.Serial != "TEST123" {
		t.Fatalf("expected persisted usb config, got %+v", loaded)
	}
}

func TestAndroidAllowedHostForUSB(t *testing.T) {
	r := &relay{}
	a := &androidRelay{parent: r, public: "192.168.2.37:53317"}
	if !a.allowedHost("192.168.2.37:53317") {
		t.Fatal("must allow primary LAN host")
	}
	if a.allowedHost("127.0.0.1:53317") {
		t.Fatal("must reject 127.0.0.1 when USB watcher is inactive")
	}
	if a.allowedHost("evil.example:53317") {
		t.Fatal("must reject arbitrary host")
	}
	w := newUSBWatcher(func() usbTarget { return usbTarget{} }, "S", "", nil)
	w.status.Active = true
	r.usb.watcher = w
	if !a.allowedHost("127.0.0.1:53317") {
		t.Fatal("must allow 127.0.0.1:<port> when USB watcher is active")
	}
	if a.allowedHost("127.0.0.1:9999") {
		t.Fatal("must reject mismatched loopback port even when USB is active")
	}
}

func TestUSBTetherChangeNotifiesAndAdvertisesInAvailableIPs(t *testing.T) {
	notified := 0
	tetherIP := net.ParseIP("192.168.42.10")
	w := newUSBWatcher(func() usbTarget { return usbTarget{} }, "", "", func(ctx context.Context, args ...string) ([]byte, error) {
		return []byte("List of devices attached\n"), nil
	})
	w.tetherFn = func() []net.IP { return []net.IP{tetherIP} }
	w.onTetherChange = func() { notified++ }

	w.reconcile(context.Background())
	if notified != 1 {
		t.Fatalf("expected 1 tether notification, got %d", notified)
	}
	// Repeating identical tether list must not spam refresh.
	w.reconcile(context.Background())
	if notified != 1 {
		t.Fatalf("expected unchanged tether list to not notify, got %d", notified)
	}

	r := &relay{ips: []string{"192.168.1.50"}}
	r.usb.watcher = w
	avail := r.availableIPs()
	if len(avail) != 2 || avail[0] != "192.168.1.50" || avail[1] != "192.168.42.10" {
		t.Fatalf("unexpected availableIPs: %v", avail)
	}
	snap := w.snapshot()
	if snap.Reason != "tether_only" || len(snap.TetherAddrs) != 1 || snap.TetherAddrs[0] != "192.168.42.10" {
		t.Fatalf("unexpected tether-only snapshot: %+v", snap)
	}
}

func TestBridgeCloseDisconnectsOpenStream(t *testing.T) {
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	bridge, err := startLoopbackBridge(ln.Addr().String())
	if err != nil {
		t.Fatal(err)
	}
	defer bridge.close()
	client, err := net.DialTimeout("tcp4", bridge.ln.Addr().String(), time.Second)
	if err != nil {
		t.Fatal(err)
	}
	defer client.Close()
	ln.(*net.TCPListener).SetDeadline(time.Now().Add(time.Second))
	host, err := ln.Accept()
	if err != nil {
		t.Fatal(err)
	}
	defer host.Close()
	bridge.close()
	for _, c := range []net.Conn{client, host} {
		c.SetReadDeadline(time.Now().Add(500 * time.Millisecond))
		if _, err := c.Read(make([]byte, 1)); err != io.EOF {
			t.Errorf("expected closed USB stream, got %v", err)
		}
	}
}

func TestUSBWatcherDoesNotRemoveReplacedTunnel(t *testing.T) {
	var mapping string
	runner := func(_ context.Context, args ...string) ([]byte, error) {
		switch {
		case args[0] == "devices":
			return []byte("SER1\tdevice\n"), nil
		case args[3] == "--list":
			return []byte(mapping), nil
		case args[3] == "--remove":
			t.Error("removed another program's tunnel")
		case args[3] == "--no-rebind":
			if mapping != "" {
				return nil, io.ErrClosedPipe
			}
			mapping = "UsbFfs " + args[4] + " " + args[5] + "\n"
		default:
			t.Errorf("unsafe reverse command: %v", args)
		}
		return nil, nil
	}
	w := newUSBWatcher(func() usbTarget { return usbTarget{"127.0.0.1:9768", 9768} }, "", "", runner)
	w.tetherFn = nil
	ctx := context.Background()
	defer w.clearMapping(nil, nil, "disabled")
	w.reconcile(ctx)
	if !w.snapshot().Active {
		t.Fatal("expected initial mapping")
	}
	// A brief unplug can drop the mapping between two device polls.
	mapping = ""
	w.reconcile(ctx)
	if mapping == "" || !w.snapshot().Active {
		t.Error("missing tunnel not restored")
	}
	mapping = "UsbFfs tcp:9768 tcp:1\n"
	w.reconcile(ctx)
	if w.snapshot().Active {
		t.Error("claimed a replacement mapping")
	}
}
