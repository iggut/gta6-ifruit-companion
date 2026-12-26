// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"context"
	"crypto/sha256"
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
	"runtime"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"
)

const maxClients = 32

var tailnet = netip.MustParsePrefix("100.64.0.0/10")

func private(ip netip.Addr) bool {
	return ip.Is4() && (ip.IsPrivate() || tailnet.Contains(ip) || ip == netip.MustParseAddr("127.0.0.1"))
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
		if i.Flags&net.FlagUp == 0 || strings.HasPrefix(i.Name, "docker") || strings.HasPrefix(i.Name, "veth") || strings.HasPrefix(i.Name, "br-") {
			continue
		}
		list, _ := i.Addrs()
		for _, a := range list {
			if p, err := netip.ParsePrefix(a.String()); err == nil {
				add(p.Addr())
			}
		}
	}
	return ips
}

func endpoint(ip string, port int) string { return net.JoinHostPort(ip, strconv.Itoa(port)) }

// Never send a probe credential, follow redirects or override an unrelated listener.
func existing(addr string) bool {
	c := http.Client{Timeout: 600 * time.Millisecond, Transport: &http.Transport{DisableKeepAlives: true}, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	resp, err := c.Get("http://" + addr + "/")
	if err != nil {
		return false
	}
	defer resp.Body.Close()
	data, err := io.ReadAll(io.LimitReader(resp.Body, int64(len(web)+1)))
	return err == nil && resp.StatusCode == 200 && bytes.Equal(data, web)
}

func bind(ips []string, port int) (net.Listener, bool, error) {
	for _, ip := range ips {
		if existing(endpoint(ip, port)) {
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
	free func()
	once sync.Once
}

func (c *client) Close() error { c.once.Do(c.free); return c.Conn.Close() }
func (c *client) Write(data []byte) (int, error) {
	c.SetWriteDeadline(time.Now().Add(15 * time.Second))
	return c.Conn.Write(data)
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
	srv := &http.Server{Handler: h, ReadHeaderTimeout: 5 * time.Second, ReadTimeout: 10 * time.Second, IdleTimeout: 15 * time.Second, MaxHeaderBytes: 16 << 10, ErrorLog: log.New(io.Discard, "", 0)}
	srv.ConnContext = func(ctx context.Context, c net.Conn) context.Context {
		return context.WithValue(ctx, clientKey{}, c)
	}
	cs := &connections{open: make(map[*client]bool)}
	defer cs.closeAll()
	return srv.Serve(limited{cs, l, make(chan struct{}, maxClients)})
}

const companionVersion = "0.6.0"

func main() {
	version := flag.Bool("version", false, "print the iFruit Companion version")
	config := flag.String("config", "", "game pairing JSON")
	socket := flag.String("socket", "", "PengVIn Unix socket")
	vodka := flag.Int("vodka-port", 8769, "Vodka loopback port")
	address := flag.String("address", os.Getenv("IFRUIT_ADDRESS"), "private IPv4 address (LAN or Tailscale)")
	port := flag.Int("port", 8768, "phone port")
	local := flag.Int("desktop-port", 18767, "desktop loopback port")
	managed := flag.Bool("managed", false, "exit when the game closes stdin")
	flag.Parse()
	if *version {
		fmt.Println(companionVersion)
		return
	}
	if *managed {
		go func() { io.Copy(io.Discard, os.Stdin); os.Exit(0) }()
	}
	if err := start(*config, *socket, *vodka, *address, *port, *local); err != nil {
		log.Fatal(err)
	}
}

func start(path, socket string, vodka int, address string, port, local int) error {
	return runRelay(context.Background(), path, socket, vodka, address, port, local)
}

func runRelay(ctx context.Context, path, socket string, vodka int, address string, port, local int) error {
	s := new(relay)
	data, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	if json.Unmarshal(data, &s.creds) != nil || len(s.creds.Token) < 16 || s.creds.PIN == "" {
		return errors.New("invalid game config")
	}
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
		if selected, err := os.ReadFile(networkFile); err == nil && slices.Contains(ips, string(selected)) {
			choices = []string{string(selected)}
		}
	}
	listener, external, err := bind(choices, port)
	if err != nil {
		return err
	}
	defer listener.Close()
	s.public = listener.Addr().String()
	s.local = admin.Addr().String()
	s.port = listener.Addr().(*net.TCPAddr).Port
	if external {
		s.port = port
	}
	if socket != "" {
		s.connect("unix", socket)
	} else {
		s.connect("tcp4", endpoint("127.0.0.1", vodka))
	}
	ip := listener.Addr().(*net.TCPAddr).IP.String()
	s.ips = ips
	change := make(chan struct{}, 1)
	s.choose = func(selected string) error {
		if !slices.Contains(ips, selected) {
			return errors.New("unavailable address")
		}
		if err := os.WriteFile(networkFile, []byte(selected), 0600); err != nil {
			return err
		}
		select {
		case change <- struct{}{}:
		default:
		}
		return nil
	}
	marker := path + ".paired"
	fingerprint := sha256.Sum256([]byte(fmt.Sprintf("%s/%d/%s/%s", ip, s.port, s.creds.Token, s.creds.PIN)))
	last, _ := os.ReadFile(marker)
	var once sync.Once
	s.paired = func() {
		once.Do(func() {
			if !bytes.Equal(last, fingerprint[:]) {
				if err := os.WriteFile(marker, fingerprint[:], 0600); err != nil {
					log.Print("Unable to remember paired device")
				}
			}
		})
	}
	done := make(chan error, 2)
	go func() { done <- serve(admin, http.HandlerFunc(s.admin)) }()
	go func() { done <- serve(listener, s) }()
	log.Printf("Desktop setup http://%s • phone %s", s.local, s.public)
	if !bytes.Equal(last, fingerprint[:]) && os.Getenv("IFRUIT_NO_BROWSER") != "1" {
		go openBrowser("http://" + s.local + "/")
	}
	// A failed listener or lost adapter exits the helper. The owning mod
	// retries with freshly discovered addresses while the game remains alive.
	tick := time.NewTicker(10 * time.Second)
	defer tick.Stop()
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
		case <-tick.C:
			healthy := existing(s.public)
			if external {
				healthy = healthy && existing(endpoint(ip, port))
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
