package com.gta6.ifruit;

import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;

/** Cooldown-gated, single-flight LAN IP recovery coordinator (P1). */
final class LanRecovery {
    static final long MIN_INTERVAL_MS = 8_000L;

    interface DiscoverySource {
        List<LanDiscovery.DiscoveredHost> scan();
    }

    interface Probe {
        boolean confirm(String hostUrl, String leafCertSha256, String spkiSha256);
    }

    static final class Outcome {
        final String newHost;
        final String newCert;
        final String spki;
        final String hostId;

        Outcome(String newHost, String newCert, String spki, String hostId) {
            this.newHost = newHost;
            this.newCert = newCert;
            this.spki = spki;
            this.hostId = hostId;
        }
    }

    private final AtomicBoolean inFlight = new AtomicBoolean();
    private volatile long lastAttemptMs = -MIN_INTERVAL_MS;

    Outcome attempt(String currentHost, LanDiscovery.SavedEndpoint saved, long nowMs,
            DiscoverySource source, Probe probe) {
        if (!LanDiscovery.isLanAutoDiscoverable(currentHost) || saved == null || !saved.https) {
            return null;
        }
        if (nowMs - lastAttemptMs < MIN_INTERVAL_MS) return null;
        if (!inFlight.compareAndSet(false, true)) return null;
        lastAttemptMs = nowMs;
        try {
            List<LanDiscovery.DiscoveredHost> seen = source.scan();
            LanDiscovery.Resolution res = LanDiscovery.resolve(saved, seen);
            if (res == null) return null;
            if (res.hostUrl.equals(currentHost) && !res.requiresCertRotation) return null;
            if (!probe.confirm(res.hostUrl, res.leafCertSha256, res.spkiSha256)) return null;
            return new Outcome(res.hostUrl, res.leafCertSha256, res.spkiSha256, res.hostId);
        } finally {
            inFlight.set(false);
        }
    }

    void resetCooldown() {
        lastAttemptMs = -MIN_INTERVAL_MS;
    }
}
