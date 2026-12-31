package com.gta6.ifruit;

import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

/** Passive Quick Settings tile. No service start, projection grant or unlock path. */
public final class StopShareTile extends TileService {
    private final Runnable refresh = this::render;

    @Override public void onStartListening() {
        super.onStartListening();
        ShareService.privacy.watch(refresh);
    }

    @Override public void onStopListening() {
        ShareService.privacy.unwatch(refresh);
        super.onStopListening();
    }

    @Override public void onDestroy() {
        ShareService.privacy.unwatch(refresh);
        super.onDestroy();
    }

    @Override public void onClick() {
        super.onClick();
        ShareService.privacy.requestStop();
    }

    private void render() {
        try {
            Tile tile = getQsTile();
            if (tile == null) return;
            boolean live = ShareService.privacy.canStop();
            tile.setState(live ? Tile.STATE_ACTIVE : Tile.STATE_UNAVAILABLE);
            tile.setSubtitle(live ? "Stop sharing" : "Not sharing");
            tile.setContentDescription(live ? "Stop iFruit screen sharing" : "iFruit is not sharing");
            tile.updateTile();
        } catch (RuntimeException unavailable) {
            // System UI may have unbound during teardown. Never delay a privacy stop for it.
        }
    }
}
