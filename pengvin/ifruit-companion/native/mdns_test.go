// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"net"
	"strings"
	"testing"
)

func sampleMDNS() mdnsAdvertisement {
	return mdnsAdvertisement{
		InstanceName:          "Gaming PC (PengVIn)",
		HostName:              "jupiter.local.",
		Runner:                "pengvin",
		TLSPort:               9768,
		HTTPPort:              0,
		CertFingerprintSHA256: strings.Repeat("a1", 32),
		HostID:                "host_0123abcd",
		Addrs:                 []net.IP{net.ParseIP("192.168.1.42")},
	}
}

func TestMDNSRoundTrip(t *testing.T) {
	adv := sampleMDNS()
	pkt, err := adv.EncodeDNSAnnouncement(120)
	if err != nil {
		t.Fatalf("encode failed: %v", err)
	}
	recs, err := DecodeDNSRecords(pkt)
	if err != nil {
		t.Fatalf("decode failed: %v", err)
	}
	if len(recs) != 4 {
		t.Fatalf("expected 4 records, got %d", len(recs))
	}
	var parsed mdnsAdvertisement
	var gotIP net.IP
	for _, rec := range recs {
		switch rec.Type {
		case dnsTypeTXT:
			parsed, err = ParseTXTRecords(rec.TXT)
			if err != nil {
				t.Fatalf("parse TXT failed: %v", err)
			}
		case dnsTypeA:
			gotIP = rec.IPv4
		}
	}
	if parsed.Runner != "pengvin" || parsed.TLSPort != 9768 || parsed.CertFingerprintSHA256 != adv.CertFingerprintSHA256 {
		t.Fatalf("unexpected parsed TXT: %+v", parsed)
	}
	if gotIP == nil || !gotIP.Equal(net.ParseIP("192.168.1.42")) {
		t.Fatalf("unexpected IPv4 record: %v", gotIP)
	}
}

func TestMDNSRejectsSecretsAndPublicIPs(t *testing.T) {
	_, err := ParseTXTRecords([]string{
		"v=1", "runner=pengvin", "tls_port=9768",
		"cert_fp=" + strings.Repeat("b2", 32),
		"host_id=pc1", "token=supersecret",
	})
	if err == nil {
		t.Fatal("expected secret TXT key to be rejected")
	}

	adv := sampleMDNS()
	adv.Addrs = []net.IP{net.ParseIP("8.8.8.8")}
	if err := adv.Validate(); err == nil {
		t.Fatal("expected public IPv4 to be rejected")
	}

	adv = sampleMDNS()
	adv.CertFingerprintSHA256 = "not-hex"
	if err := adv.Validate(); err == nil {
		t.Fatal("expected invalid cert_fp to be rejected")
	}
}

func TestMDNSRejectsMalformedTXT(t *testing.T) {
	if _, err := ParseTXTRecords([]string{"v=99", "runner=pengvin", "http_port=8768", "host_id=pc1"}); err == nil {
		t.Fatal("expected unsupported version to fail")
	}
	if _, err := ParseTXTRecords([]string{"missingequals"}); err == nil {
		t.Fatal("expected malformed entry to fail")
	}
}
