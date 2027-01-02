// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"context"
	"crypto/tls"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"net/netip"
	"os"
	"os/exec"
	"os/signal"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"
)

const maxClients = 32

var tailnet = netip.MustParsePrefix("100.64.0.0/10")

func private(ip netip.Addr) bool {
	return ip.Is4() && (ip.IsPrivate() || tailnet.Contains(ip) || ip == netip.MustParseAddr("127.0.0.1"))
}

var (
	setupState struct {
		sync.Mutex
		localURL string
	}
	virtualIfPrefixes = []string{
		"docker", "veth", "br-", "virbr", "vbox", "vmware", "vmnet",
		"hyper-v", "vethernet", "wsl", "podman", "cni", "flannel",
		"loopback", "bluetooth", "npcap", "pseudo", "hamachi",
		"zerotier", "openvpn", "nordlynx", "wg", "utun",
	}
)

func setActiveLocalURL(url string) {
	setupState.Lock()
	setupState.localURL = url
	setupState.Unlock()
}

func activeLocalURL() string {
	setupState.Lock()
	defer setupState.Unlock()
	return setupState.localURL
}

func isTailscaleInterface(name string) bool {
	n := strings.ToLower(name)
	return strings.Contains(n, "tailscale") || strings.HasPrefix(n, "ts")
}

func isVirtualInterface(name string) bool {
	if isTailscaleInterface(name) {
		return false
	}
	n := strings.ToLower(name)
	for _, p := range virtualIfPrefixes {
		if strings.HasPrefix(n, p) || strings.Contains(n, p) {
			return true
		}
	}
	return false
}

func isLocalPrivateIP(addr string) bool {
	ip, err := netip.ParseAddr(strings.TrimSpace(addr))
	if err != nil {
		return false
	}
	ip = ip.Unmap()
	if !private(ip) || ip.IsLoopback() {
		return false
	}
	ifs, _ := net.Interfaces()
	for _, i := range ifs {
		if i.Flags&net.FlagUp == 0 {
			continue
		}
		list, _ := i.Addrs()
		for _, a := range list {
			if p, err := netip.ParsePrefix(a.String()); err == nil && p.Addr().Unmap() == ip {
				return true
			}
		}
	}
	return false
}

// Prefer the LAN used by the default route, then other private adapters.
// UDP connect selects a route without sending any packets.
func addresses(explicit string) []string {
	if explicit != "" {
		ip, err := netip.ParseAddr(explicit)
		if err == nil && private(ip) {
			return []string{explicit}
		}
		return nil
	}
	var ips []string
	seen := map[string]bool{}
	add := func(ip netip.Addr) {
		ip = ip.Unmap()
		if private(ip) && !ip.IsLoopback() && !seen[ip.String()] {
			ips = append(ips, ip.String())
			seen[ip.String()] = true
		}
	}
	if c, err := net.Dial("udp4", "192.0.2.1:9"); err == nil {
		add(c.LocalAddr().(*net.UDPAddr).AddrPort().Addr())
		c.Close()
	}
	ifs, _ := net.Interfaces()
	for _, i := range ifs {
		if i.Flags&net.FlagUp == 0 {
			continue
		}
		virtual := isVirtualInterface(i.Name)
		list, _ := i.Addrs()
		for _, a := range list {
			if p, err := netip.ParsePrefix(a.String()); err == nil {
				ip := p.Addr().Unmap()
				if virtual && !tailnet.Contains(ip) {
					continue
				}
				add(ip)
			}
		}
	}
	return ips
}

func endpoint(ip string, port int) string { return net.JoinHostPort(ip, strconv.Itoa(port)) }

// Never send a probe credential, follow redirects or override an unrelated listener.
func existing(addr string, useTLS ...bool) bool {
	scheme := "http"
	tr := &http.Transport{DisableKeepAlives: true}
	if len(useTLS) > 0 && useTLS[0] {
		scheme = "https"
		tr.TLSClientConfig = &tls.Config{InsecureSkipVerify: true}
	}
	c := http.Client{Timeout: 600 * time.Millisecond, Transport: tr, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	resp, err := c.Get(scheme + "://" + addr + "/")
	if err != nil {
		return false
	}
	defer resp.Body.Close()
	data, err := io.ReadAll(io.LimitReader(resp.Body, int64(len(web)+1)))
	return err == nil && resp.StatusCode == 200 && bytes.Equal(data, web)
}

func bind(ips []string, port int, useTLS ...bool) (net.Listener, bool, error) {
	tlsOn := len(useTLS) > 0 && useTLS[0]
	for _, ip := range ips {
		if existing(endpoint(ip, port), tlsOn) {
			// Keep an existing service in charge of the normal port. The extra
			// listener hosts the short-lived setup flow and web client.
			l, err := net.Listen("tcp4", endpoint(ip, 0))
			return l, true, err
		}
	}
	if len(ips) == 0 {
		return nil, false, errors.New("no private IPv4 address available")
	}
	l, err := net.Listen("tcp4", endpoint(ips[0], port))
	return l, false, err
}

func openBrowser(url string) {
	var cmd *exec.Cmd
	if runtime.GOOS == "windows" {
		cmd = exec.Command("rundll32.exe", "url.dll,FileProtocolHandler", url)
	} else {
		cmd = exec.Command("xdg-open", url)
	}
	if err := cmd.Run(); err != nil {
		log.Printf("Open %s to pair", url)
	}
}

// Bound concurrency including upgraded WebSockets, and apply a rolling write
// deadline instead of a wall-clock cutoff on long-lived streams.
type connections struct {
	sync.Mutex
	open   map[*client]bool
	closed bool
}

func (cs *connections) closeAll() {
	cs.Lock()
	cs.closed = true
	open := cs.open
	cs.open = nil
	cs.Unlock()
	for c := range open {
		c.Close()
	}
}

type limited struct {
	clients *connections
	net.Listener
	slots chan struct{}
}
type client struct {
	net.Conn
	secure bool
	flow   atomic.Pointer[cameraFlow]
	free   func()
	once   sync.Once
}

func (c *client) Close() error { c.once.Do(c.free); return c.Conn.Close() }
func (c *client) Write(data []byte) (int, error) {
	begin := time.Now()
	c.SetWriteDeadline(begin.Add(15 * time.Second))
	n, err := c.Conn.Write(data)
	if f := c.flow.Load(); f != nil {
		f.wrote(n, begin, time.Now())
	}
	return n, err
}
func (l limited) Accept() (net.Conn, error) {
	for {
		c, err := l.Listener.Accept()
		if err != nil {
			return nil, err
		}
		select {
		case l.slots <- struct{}{}:
			cl := &client{Conn: c}
			cs := l.clients
			cl.free = func() { <-l.slots; cs.Lock(); delete(cs.open, cl); cs.Unlock() }
			cs.Lock()
			if cs.closed {
				cs.Unlock()
				cl.Close()
				return nil, net.ErrClosed
			}
			cs.open[cl] = true
			cs.Unlock()
			return cl, nil
		default:
			c.Close()
		}
	}
}

type clientKey struct{}

func serve(l net.Listener, h http.Handler) error {
	return serveWithTLS(l, nil, h)
}

func serveWithTLS(l net.Listener, tlsCfg *tls.Config, h http.Handler) error {
	srv := &http.Server{Handler: h, ReadHeaderTimeout: 5 * time.Second, ReadTimeout: 10 * time.Second, IdleTimeout: 15 * time.Second, MaxHeaderBytes: 16 << 10, ErrorLog: log.New(io.Discard, "", 0)}
	srv.ConnContext = func(ctx context.Context, c net.Conn) context.Context {
		socket := streamClient(c)
		if socket != nil {
			socket.secure = tlsCfg != nil
		}
		return context.WithValue(ctx, clientKey{}, socket)
	}
	cs := &connections{open: make(map[*client]bool)}
	defer cs.closeAll()
	var ln net.Listener = limited{cs, l, make(chan struct{}, maxClients)}
	if tlsCfg != nil {
		ln = tls.NewListener(ln, tlsCfg)
	}
	return srv.Serve(ln)
}

const companionVersion = "1.1.1"

func main() {
	version := flag.Bool("version", false, "print the iFruit Companion version")
	config := flag.String("config", "", "game pairing JSON")
	socket := flag.String("socket", "", "PengVIn Unix socket")
	vodka := flag.Int("vodka-port", 8769, "Vodka loopback port")
	address := flag.String("address", os.Getenv("IFRUIT_ADDRESS"), "private IPv4 address (LAN or Tailscale)")
	tlsMode := flag.String("tls-mode", os.Getenv("IFRUIT_TLS"), "TLS mode: http, lan_https, or tailscale")
	port := flag.Int("port", defaultWebPort, "phone port")
	local := flag.Int("desktop-port", 18767, "desktop loopback port")
	noMDNS := flag.Bool("no-mdns", os.Getenv("IFRUIT_NO_MDNS") == "1", "disable LAN mDNS discovery responder")
	usbFlag := flag.Bool("usb", os.Getenv("IFRUIT_USB") == "1", "enable opt-in ADB USB loopback tunnel")
	usbSerial := flag.String("usb-serial", os.Getenv("IFRUIT_USB_SERIAL"), "preferred ADB serial for USB tunnel")
	telemetryFlag := flag.Bool("telemetry", os.Getenv("IFRUIT_TELEMETRY") == "1", "enable opt-in local read-only telemetry feed")
	telemetryAddr := flag.String("telemetry-addr", envOrDefault("IFRUIT_TELEMETRY_ADDR", "127.0.0.1:8771"), "telemetry HTTP bind address")
	telemetryBodies := flag.Bool("telemetry-include-bodies", os.Getenv("IFRUIT_TELEMETRY_INCLUDE_BODIES") == "1", "include notice message bodies in telemetry (redacted by default)")
	telemetryToken := flag.String("telemetry-token", os.Getenv("IFRUIT_TELEMETRY_TOKEN"), "optional bearer token (required for non-loopback telemetry bind)")
	telemetryWebhook := flag.String("telemetry-webhook", os.Getenv("IFRUIT_TELEMETRY_WEBHOOK"), "optional https or loopback http webhook URL for discrete state transitions")
	managed := flag.Bool("managed", false, "exit when the game closes stdin")
	flag.Parse()
	if *version {
		fmt.Println(companionVersion)
		return
	}
	if *managed {
		go func() { io.Copy(io.Discard, os.Stdin); os.Exit(0) }()
	}
	editable := *managed
	telemetryFlagSet := false
	flag.Visit(func(f *flag.Flag) {
		if f.Name == "port" {
			editable = false
		}
		if strings.HasPrefix(f.Name, "telemetry") {
			telemetryFlagSet = true
		}
	})
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	if err := runRelayWithOptions(ctx, *config, *socket, *vodka, *address, *tlsMode, *port, *local, editable, *noMDNS, usbOptions{enabled: *usbFlag, serial: *usbSerial}, telemetryOptions{
		enabled:       *telemetryFlag,
		bindAddr:      *telemetryAddr,
		includeBodies: *telemetryBodies,
		token:         *telemetryToken,
		webhookURL:    *telemetryWebhook,
		flagSet:       telemetryFlagSet,
	}); err != nil && !errors.Is(err, context.Canceled) {
		log.Fatal(err)
	}
}

func envOrDefault(key, fallback string) string {
	if v := strings.TrimSpace(os.Getenv(key)); v != "" {
		return v
	}
	return fallback
}

func readCredentials(path string) (credentials, error) {
	var c credentials
	data, err := os.ReadFile(path)
	if err != nil {
		return credentials{}, err
	}
	if json.Unmarshal(data, &c) != nil || len(c.Token) < 16 || c.PIN == "" {
		return credentials{}, errors.New("invalid game config")
	}
	return c, nil
}

func runRelayWithTLS(ctx context.Context, path, socket string, vodka int, address, tlsFlag string, port, local int, editable bool, noMDNS ...bool) error {
	disableMDNS := len(noMDNS) > 0 && noMDNS[0]
	return runRelayWithOptions(ctx, path, socket, vodka, address, tlsFlag, port, local, editable, disableMDNS, usbOptions{})
}

func runRelayWithOptions(ctx context.Context, path, socket string, vodka int, address, tlsFlag string, port, local int, editable bool, disableMDNS bool, usbOpts usbOptions, telOpts ...telemetryOptions) error {
	creds, err := readCredentials(path)
	if err != nil {
		return err
	}
	s := &relay{creds: creds, configPath: path}
	if !validAPK(apk) {
		return errors.New("APK digest mismatch")
	}
	admin, err := net.Listen("tcp4", endpoint("127.0.0.1", local))
	if err != nil {
		return fmt.Errorf("desktop listener: %w", err)
	}
	defer admin.Close()
	ips := addresses(address)
	networkFile := path + ".address"
	choices := ips
	if address == "" {
		if selected, err := os.ReadFile(networkFile); err == nil {
			sel := strings.TrimSpace(string(selected))
			if slices.Contains(ips, sel) || isLocalPrivateIP(sel) {
				choices = []string{sel}
			}
		}
	}
	mode := resolveTLSMode(path, tlsFlag)
	var tlsCfg *tls.Config
	var tsDomain string
	certDir := certDirForConfig(path)
	switch mode {
	case tlsModeLAN:
		certIPs := append(append([]string(nil), ips...), choices...)
		cfg, terr := ensureSelfSignedTLS(certDir, certIPs)
		if terr != nil {
			log.Printf("LAN HTTPS unavailable (%v); falling back to HTTP", terr)
			mode = tlsModeHTTP
		} else {
			tlsCfg = cfg
		}
	case tlsModeTailscale:
		cfg, domain, terr := ensureTailscaleTLS(certDir)
		if terr != nil {
			log.Printf("Tailscale HTTPS unavailable (%v); falling back to HTTP", terr)
			mode = tlsModeHTTP
		} else {
			tlsCfg = cfg
			tsDomain = domain
		}
	default:
		mode = tlsModeHTTP
	}
	useTLS := tlsCfg != nil
	s.browser.editable = editable
	s.browser.tlsConfig = tlsCfg
	s.browser.done = make(chan error, 2)
	s.tsDomain = tsDomain
	initial, err := s.bindWeb(choices, port, s.mobileOverride(os.Getenv("IFRUIT_ANDROID_PORT")))
	if err != nil {
		return err
	}
	s.browser.current.Store(initial)
	defer func() { s.browser.current.Load().close() }()
	s.public = initial.address
	s.local = admin.Addr().String()
	// Preserve the Android default even as the managed web port moves.
	s.port = port
	if port == 0 {
		s.port = initial.port
	}
	s.scheme = "http"
	if useTLS {
		s.scheme = "https"
	}
	s.tlsMode = mode
	setActiveLocalURL("http://" + s.local + "/")
	defer setActiveLocalURL("")

	upstreamNet, upstreamAddr := "tcp4", endpoint("127.0.0.1", vodka)
	if socket != "" {
		upstreamNet, upstreamAddr = "unix", socket
	}
	s.connect(upstreamNet, upstreamAddr)
	ip, _, _ := net.SplitHostPort(initial.address)
	s.ips = ips
	marker := path + ".paired"
	change := make(chan struct{}, 1)
	triggerRestart := func() {
		select {
		case change <- struct{}{}:
		default:
		}
	}
	s.onUnpair = func() {
		_ = os.Remove(marker)
		triggerRestart()
	}
	s.unpair = func() error {
		dial := net.Dialer{Timeout: 2 * time.Second}
		tr := &http.Transport{
			DialContext: func(cctx context.Context, _, _ string) (net.Conn, error) {
				return dial.DialContext(cctx, upstreamNet, upstreamAddr)
			},
			DisableKeepAlives: true,
		}
		defer tr.CloseIdleConnections()
		req, err := http.NewRequest("POST", "http://"+s.webBinding().address+"/api/unpair", nil)
		if err != nil {
			return err
		}
		req.Header.Set("Authorization", "Bearer "+s.creds.Token+":"+s.creds.PIN)
		resp, err := (&http.Client{Timeout: 3 * time.Second, Transport: tr}).Do(req)
		if err != nil {
			return err
		}
		defer resp.Body.Close()
		if err := checkUnpair(resp); err != nil {
			return err
		}
		s.webBinding().qr.invalidate()
		_ = os.Remove(marker)
		time.AfterFunc(150*time.Millisecond, triggerRestart)
		return nil
	}
	s.choose = func(selected string) error {
		selected = strings.TrimSpace(selected)
		if !slices.Contains(ips, selected) && !isLocalPrivateIP(selected) {
			return errors.New("unavailable address")
		}
		if err := os.WriteFile(networkFile, []byte(selected), 0600); err != nil {
			return err
		}
		triggerRestart()
		return nil
	}
	s.chooseTLS = func(selected string) error {
		m := normalizeTLSMode(selected)
		if m == "" {
			return errors.New("invalid TLS mode")
		}
		if err := saveTLSMode(path, m); err != nil {
			return err
		}
		triggerRestart()
		return nil
	}
	if initial.unavailable {
		log.Printf("Desktop setup http://%s • web unavailable", s.local)
	} else {
		log.Printf("Desktop setup http://%s • phone %s", s.local, s.origin())
	}
	remembered := s.initializeMobile(ctx, ip, os.Getenv("IFRUIT_ANDROID_PORT"))
	defer s.mobile.close()
	runner := "unknown"
	if socket != "" {
		runner = "pengvin"
	} else if vodka > 0 {
		runner = "vodka"
	}
	s.initializeMDNS(ctx, runner, disableMDNS)
	defer s.closeMDNS()
	s.initializeUSB(ctx, usbOpts)
	defer s.closeUSB()
	var tOpt telemetryOptions
	if len(telOpts) > 0 {
		tOpt = telOpts[0]
	}
	s.initializeTelemetry(ctx, runner, tOpt)
	defer s.closeTelemetry()
	done := s.browser.done
	go func() { done <- serve(admin, http.HandlerFunc(s.admin)) }()
	if !initial.unavailable {
		go s.serveWeb(initial)
	}
	if (initial.unavailable || !remembered) && os.Getenv("IFRUIT_NO_BROWSER") != "1" {
		go openBrowser("http://" + s.local + "/")
	}
	// A failed listener or lost adapter exits the helper. The owning mod
	// retries with freshly discovered addresses while the game remains alive.
	tick := time.NewTicker(10 * time.Second)
	defer tick.Stop()
	// Another relay can rotate the game config, or an unpair response can
	// be lost after the atomic rename. Do not require a new client request.
	rotation := time.NewTicker(2 * time.Second)
	defer rotation.Stop()
	failures := 0
	for {
		select {
		case <-ctx.Done():
			return ctx.Err()
		case <-change:
			// Let the supervisor start a fresh helper. All existing HTTP
			// connections, WebSockets and outstanding tickets die with it.
			return nil
		case err := <-done:
			return err
		case <-rotation.C:
			if current, err := readCredentials(path); err == nil && current != s.creds {
				// Give an in-flight acknowledgement the same grace as normal unpair.
				// The new fingerprint makes old pairing markers inapplicable.
				time.AfterFunc(150*time.Millisecond, triggerRestart)
			}
		case <-tick.C:
			b := s.webBinding()
			if b.unavailable {
				continue
			}
			healthy := existing(b.address, useTLS)
			if b.temporary {
				healthy = healthy && existing(endpoint(ip, b.port), useTLS)
			}
			if b != s.webBinding() {
				failures = 0
				continue
			}
			if healthy {
				failures = 0
			} else {
				failures++
			}
			if failures >= 3 {
				return errors.New("relay health check failed")
			}
		}
	}
}
