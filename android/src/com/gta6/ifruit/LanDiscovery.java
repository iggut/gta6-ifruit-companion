package com.gta6.ifruit;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/** Pure mDNS / DNS-SD validation, SPKI continuity and pinned-cert IP recovery (P1). */
final class LanDiscovery {
    static final int PROTOCOL_VERSION = 1;
    private static final Set<String> FORBIDDEN_KEYS = new HashSet<>(Arrays.asList(
            "token", "pin", "auth", "secret", "code", "key", "password", "ticket"));

    static final class DiscoveredHost {
        final String hostIp;
        final String runner;
        final int tlsPort;
        final int httpPort;
        final String certFingerprintSha256;
        final String pubFingerprintSha256;
        final String hostId;

        DiscoveredHost(String hostIp, String runner, int tlsPort, int httpPort,
                String certFingerprintSha256, String hostId) {
            this(hostIp, runner, tlsPort, httpPort, certFingerprintSha256, "", hostId);
        }

        DiscoveredHost(String hostIp, String runner, int tlsPort, int httpPort,
                String certFingerprintSha256, String pubFingerprintSha256, String hostId) {
            this.hostIp = hostIp;
            this.runner = runner;
            this.tlsPort = tlsPort;
            this.httpPort = httpPort;
            this.certFingerprintSha256 = certFingerprintSha256;
            this.pubFingerprintSha256 = pubFingerprintSha256 == null ? "" : pubFingerprintSha256;
            this.hostId = hostId;
        }
    }

    static final class SavedEndpoint {
        final boolean https;
        final String certFingerprintSha256;
        final String spkiFingerprintSha256;
        final String hostId;

        SavedEndpoint(boolean https, String certFingerprintSha256, String hostId) {
            this(https, certFingerprintSha256, "", hostId);
        }

        SavedEndpoint(boolean https, String certFingerprintSha256, String spkiFingerprintSha256, String hostId) {
            this.https = https;
            this.certFingerprintSha256 = certFingerprintSha256 == null ? "" : certFingerprintSha256;
            this.spkiFingerprintSha256 = spkiFingerprintSha256 == null ? "" : spkiFingerprintSha256;
            this.hostId = hostId == null ? "" : hostId;
        }
    }

    static final class Resolution {
        final String hostUrl;
        final String leafCertSha256;
        final String spkiSha256;
        final String hostId;
        final boolean requiresCertRotation;

        Resolution(String hostUrl, String leafCertSha256, String spkiSha256,
                String hostId, boolean requiresCertRotation) {
            this.hostUrl = hostUrl;
            this.leafCertSha256 = leafCertSha256;
            this.spkiSha256 = spkiSha256;
            this.hostId = hostId;
            this.requiresCertRotation = requiresCertRotation;
        }
    }

    private LanDiscovery() {}

    static boolean isPrivateLanIp(String ip) {
        if (ip == null) return false;
        String[] parts = ip.trim().split("\\.");
        if (parts.length != 4) return false;
        int[] o = new int[4];
        try {
            for (int i = 0; i < 4; i++) {
                if (parts[i].isEmpty() || parts[i].length() > 3) return false;
                o[i] = Integer.parseInt(parts[i]);
                if (o[i] < 0 || o[i] > 255) return false;
            }
        } catch (NumberFormatException e) {
            return false;
        }
        if (o[0] == 10) return true;
        if (o[0] == 172 && o[1] >= 16 && o[1] <= 31) return true;
        if (o[0] == 192 && o[1] == 168) return true;
        return o[0] == 169 && o[1] == 254;
    }

    /** True only for https://<private-lan-ipv4>:<port> (excludes Tailscale, loopback, HTTP). */
    static boolean isLanAutoDiscoverable(String hostUrl) {
        if (hostUrl == null) return false;
        String s = hostUrl.trim();
        if (!s.startsWith("https://")) return false;
        String authority = s.substring("https://".length());
        int slash = authority.indexOf('/');
        if (slash >= 0) authority = authority.substring(0, slash);
        int colon = authority.lastIndexOf(':');
        if (colon <= 0 || colon == authority.length() - 1) return false;
        String host = authority.substring(0, colon);
        int port = parsePort(authority.substring(colon + 1));
        return port > 0 && isPrivateLanIp(host);
    }

    static boolean isValidSha256Hex(String value) {
        if (value == null || value.length() != 64) return false;
        for (int i = 0; i < 64; i++) {
            char c = value.charAt(i);
            boolean hex = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
            if (!hex) return false;
        }
        return true;
    }

    private static boolean constantTimeHexEqual(String a, String b) {
        if (!isValidSha256Hex(a) || !isValidSha256Hex(b)) return false;
        return MessageDigest.isEqual(
                a.getBytes(StandardCharsets.US_ASCII),
                b.getBytes(StandardCharsets.US_ASCII));
    }

    private static int parsePort(String raw) {
        if (raw == null || raw.isEmpty()) return 0;
        try {
            int p = Integer.parseInt(raw.trim());
            return (p >= 0 && p <= 65535) ? p : -1;
        } catch (NumberFormatException e) {
            return -1;
        }
    }

    static DiscoveredHost parseTxt(String hostIp, Map<String, String> txt) {
        if (!isPrivateLanIp(hostIp) || txt == null) return null;
        for (String key : txt.keySet()) {
            if (key == null) return null;
            if (FORBIDDEN_KEYS.contains(key.toLowerCase(Locale.ROOT).trim())) return null;
        }
        String ver = txt.get("v");
        if (!String.valueOf(PROTOCOL_VERSION).equals(ver)) return null;
        String runner = txt.get("runner");
        if (!"pengvin".equals(runner) && !"vodka".equals(runner) && !"unknown".equals(runner)) {
            return null;
        }
        int tlsPort = parsePort(txt.get("tls_port"));
        int httpPort = parsePort(txt.get("http_port"));
        if (tlsPort < 0 || httpPort < 0 || (tlsPort == 0 && httpPort == 0)) return null;
        String fp = txt.get("cert_fp");
        if (fp == null) fp = "";
        fp = fp.trim();
        if (tlsPort > 0 && !isValidSha256Hex(fp)) return null;
        if (!fp.isEmpty() && !isValidSha256Hex(fp)) return null;
        String pubFp = txt.get("pub_fp");
        if (pubFp == null) pubFp = "";
        pubFp = pubFp.trim();
        if (!pubFp.isEmpty() && !isValidSha256Hex(pubFp)) return null;
        String hostId = txt.get("host_id");
        if (hostId == null || hostId.isEmpty() || hostId.length() > 32) return null;
        return new DiscoveredHost(hostIp.trim(), runner, tlsPort, httpPort, fp, pubFp, hostId);
    }

    static Resolution resolve(SavedEndpoint saved, List<DiscoveredHost> seen) {
        if (saved == null || !saved.https || seen == null) return null;
        boolean hasLeaf = isValidSha256Hex(saved.certFingerprintSha256);
        boolean hasSpki = isValidSha256Hex(saved.spkiFingerprintSha256);
        if (!hasLeaf && !hasSpki) return null;

        // First pass: exact leaf certificate fingerprint match (no cert rotation).
        if (hasLeaf) {
            DiscoveredHost fallback = null;
            for (DiscoveredHost c : seen) {
                if (c == null || !isPrivateLanIp(c.hostIp) || c.tlsPort <= 0) continue;
                if (constantTimeHexEqual(saved.certFingerprintSha256, c.certFingerprintSha256)) {
                    String spki = isValidSha256Hex(c.pubFingerprintSha256)
                            ? c.pubFingerprintSha256 : saved.spkiFingerprintSha256;
                    if (!saved.hostId.isEmpty() && saved.hostId.equals(c.hostId)) {
                        return new Resolution("https://" + c.hostIp + ":" + c.tlsPort,
                                c.certFingerprintSha256, spki, c.hostId, false);
                    }
                    if (fallback == null) fallback = c;
                }
            }
            if (fallback != null) {
                String spki = isValidSha256Hex(fallback.pubFingerprintSha256)
                        ? fallback.pubFingerprintSha256 : saved.spkiFingerprintSha256;
                return new Resolution("https://" + fallback.hostIp + ":" + fallback.tlsPort,
                        fallback.certFingerprintSha256, spki, fallback.hostId, false);
            }
        }

        // Second pass: SPKI key-continuity match across DHCP-triggered leaf re-signing.
        if (hasSpki) {
            DiscoveredHost fallback = null;
            for (DiscoveredHost c : seen) {
                if (c == null || !isPrivateLanIp(c.hostIp) || c.tlsPort <= 0) continue;
                if (!isValidSha256Hex(c.certFingerprintSha256)) continue;
                if (constantTimeHexEqual(saved.spkiFingerprintSha256, c.pubFingerprintSha256)) {
                    if (!saved.hostId.isEmpty() && saved.hostId.equals(c.hostId)) {
                        return new Resolution("https://" + c.hostIp + ":" + c.tlsPort,
                                c.certFingerprintSha256, saved.spkiFingerprintSha256, c.hostId, true);
                    }
                    if (fallback == null) fallback = c;
                }
            }
            if (fallback != null) {
                return new Resolution("https://" + fallback.hostIp + ":" + fallback.tlsPort,
                        fallback.certFingerprintSha256, saved.spkiFingerprintSha256, fallback.hostId, true);
            }
        }
        return null;
    }

    static String resolveUpdatedHost(SavedEndpoint saved, List<DiscoveredHost> seen) {
        Resolution res = resolve(saved, seen);
        return res == null ? null : res.hostUrl;
    }
}
