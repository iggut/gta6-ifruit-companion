package com.gta6.ifruit;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.BooleanSupplier;

/** Coordinate a viewer or handset reconnect without blocking input and call commands. */
final class LanReconnect {
    private final LanRecovery recovery = new LanRecovery();
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final Handler main = new Handler(Looper.getMainLooper());
    private boolean pending;

    // All decisions about the active profile and session are made on the main thread.
    void attempt(Context context, CompanionClient client, BooleanSupplier stillDisconnected, Runnable reconnect) {
        if (pending || worker.isShutdown() || client == null || client.authHeader == null
                || !Config.lanDiscoveryEnabled(context) || !LanDiscovery.isLanAutoDiscoverable(client.base)) return;
        Context app = context.getApplicationContext();
        Config.Pc pc = Config.activePc(app);
        if (!pc.matchesAccount(client) || !LanDiscovery.isLanAutoDiscoverable(pc.host)) return;
        // The other connection may have already verified and saved the move.
        if (!pc.host.equals(client.base)) {
            reconnect.run();
            return;
        }
        if (!LanDiscovery.isValidSha256Hex(pc.cert)) return;
        pending = true;
        worker.execute(() -> {
            LanDiscovery.Resolution match = recovery.attempt(pc.host, pc.identity(), SystemClock.elapsedRealtime(),
                    () -> NsdDiscovery.discoverOnce(app, 2800L), (url, leaf, key) -> {
                        HttpWire.beginRecovery(url, leaf, key);
                        try {
                            new CompanionClient(url, pc.token, pc.pin, false).confirmPairing();
                            return true;
                        } catch (Exception ignored) {
                            return false;
                        } finally {
                            HttpWire.endRecovery();
                        }
                    });
            main.post(() -> {
                pending = false;
                if (worker.isShutdown() || match == null || !stillDisconnected.getAsBoolean()
                        || !Config.lanDiscoveryEnabled(app)) return;
                if (Config.applyRecovery(app, pc, match)) reconnect.run();
            });
        });
    }

    void close() {
        worker.shutdownNow();
    }
}
