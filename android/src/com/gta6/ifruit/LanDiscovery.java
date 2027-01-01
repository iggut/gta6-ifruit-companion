package com.gta6.ifruit;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/** Pure mDNS / DNS-SD validation and pinned-cert IP recovery logic (P1). */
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
        final String hostId;

        DiscoveredHost(String hostIp, String runner, int tlsPort, int httpPort,
                String certFingerprintSha256, String hostId) {
            this.hostIp = hostIp;
            this.runner = runner;
            this.tlsPort = tlsPort;
            this.httpPort = httpPort;
            this.certFingerprintSha256 = certFingerprintSha256;
            this.hostId = hostId;
        }
    }

    static final class SavedEndpoint {
        final boolean https;
        final String certFingerprintSha256;
        final String hostId;

        SavedEndpoint(boolean https, String certFingerprintSha256, String hostId) {
            this.https = https;
            this.certFingerprintSha256 = certFingerprintSha256;
            this.hostId = hostId;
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

    static boolean isValidSha256Hex(String value) {
        if (value == null || value.length() != 64) return false;
        for (int i = 0; i < 64; i++) {
            char c = value.charAt(i);
            boolean hex = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
            if (!hex) return false;
        }
        return true;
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
        String hostId = txt.get("host_id");
        if (hostId == null || hostId.isEmpty() || hostId.length() > 32) return null;
        return new DiscoveredHost(hostIp.trim(), runner, tlsPort, httpPort, fp, hostId);
    }

    static String resolveUpdatedHost(SavedEndpoint saved, List<DiscoveredHost> seen) {
        if (saved == null || !saved.https || !isValidSha256Hex(saved.certFingerprintSha256) || seen == null) {
            return null;
        }
        byte[] expected = saved.certFingerprintSha256.getBytes(StandardCharsets.US_ASCII);
        DiscoveredHost matched = null;
        for (DiscoveredHost candidate : seen) {
            if (candidate == null || !isPrivateLanIp(candidate.hostIp)) continue;
            if (candidate.tlsPort <= 0 || !isValidSha256Hex(candidate.certFingerprintSha256)) continue;
            byte[] actual = candidate.certFingerprintSha256.getBytes(StandardCharsets.US_ASCII);
            if (MessageDigest.isEqual(expected, actual)) {
                if (saved.hostId != null && !saved.hostId.isEmpty() && saved.hostId.equals(candidate.hostId)) {
                    return "https://" + candidate.hostIp + ":" + candidate.tlsPort;
                }
                if (matched == null) matched = candidate;
            }
        }
        return matched == null ? null : "https://" + matched.hostIp + ":" + matched.tlsPort;
    }
}
