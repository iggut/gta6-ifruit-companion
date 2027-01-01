// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"encoding/binary"
	"encoding/hex"
	"errors"
	"fmt"
	"net"
	"net/netip"
	"slices"
	"strconv"
	"strings"
)

const (
	mdnsServiceType     = "_ifruit._tcp.local."
	mdnsProtocolVersion = 1

	dnsTypeA   uint16 = 1
	dnsTypePTR uint16 = 12
	dnsTypeTXT uint16 = 16
	dnsTypeSRV uint16 = 33
	dnsTypeANY uint16 = 255
	dnsClassIN uint16 = 1
)

// forbiddenTXTSecretKeys guards against accidentally broadcasting credentials.
var forbiddenTXTSecretKeys = []string{
	"token", "pin", "auth", "secret", "code", "key", "password", "ticket",
}

type mdnsAdvertisement struct {
	InstanceName          string
	HostName              string
	Runner                string
	TLSPort               int
	HTTPPort              int
	CertFingerprintSHA256 string
	PubFingerprintSHA256  string
	HostID                string
	Addrs                 []net.IP
}

type dnsQuestion struct {
	Name  string
	Type  uint16
	Class uint16
}

type dnsRecord struct {
	Name   string
	Type   uint16
	Class  uint16
	TTL    uint32
	TXT    []string
	Target string
	Port   uint16
	IPv4   net.IP
}

func validPortOrZero(port int) bool {
	return port >= 0 && port <= 65535
}

func isPrivateLanIPv4(ip net.IP) bool {
	v4 := ip.To4()
	if v4 == nil {
		return false
	}
	addr, ok := netip.AddrFromSlice(v4)
	if !ok {
		return false
	}
	addr = addr.Unmap()
	return addr.IsPrivate() || addr.IsLinkLocalUnicast()
}

func validHostID(id string) bool {
	if len(id) < 1 || len(id) > 32 {
		return false
	}
	for i := 0; i < len(id); i++ {
		c := id[i]
		if !((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '-' || c == '_') {
			return false
		}
	}
	return true
}

func validSHA256Hex(s string) bool {
	if len(s) != 64 {
		return false
	}
	if strings.ToLower(s) != s {
		return false
	}
	_, err := hex.DecodeString(s)
	return err == nil
}

func sanitizeInstanceLabel(s string) string {
	var b strings.Builder
	for _, r := range strings.TrimSpace(s) {
		if r < 0x20 || r == 0x7f || r == '.' {
			continue
		}
		b.WriteRune(r)
		if b.Len() >= 63 {
			break
		}
	}
	return strings.TrimSpace(b.String())
}

func (a mdnsAdvertisement) Validate() error {
	if sanitizeInstanceLabel(a.InstanceName) == "" {
		return errors.New("instance name is required")
	}
	if strings.TrimSpace(a.HostName) == "" || !strings.HasSuffix(a.HostName, ".local.") {
		return errors.New("host name must end with .local.")
	}
	switch a.Runner {
	case "pengvin", "vodka", "unknown":
	default:
		return fmt.Errorf("invalid runner %q", a.Runner)
	}
	if !validPortOrZero(a.TLSPort) || !validPortOrZero(a.HTTPPort) {
		return errors.New("port out of range")
	}
	if a.TLSPort == 0 && a.HTTPPort == 0 {
		return errors.New("at least one of tls_port or http_port must be set")
	}
	if a.TLSPort > 0 && !validSHA256Hex(a.CertFingerprintSHA256) {
		return errors.New("tls_port requires a 64-char lowercase hex cert_fp")
	}
	if a.CertFingerprintSHA256 != "" && !validSHA256Hex(a.CertFingerprintSHA256) {
		return errors.New("invalid cert_fp hex")
	}
	if a.PubFingerprintSHA256 != "" && !validSHA256Hex(a.PubFingerprintSHA256) {
		return errors.New("invalid pub_fp hex")
	}
	if !validHostID(a.HostID) {
		return errors.New("invalid host_id")
	}
	if len(a.Addrs) == 0 {
		return errors.New("at least one private LAN IPv4 address is required")
	}
	for _, ip := range a.Addrs {
		if !isPrivateLanIPv4(ip) {
			return fmt.Errorf("non-LAN address %v rejected", ip)
		}
	}
	return nil
}

// BuildTXTRecords emits only the non-secret allowlisted DNS-SD keys.
func (a mdnsAdvertisement) BuildTXTRecords() ([]string, error) {
	if err := a.Validate(); err != nil {
		return nil, err
	}
	out := []string{
		"v=" + strconv.Itoa(mdnsProtocolVersion),
		"runner=" + a.Runner,
		"tls_port=" + strconv.Itoa(a.TLSPort),
		"http_port=" + strconv.Itoa(a.HTTPPort),
		"cert_fp=" + a.CertFingerprintSHA256,
		"host_id=" + a.HostID,
	}
	if a.PubFingerprintSHA256 != "" {
		out = append(out, "pub_fp="+a.PubFingerprintSHA256)
	}
	return out, nil
}

// ParseTXTRecords validates an incoming TXT list and rejects secrets or unknown versions.
func ParseTXTRecords(entries []string) (mdnsAdvertisement, error) {
	var out mdnsAdvertisement
	kv := make(map[string]string, len(entries))
	for _, raw := range entries {
		k, v, ok := strings.Cut(raw, "=")
		if !ok {
			return out, fmt.Errorf("malformed TXT entry %q", raw)
		}
		key := strings.ToLower(strings.TrimSpace(k))
		if slices.Contains(forbiddenTXTSecretKeys, key) {
			return out, fmt.Errorf("forbidden secret TXT key %q", key)
		}
		if _, dup := kv[key]; dup {
			return out, fmt.Errorf("duplicate TXT key %q", key)
		}
		kv[key] = strings.TrimSpace(v)
	}
	ver, err := strconv.Atoi(kv["v"])
	if err != nil || ver != mdnsProtocolVersion {
		return out, fmt.Errorf("unsupported discovery version %q", kv["v"])
	}
	runner := kv["runner"]
	switch runner {
	case "pengvin", "vodka", "unknown":
		out.Runner = runner
	default:
		return out, fmt.Errorf("invalid runner %q", runner)
	}
	if s := kv["tls_port"]; s != "" {
		p, err := strconv.Atoi(s)
		if err != nil || !validPortOrZero(p) {
			return out, fmt.Errorf("invalid tls_port %q", s)
		}
		out.TLSPort = p
	}
	if s := kv["http_port"]; s != "" {
		p, err := strconv.Atoi(s)
		if err != nil || !validPortOrZero(p) {
			return out, fmt.Errorf("invalid http_port %q", s)
		}
		out.HTTPPort = p
	}
	if out.TLSPort == 0 && out.HTTPPort == 0 {
		return out, errors.New("no usable port advertised")
	}
	out.CertFingerprintSHA256 = kv["cert_fp"]
	if out.TLSPort > 0 && !validSHA256Hex(out.CertFingerprintSHA256) {
		return out, errors.New("tls advertisement missing valid cert_fp")
	}
	if out.CertFingerprintSHA256 != "" && !validSHA256Hex(out.CertFingerprintSHA256) {
		return out, errors.New("invalid cert_fp")
	}
	out.PubFingerprintSHA256 = kv["pub_fp"]
	if out.PubFingerprintSHA256 != "" && !validSHA256Hex(out.PubFingerprintSHA256) {
		return out, errors.New("invalid pub_fp")
	}
	out.HostID = kv["host_id"]
	if !validHostID(out.HostID) {
		return out, errors.New("invalid host_id")
	}
	return out, nil
}

func appendDNSName(dst []byte, name string) ([]byte, error) {
	trimmed := strings.TrimSuffix(name, ".")
	if trimmed == "" {
		return append(dst, 0), nil
	}
	for _, label := range strings.Split(trimmed, ".") {
		if len(label) == 0 || len(label) > 63 {
			return nil, fmt.Errorf("invalid DNS label %q", label)
		}
		dst = append(dst, byte(len(label)))
		dst = append(dst, label...)
	}
	return append(dst, 0), nil
}

func readDNSName(msg []byte, off int) (string, int, error) {
	var labels []string
	jumped := false
	next := off
	seen := 0
	for {
		if off >= len(msg) {
			return "", 0, errors.New("truncated DNS name")
		}
		seen++
		if seen > len(msg) {
			return "", 0, errors.New("DNS name compression loop")
		}
		l := int(msg[off])
		if l == 0 {
			if !jumped {
				next = off + 1
			}
			break
		}
		if l&0xc0 == 0xc0 {
			if off+1 >= len(msg) {
				return "", 0, errors.New("truncated DNS pointer")
			}
			ptr := ((l & 0x3f) << 8) | int(msg[off+1])
			if !jumped {
				next = off + 2
				jumped = true
			}
			off = ptr
			continue
		}
		if off+1+l > len(msg) {
			return "", 0, errors.New("truncated DNS label")
		}
		labels = append(labels, string(msg[off+1:off+1+l]))
		off += 1 + l
		if !jumped {
			next = off
		}
	}
	if len(labels) == 0 {
		return ".", next, nil
	}
	return strings.Join(labels, ".") + ".", next, nil
}

func appendRecordHeader(dst []byte, name string, rtype, class uint16, ttl uint32, rdata []byte) ([]byte, error) {
	var err error
	dst, err = appendDNSName(dst, name)
	if err != nil {
		return nil, err
	}
	var meta [10]byte
	binary.BigEndian.PutUint16(meta[0:2], rtype)
	binary.BigEndian.PutUint16(meta[2:4], class)
	binary.BigEndian.PutUint32(meta[4:8], ttl)
	binary.BigEndian.PutUint16(meta[8:10], uint16(len(rdata)))
	dst = append(dst, meta[:]...)
	return append(dst, rdata...), nil
}

// EncodeDNSAnnouncement builds a minimal RFC 6762 multicast response (PTR + SRV + TXT + A).
func (a mdnsAdvertisement) EncodeDNSAnnouncement(ttl uint32) ([]byte, error) {
	txt, err := a.BuildTXTRecords()
	if err != nil {
		return nil, err
	}
	instance := sanitizeInstanceLabel(a.InstanceName)
	fullName := instance + "." + mdnsServiceType
	port := a.TLSPort
	if port == 0 {
		port = a.HTTPPort
	}
	// Header: ID=0, Flags=0x8400 (QR|AA), QDCOUNT=0, ANCOUNT=3+len(Addrs)
	anCount := uint16(3 + len(a.Addrs))
	out := make([]byte, 12, 256)
	binary.BigEndian.PutUint16(out[2:4], 0x8400)
	binary.BigEndian.PutUint16(out[6:8], anCount)

	// PTR
	ptrData, err := appendDNSName(nil, fullName)
	if err != nil {
		return nil, err
	}
	out, err = appendRecordHeader(out, mdnsServiceType, dnsTypePTR, dnsClassIN, ttl, ptrData)
	if err != nil {
		return nil, err
	}
	// SRV
	var srvData []byte
	var srvMeta [6]byte
	binary.BigEndian.PutUint16(srvMeta[4:6], uint16(port))
	srvData = append(srvData, srvMeta[:]...)
	srvData, err = appendDNSName(srvData, a.HostName)
	if err != nil {
		return nil, err
	}
	out, err = appendRecordHeader(out, fullName, dnsTypeSRV, dnsClassIN|0x8000, ttl, srvData)
	if err != nil {
		return nil, err
	}
	// TXT
	var txtData []byte
	for _, entry := range txt {
		if len(entry) > 255 {
			return nil, errors.New("TXT entry too long")
		}
		txtData = append(txtData, byte(len(entry)))
		txtData = append(txtData, entry...)
	}
	out, err = appendRecordHeader(out, fullName, dnsTypeTXT, dnsClassIN|0x8000, ttl, txtData)
	if err != nil {
		return nil, err
	}
	// A records
	for _, ip := range a.Addrs {
		v4 := ip.To4()
		out, err = appendRecordHeader(out, a.HostName, dnsTypeA, dnsClassIN|0x8000, ttl, v4)
		if err != nil {
			return nil, err
		}
	}
	return out, nil
}

// DecodeDNSRecords parses answer records from an mDNS response message.
func DecodeDNSRecords(msg []byte) ([]dnsRecord, error) {
	if len(msg) < 12 {
		return nil, errors.New("DNS packet too short")
	}
	qd := int(binary.BigEndian.Uint16(msg[4:6]))
	an := int(binary.BigEndian.Uint16(msg[6:8]))
	off := 12
	for i := 0; i < qd; i++ {
		_, next, err := readDNSName(msg, off)
		if err != nil || next+4 > len(msg) {
			return nil, errors.New("invalid DNS question")
		}
		off = next + 4
	}
	records := make([]dnsRecord, 0, an)
	for i := 0; i < an; i++ {
		name, next, err := readDNSName(msg, off)
		if err != nil || next+10 > len(msg) {
			return nil, errors.New("truncated DNS record")
		}
		rtype := binary.BigEndian.Uint16(msg[next : next+2])
		class := binary.BigEndian.Uint16(msg[next+2 : next+4])
		ttl := binary.BigEndian.Uint32(msg[next+4 : next+8])
		rdlen := int(binary.BigEndian.Uint16(msg[next+8 : next+10]))
		off = next + 10
		if off+rdlen > len(msg) {
			return nil, errors.New("truncated DNS rdata")
		}
		rdata := msg[off : off+rdlen]
		rec := dnsRecord{Name: name, Type: rtype, Class: class & 0x7fff, TTL: ttl}
		switch rtype {
		case dnsTypePTR:
			target, _, err := readDNSName(msg, off)
			if err != nil {
				return nil, err
			}
			rec.Target = target
		case dnsTypeSRV:
			if rdlen < 6 {
				return nil, errors.New("invalid SRV rdata")
			}
			rec.Port = binary.BigEndian.Uint16(rdata[4:6])
			target, _, err := readDNSName(msg, off+6)
			if err != nil {
				return nil, err
			}
			rec.Target = target
		case dnsTypeTXT:
			for pos := 0; pos < len(rdata); {
				l := int(rdata[pos])
				pos++
				if pos+l > len(rdata) {
					return nil, errors.New("truncated TXT string")
				}
				rec.TXT = append(rec.TXT, string(rdata[pos:pos+l]))
				pos += l
			}
		case dnsTypeA:
			if rdlen != 4 {
				return nil, errors.New("invalid A rdata")
			}
			ip := make(net.IP, 4)
			copy(ip, rdata)
			rec.IPv4 = ip
		}
		records = append(records, rec)
		off += rdlen
	}
	return records, nil
}

// DecodeDNSQuestions extracts questions from an mDNS query packet (QR == 0).
func DecodeDNSQuestions(msg []byte) ([]dnsQuestion, error) {
	if len(msg) < 12 {
		return nil, errors.New("DNS packet too short")
	}
	flags := binary.BigEndian.Uint16(msg[2:4])
	if flags&0x8000 != 0 {
		// Response packet, not a query.
		return nil, nil
	}
	qd := int(binary.BigEndian.Uint16(msg[4:6]))
	if qd == 0 || qd > 64 {
		return nil, nil
	}
	off := 12
	out := make([]dnsQuestion, 0, qd)
	for i := 0; i < qd; i++ {
		name, next, err := readDNSName(msg, off)
		if err != nil || next+4 > len(msg) {
			return nil, errors.New("invalid DNS question")
		}
		qtype := binary.BigEndian.Uint16(msg[next : next+2])
		qclass := binary.BigEndian.Uint16(msg[next+2 : next+4])
		out = append(out, dnsQuestion{Name: name, Type: qtype, Class: qclass & 0x7fff})
		off = next + 4
	}
	return out, nil
}

func matchesMDNSQuery(q dnsQuestion, adv mdnsAdvertisement) bool {
	if q.Class != dnsClassIN && q.Class != dnsTypeANY {
		return false
	}
	name := strings.ToLower(q.Name)
	svc := strings.ToLower(mdnsServiceType)
	full := strings.ToLower(sanitizeInstanceLabel(adv.InstanceName) + "." + mdnsServiceType)
	host := strings.ToLower(adv.HostName)
	if name == svc && (q.Type == dnsTypePTR || q.Type == dnsTypeANY) {
		return true
	}
	if name == full && (q.Type == dnsTypeSRV || q.Type == dnsTypeTXT || q.Type == dnsTypeANY) {
		return true
	}
	return host != "" && name == host && (q.Type == dnsTypeA || q.Type == dnsTypeANY)
}
