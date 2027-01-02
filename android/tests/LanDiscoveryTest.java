package com.gta6.ifruit;

import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;

public final class LanDiscoveryTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        String fpA = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        String fpA2 = "1111111111111111111111111111111111111111111111111111111111111111";
        String spkiA = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
        String fpB = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

        Map<String, String> txt = new HashMap<>();
        txt.put("v", "1");
        txt.put("runner", "pengvin");
        txt.put("tls_port", "9768");
        txt.put("http_port", "0");
        txt.put("cert_fp", fpA);
        txt.put("pub_fp", spkiA);
        txt.put("host_id", "pc-one");

        LanDiscovery.DiscoveredHost hostA = LanDiscovery.parseTxt("192.168.1.44", txt);
        require(hostA != null && hostA.tlsPort == 9768 && spkiA.equals(hostA.pubFingerprintSha256),
                "valid TXT with pub_fp must parse");

        Map<String, String> leaked = new HashMap<>(txt);
        leaked.put("token", "secret");
        require(LanDiscovery.parseTxt("192.168.1.44", leaked) == null, "secret TXT key must be rejected");
        require(LanDiscovery.parseTxt("8.8.8.8", txt) == null, "public IP must be rejected");

        Map<String, String> badPub = new HashMap<>(txt);
        badPub.put("pub_fp", "invalid");
        require(LanDiscovery.parseTxt("192.168.1.44", badPub) == null, "malformed pub_fp must be rejected");

        LanDiscovery.DiscoveredHost hostB = new LanDiscovery.DiscoveredHost(
                "192.168.1.99", "vodka", 9768, 0, fpB, "pc-two");
        LanDiscovery.SavedEndpoint saved = new LanDiscovery.SavedEndpoint(true, fpA, spkiA, "pc-one");
        String updated = LanDiscovery.resolveUpdatedHost(saved, Arrays.asList(hostB, hostA));
        require("https://192.168.1.44:9768".equals(updated), "must recover matching cert_fp host");

        // DHCP leaf rotation preserving the same ECDSA SPKI key must resolve cleanly.
        LanDiscovery.DiscoveredHost rotated = new LanDiscovery.DiscoveredHost(
                "192.168.1.88", "pengvin", 9768, 0, fpA2, spkiA, "pc-one");
        LanDiscovery.Resolution rotRes = LanDiscovery.resolve(saved, Arrays.asList(hostB, rotated));
        require(rotRes != null && "https://192.168.1.88:9768".equals(rotRes.hostUrl)
                && rotRes.requiresCertRotation && fpA2.equals(rotRes.leafCertSha256)
                && spkiA.equals(rotRes.spkiSha256), "SPKI continuity rotation must resolve");

        LanDiscovery.SavedEndpoint wrong = new LanDiscovery.SavedEndpoint(true,
                "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
                "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", "pc-one");
        require(LanDiscovery.resolve(wrong, Arrays.asList(hostA, hostB, rotated)) == null,
                "mismatched cert_fp and pub_fp must be rejected");

        LanDiscovery.SavedEndpoint plain = new LanDiscovery.SavedEndpoint(false, "", "", "pc-one");
        require(LanDiscovery.resolve(plain, Arrays.asList(hostA)) == null,
                "HTTP-only saved endpoint must not auto-switch silently");

        require(LanDiscovery.isLanAutoDiscoverable("https://192.168.1.20:9768"), "LAN HTTPS discoverable");
        require(!LanDiscovery.isLanAutoDiscoverable("http://192.168.1.20:8768"), "HTTP excluded");
        require(!LanDiscovery.isLanAutoDiscoverable("https://box.tail.ts.net:8768"), "Tailscale excluded");
        require(!LanDiscovery.isLanAutoDiscoverable("https://100.64.0.9:9768"), "CGNAT excluded");
        require(!LanDiscovery.isLanAutoDiscoverable("https://127.0.0.1:9768"), "loopback excluded");
    }
}
