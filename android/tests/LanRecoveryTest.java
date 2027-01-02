package com.gta6.ifruit;

import java.util.Arrays;
import java.util.Collections;
import java.util.concurrent.atomic.AtomicInteger;

public final class LanRecoveryTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        String oldLeaf = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        String newLeaf = "1111111111111111111111111111111111111111111111111111111111111111";
        String spki = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
        LanDiscovery.SavedEndpoint saved = new LanDiscovery.SavedEndpoint(true, oldLeaf, spki, "pc1");
        LanDiscovery.DiscoveredHost moved = new LanDiscovery.DiscoveredHost(
                "192.168.1.77", "pengvin", 9768, 0, newLeaf, spki, "pc1");

        LanRecovery recovery = new LanRecovery();
        AtomicInteger scans = new AtomicInteger();

        // Tailscale/HTTP skipped without scanning.
        require(recovery.attempt("https://box.tail.ts.net:8768", saved, 10_000,
                () -> { scans.incrementAndGet(); return Collections.singletonList(moved); },
                (u, l, s) -> true) == null && scans.get() == 0, "Tailscale must skip discovery");

        // Unchanged host skipped cleanly without probe.
        LanDiscovery.DiscoveredHost same = new LanDiscovery.DiscoveredHost(
                "192.168.1.20", "pengvin", 9768, 0, oldLeaf, spki, "pc1");
        AtomicInteger probes = new AtomicInteger();
        require(recovery.attempt("https://192.168.1.20:9768", saved, 10_000,
                () -> Collections.singletonList(same),
                (u, l, s) -> { probes.incrementAndGet(); return true; }) == null
                && probes.get() == 0, "unchanged endpoint must not probe");

        // Cooldown blocks immediate retry.
        require(recovery.attempt("https://192.168.1.20:9768", saved, 12_000,
                () -> { scans.incrementAndGet(); return Collections.singletonList(moved); },
                (u, l, s) -> true) == null && scans.get() == 0, "cooldown must suppress repeat scan");

        // Failed probe never yields an Outcome.
        require(recovery.attempt("https://192.168.1.20:9768", saved, 20_000,
                () -> Collections.singletonList(moved),
                (u, l, s) -> false) == null, "rejected probe must fail recovery");

        // Successful SPKI-verified probe returns rotated outcome.
        LanDiscovery.Resolution out = recovery.attempt("https://192.168.1.20:9768", saved, 30_000,
                () -> Collections.singletonList(moved),
                (u, l, s) -> "https://192.168.1.77:9768".equals(u) && newLeaf.equals(l) && spki.equals(s));
        require(out != null && "https://192.168.1.77:9768".equals(out.hostUrl)
                && newLeaf.equals(out.leafCertSha256) && spki.equals(out.spkiSha256), "expected verified recovery outcome");
    }
}
