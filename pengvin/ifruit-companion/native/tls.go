// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/hex"
	"encoding/json"
	"encoding/pem"
	"errors"
	"fmt"
	"math/big"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"time"
)

const (
	tlsModeHTTP      = "http"
	tlsModeLAN       = "lan_https"
	tlsModeTailscale = "tailscale"
)

func normalizeTLSMode(raw string) string {
	switch strings.ToLower(strings.TrimSpace(raw)) {
	case "", "http", "off", "none", "plain":
		return tlsModeHTTP
	case "lan", "lan_https", "https", "self", "self-signed":
		return tlsModeLAN
	case "tailscale", "ts":
		return tlsModeTailscale
	default:
		return ""
	}
}

func resolveTLSMode(configPath, flagMode string) string {
	if strings.TrimSpace(flagMode) != "" {
		if m := normalizeTLSMode(flagMode); m != "" {
			return m
		}
	}
	if data, err := os.ReadFile(configPath + ".tls"); err == nil {
		if m := normalizeTLSMode(string(data)); m != "" {
			return m
		}
	}
	return tlsModeHTTP
}

func saveTLSMode(configPath, mode string) error {
	m := normalizeTLSMode(mode)
	if m == "" {
		return fmt.Errorf("invalid TLS mode %q", mode)
	}
	return os.WriteFile(configPath+".tls", []byte(m), 0600)
}

func certDirForConfig(configPath string) string {
	dir := filepath.Dir(configPath)
	if dir == "" || dir == "." {
		return "."
	}
	return dir
}

func parseLeafCert(certPath string) (*x509.Certificate, error) {
	data, err := os.ReadFile(certPath)
	if err != nil {
		return nil, err
	}
	block, _ := pem.Decode(data)
	if block == nil {
		return nil, errors.New("invalid PEM certificate")
	}
	return x509.ParseCertificate(block.Bytes)
}

func certHasIPsAndValidity(cert *x509.Certificate, requiredIPs []netip.Addr, minValid time.Duration) bool {
	if cert == nil || time.Until(cert.NotAfter) < minValid {
		return false
	}
	if !slices.Contains(cert.DNSNames, "localhost") {
		return false
	}
	have := make(map[netip.Addr]bool, len(cert.IPAddresses))
	for _, ip := range cert.IPAddresses {
		if addr, ok := netip.AddrFromSlice(ip); ok {
			have[addr.Unmap()] = true
		}
	}
	for _, req := range requiredIPs {
		if !have[req.Unmap()] {
			return false
		}
	}
	return true
}

const maxCertIPSANs = 16

func certSPKIFingerprint(cert *x509.Certificate) string {
	if cert == nil || len(cert.RawSubjectPublicKeyInfo) == 0 {
		return ""
	}
	sum := sha256.Sum256(cert.RawSubjectPublicKeyInfo)
	return hex.EncodeToString(sum[:])
}

func tlsCertFingerprints(cfg *tls.Config) (leafFP, spkiFP string) {
	if cfg == nil || len(cfg.Certificates) == 0 || len(cfg.Certificates[0].Certificate) == 0 {
		return "", ""
	}
	raw := cfg.Certificates[0].Certificate[0]
	leafSum := sha256.Sum256(raw)
	leafFP = hex.EncodeToString(leafSum[:])
	if cert, err := x509.ParseCertificate(raw); err == nil {
		spkiFP = certSPKIFingerprint(cert)
	}
	return leafFP, spkiFP
}

func writeFileAtomic(path string, data []byte, mode os.FileMode) error {
	dir := filepath.Dir(path)
	f, err := os.CreateTemp(dir, ".ifruit-tls-*")
	if err != nil {
		return err
	}
	tmp := f.Name()
	cleanup := true
	defer func() {
		if cleanup {
			_ = os.Remove(tmp)
		}
	}()
	if _, err := f.Write(data); err != nil {
		_ = f.Close()
		return err
	}
	if err := f.Close(); err != nil {
		return err
	}
	if err := os.Chmod(tmp, mode); err != nil {
		return err
	}
	if err := os.Rename(tmp, path); err != nil {
		return err
	}
	cleanup = false
	return nil
}

func loadOrCreateECKey(keyPath string) (*ecdsa.PrivateKey, []byte, bool, error) {
	if data, err := os.ReadFile(keyPath); err == nil {
		if block, _ := pem.Decode(data); block != nil {
			if key, err := x509.ParseECPrivateKey(block.Bytes); err == nil && key.Curve == elliptic.P256() {
				return key, data, false, nil
			}
		}
	}
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		return nil, nil, false, err
	}
	keyDER, err := x509.MarshalECPrivateKey(key)
	if err != nil {
		return nil, nil, false, err
	}
	var keyPEM bytes.Buffer
	if err := pem.Encode(&keyPEM, &pem.Block{Type: "EC PRIVATE KEY", Bytes: keyDER}); err != nil {
		return nil, nil, false, err
	}
	return key, keyPEM.Bytes(), true, nil
}

func ensureSelfSignedTLS(dir string, ips []string) (*tls.Config, error) {
	certPath := filepath.Join(dir, "ifruit_cert.pem")
	keyPath := filepath.Join(dir, "ifruit_key.pem")

	reqSet := map[netip.Addr]bool{netip.MustParseAddr("127.0.0.1"): true}
	var reqIPs []netip.Addr
	addIP := func(s string) {
		addr, err := netip.ParseAddr(strings.TrimSpace(s))
		if err != nil || !addr.Is4() {
			return
		}
		addr = addr.Unmap()
		if !reqSet[addr] {
			reqSet[addr] = true
			reqIPs = append(reqIPs, addr)
		}
	}
	reqIPs = append(reqIPs, netip.MustParseAddr("127.0.0.1"))
	for _, s := range ips {
		addIP(s)
	}

	existingCert, existingErr := parseLeafCert(certPath)
	if existingErr == nil && certHasIPsAndValidity(existingCert, reqIPs, 30*24*time.Hour) {
		if pair, err := tls.LoadX509KeyPair(certPath, keyPath); err == nil {
			return &tls.Config{
				Certificates: []tls.Certificate{pair},
				MinVersion:   tls.VersionTLS12,
			}, nil
		}
	}

	if err := os.MkdirAll(dir, 0700); err != nil {
		return nil, err
	}
	// Preserve existing P-256 key so derived Android credentials and SPKI pins
	// stay stable across DHCP IP changes.
	key, keyPEMBytes, keyCreated, err := loadOrCreateECKey(keyPath)
	if err != nil {
		return nil, err
	}
	// Carry forward previously valid private IPv4 SANs (capped) so switching
	// back to an earlier LAN lease reuses the exact same leaf certificate.
	sanIPs := append([]netip.Addr(nil), reqIPs...)
	if !keyCreated && existingCert != nil {
		for _, ip := range existingCert.IPAddresses {
			if len(sanIPs) >= maxCertIPSANs {
				break
			}
			addr, ok := netip.AddrFromSlice(ip)
			if !ok {
				continue
			}
			addr = addr.Unmap()
			if !addr.Is4() || (!addr.IsPrivate() && !addr.IsLinkLocalUnicast() && !tailnet.Contains(addr)) {
				continue
			}
			if !reqSet[addr] {
				reqSet[addr] = true
				sanIPs = append(sanIPs, addr)
			}
		}
	}
	serialLimit := new(big.Int).Lsh(big.NewInt(1), 128)
	serial, err := rand.Int(rand.Reader, serialLimit)
	if err != nil {
		return nil, err
	}
	ipList := make([]net.IP, 0, len(sanIPs))
	for _, a := range sanIPs {
		ipList = append(ipList, a.AsSlice())
	}
	now := time.Now()
	tmpl := &x509.Certificate{
		SerialNumber: serial,
		Subject: pkix.Name{
			CommonName: "iFruit Companion LAN",
		},
		NotBefore:             now.Add(-1 * time.Hour),
		NotAfter:              now.Add(365 * 24 * time.Hour),
		KeyUsage:              x509.KeyUsageKeyEncipherment | x509.KeyUsageDigitalSignature,
		ExtKeyUsage:           []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth},
		BasicConstraintsValid: true,
		DNSNames:              []string{"localhost"},
		IPAddresses:           ipList,
	}
	der, err := x509.CreateCertificate(rand.Reader, tmpl, tmpl, &key.PublicKey, key)
	if err != nil {
		return nil, err
	}
	var certPEM bytes.Buffer
	if err := pem.Encode(&certPEM, &pem.Block{Type: "CERTIFICATE", Bytes: der}); err != nil {
		return nil, err
	}
	if keyCreated {
		if err := writeFileAtomic(keyPath, keyPEMBytes, 0600); err != nil {
			return nil, err
		}
	}
	if err := writeFileAtomic(certPath, certPEM.Bytes(), 0644); err != nil {
		return nil, err
	}
	pair, err := tls.X509KeyPair(certPEM.Bytes(), keyPEMBytes)
	if err != nil {
		return nil, err
	}
	return &tls.Config{
		Certificates: []tls.Certificate{pair},
		MinVersion:   tls.VersionTLS12,
	}, nil
}

func isValidTailscaleDomain(d string) bool {
	d = strings.ToLower(strings.TrimSuffix(strings.TrimSpace(d), "."))
	if d == "" || len(d) > 253 || !strings.HasSuffix(d, ".ts.net") {
		return false
	}
	labels := strings.Split(d, ".")
	if len(labels) < 4 {
		return false
	}
	for _, label := range labels {
		if label == "" || len(label) > 63 || strings.HasPrefix(label, "-") || strings.HasSuffix(label, "-") {
			return false
		}
		for _, r := range label {
			if !((r >= 'a' && r <= 'z') || (r >= '0' && r <= '9') || r == '-') {
				return false
			}
		}
	}
	return true
}

func tailscaleStatusDomain(raw []byte) (string, error) {
	var payload struct {
		CertDomains []string `json:"CertDomains"`
		Self        struct {
			DNSName string `json:"DNSName"`
		} `json:"Self"`
	}
	if err := json.Unmarshal(raw, &payload); err != nil {
		return "", err
	}
	for _, candidate := range payload.CertDomains {
		c := strings.ToLower(strings.TrimSuffix(strings.TrimSpace(candidate), "."))
		if isValidTailscaleDomain(c) {
			return c, nil
		}
	}
	c := strings.ToLower(strings.TrimSuffix(strings.TrimSpace(payload.Self.DNSName), "."))
	if isValidTailscaleDomain(c) {
		return c, nil
	}
	return "", errors.New("no valid Tailscale MagicDNS domain found")
}

func ensureTailscaleTLS(dir string) (*tls.Config, string, error) {
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	out, err := exec.CommandContext(ctx, "tailscale", "status", "--self", "--json").Output()
	if err != nil {
		return nil, "", fmt.Errorf("tailscale status: %w", err)
	}
	domain, err := tailscaleStatusDomain(out)
	if err != nil {
		return nil, "", err
	}
	certPath := filepath.Join(dir, "ifruit_ts_cert.pem")
	keyPath := filepath.Join(dir, "ifruit_ts_key.pem")
	needFetch := true
	if cert, err := parseLeafCert(certPath); err == nil && time.Until(cert.NotAfter) >= 14*24*time.Hour && slices.Contains(cert.DNSNames, domain) {
		needFetch = false
	}
	if needFetch {
		if err := os.MkdirAll(dir, 0700); err != nil {
			return nil, "", err
		}
		cctx, ccancel := context.WithTimeout(context.Background(), 20*time.Second)
		defer ccancel()
		cmd := exec.CommandContext(cctx, "tailscale", "cert", "--cert-file", certPath, "--key-file", keyPath, domain)
		if msg, err := cmd.CombinedOutput(); err != nil {
			return nil, "", fmt.Errorf("tailscale cert: %w (%s)", err, strings.TrimSpace(string(msg)))
		}
		_ = os.Chmod(keyPath, 0600)
	}
	pair, err := tls.LoadX509KeyPair(certPath, keyPath)
	if err != nil {
		return nil, "", err
	}
	return &tls.Config{
		Certificates: []tls.Certificate{pair},
		MinVersion:   tls.VersionTLS12,
	}, domain, nil
}
