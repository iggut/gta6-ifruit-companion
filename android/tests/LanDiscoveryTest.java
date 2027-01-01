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
        String fpB = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

        Map<String, String> txt = new HashMap<>();
        txt.put("v", "1");
        txt.put("runner", "pengvin");
        txt.put("tls_port", "9768");
        txt.put("http_port", "0");
        txt.put("cert_fp", fpA);
        txt.put("host_id", "pc-one");

        LanDiscovery.DiscoveredHost hostA = LanDiscovery.parseTxt("192.168.1.44", txt);
        require(hostA != null && hostA.tlsPort == 9768, "valid TXT must parse");

        Map<String, String> leaked = new HashMap<>(txt);
        leaked.put("token", "secret");
        require(LanDiscovery.parseTxt("192.168.1.44", leaked) == null, "secret TXT key must be rejected");
        require(LanDiscovery.parseTxt("8.8.8.8", txt) == null, "public IP must be rejected");

        LanDiscovery.DiscoveredHost hostB = new LanDiscovery.DiscoveredHost(
                "192.168.1.99", "vodka", 9768, 0, fpB, "pc-two");
        LanDiscovery.SavedEndpoint saved = new LanDiscovery.SavedEndpoint(true, fpA, "pc-one");
        String updated = LanDiscovery.resolveUpdatedHost(saved, Arrays.asList(hostB, hostA));
        require("https://192.168.1.44:9768".equals(updated), "must recover matching cert_fp host");

        LanDiscovery.SavedEndpoint wrong = new LanDiscovery.SavedEndpoint(true,
                "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc", "pc-one");
        require(LanDiscovery.resolveUpdatedHost(wrong, Arrays.asList(hostA, hostB)) == null,
                "mismatched cert_fp must be rejected");

        LanDiscovery.SavedEndpoint plain = new LanDiscovery.SavedEndpoint(false, "", "pc-one");
        require(LanDiscovery.resolveUpdatedHost(plain, Arrays.asList(hostA)) == null,
                "HTTP-only saved endpoint must not auto-switch silently");
    }
}
