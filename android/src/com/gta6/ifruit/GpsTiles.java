package com.gta6.ifruit;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.RectF;
import android.os.Handler;
import android.os.Looper;
import android.util.LruCache;

import java.util.HashSet;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Fetches and caches real in-game 256×256 PNG map tiles rendered locally on the
 * paired PC from game memory. Keeps previous-revision tiles painted while newer
 * tiles arrive so there is zero flicker as squares stream in.
 */
final class GpsTiles {
    static final int SIDE = 256;
    static final int MIN_ZOOM = -2;
    static final int MAX_ZOOM = 5;
    static final int MAX_TILE_COORD = 256;
    static final int MAX_TILE_BYTES = 256 * 1024;
    private static final int FRAME_BUDGET = 64;
    private static final int MAX_CACHE_ENTRIES = 96;
    private static final int MAX_MISSING_ENTRIES = 256;

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Runnable onLoaded;
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Rect src = new Rect();
    private final RectF dst = new RectF();
    private final RectF quadrant = new RectF();
    private final LruCache<Long, Entry> cache = new LruCache<>(MAX_CACHE_ENTRIES);
    private final Set<Long> inflight = new HashSet<>();
    private final Set<Long> missing = new HashSet<>();
    private ExecutorService loader;
    private volatile CompanionClient connection;
    private long mapRev;
    private boolean serverHasTiles;
    private String origin;

    private static final class Entry {
        final Bitmap bitmap;
        final long rev;
        Entry(Bitmap bitmap, long rev) {
            this.bitmap = bitmap;
            this.rev = rev;
        }
    }

    GpsTiles(Runnable onLoaded) {
        this.onLoaded = onLoaded;
    }

    static int zoomForScale(float metresPerPixel) {
        if (!(metresPerPixel > 0f) || !Float.isFinite(metresPerPixel)) return 0;
        int z = Math.round((float) (Math.log(metresPerPixel) / Math.log(2.0)));
        return Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, z));
    }

    /** A course-up map covers more tiles than its unrotated viewport. Choose a
     * stable level for this span independent of the player's tile boundary. */
    static int zoomForView(float halfW, float halfH, float scale) {
        int z = zoomForScale(scale);
        while (z < MAX_ZOOM) {
            double span = tileSpan(z);
            double columns = Math.ceil(2 * halfW * scale / span) + 1;
            double rows = Math.ceil(2 * halfH * scale / span) + 1;
            if (columns * rows <= FRAME_BUDGET) break;
            z++;
        }
        return z;
    }

    static float tileSpan(int z) {
        return SIDE * (float) Math.pow(2.0, z);
    }

    static int worldToTile(double worldCoord, int z) {
        return (int) Math.floor(worldCoord / tileSpan(z));
    }

    static double tileToWorld(int tileCoord, int z) {
        return tileCoord * (double) tileSpan(z);
    }

    static long key(int z, int x, int y) {
        return (((long) (z + 8) & 0x3fL) << 36)
                | (((long) (x + 32768) & 0x3ffffL) << 18)
                | ((long) (y + 32768) & 0x3ffffL);
    }

    static boolean validTile(int z, int x, int y) {
        return z >= MIN_ZOOM && z <= MAX_ZOOM
                && Math.abs(x) <= MAX_TILE_COORD
                && Math.abs(y) <= MAX_TILE_COORD;
    }

    void pair(CompanionClient client) {
        if (connection != null && client != null
                && (!connection.base.equals(client.base)
                || !String.valueOf(connection.authHeader).equals(String.valueOf(client.authHeader)))) {
            clear();
        }
        connection = client;
    }

    void update(String sessionOrigin, long rev, boolean hasTiles) {
        if (sessionOrigin != null && !sessionOrigin.equals(origin)) {
            origin = sessionOrigin;
            clear();
        }
        if (rev > mapRev) {
            mapRev = rev;
            missing.clear();
        }
        serverHasTiles = hasTiles;
    }

    boolean hasTiles() {
        return serverHasTiles && connection != null && connection.authHeader != null;
    }

    void clear() {
        cache.evictAll();
        missing.clear();
        inflight.clear();
    }

    void shutdown() {
        if (loader != null) {
            loader.shutdownNow();
            loader = null;
        }
        inflight.clear();
    }

    private ExecutorService executor() {
        if (loader == null || loader.isShutdown()) {
            loader = Executors.newFixedThreadPool(3);
        }
        return loader;
    }

    /**
     * Draws real in-game map tiles covering the viewport centred on `(centerX, centerY)`.
     * Returns true if at least one tile bitmap was drawn (so fallback roads can stay hidden).
     */
    boolean draw(Canvas canvas, double centerX, double centerY, float halfW, float halfH, float scale) {
        if (!hasTiles() || !(scale > 0f) || !Float.isFinite(scale)) return false;
        int z = zoomForView(halfW, halfH, scale);
        double span = tileSpan(z);
        double minX = centerX - halfW * scale;
        double maxX = centerX + halfW * scale;
        double minY = centerY - halfH * scale;
        double maxY = centerY + halfH * scale;
        int x0 = worldToTile(minX, z);
        int x1 = worldToTile(maxX, z);
        int y0 = worldToTile(minY, z);
        int y1 = worldToTile(maxY, z);
        // On extremely wide displays even the coarsest level can exceed the
        // budget. Keep the centre visible while the map rotates and zooms.
        if ((x1 - x0 + 1) * (y1 - y0 + 1) > FRAME_BUDGET) {
            int cx = worldToTile(centerX, z), cy = worldToTile(centerY, z);
            x0 = Math.max(x0, cx - 4);
            x1 = Math.min(x1, cx + 3);
            y0 = Math.max(y0, cy - 4);
            y1 = Math.min(y1, cy + 3);
        }

        boolean drewAny = false;
        for (int ty = y0; ty <= y1; ty++) {
            for (int tx = x0; tx <= x1; tx++) {
                if (!validTile(z, tx, ty)) continue;
                float left = (float) ((tileToWorld(tx, z) - centerX) / scale);
                float top = (float) ((centerY - tileToWorld(ty + 1, z)) / scale);
                float size = (float) (span / scale);
                dst.set(left, top, left + size, top + size);
                if (canvas.quickReject(dst, Canvas.EdgeType.AA)) continue;
                long k = key(z, tx, ty);
                Entry entry = cache.get(k);
                if (entry != null) {
                    canvas.drawBitmap(entry.bitmap, null, dst, paint);
                    drewAny = true;
                    if (entry.rev < mapRev) request(z, tx, ty, k, mapRev);
                } else {
                    if (drawParentFallback(canvas, z, tx, ty, dst)
                            || drawChildren(canvas, z, tx, ty)) drewAny = true;
                    request(z, tx, ty, k, mapRev);
                }
            }
        }
        return drewAny;
    }

    // When widening the view, retain detail from the previous level until
    // this larger tile arrives. World Y increases north, canvas Y increases south.
    private boolean drawChildren(Canvas canvas, int z, int tx, int ty) {
        if (z <= MIN_ZOOM) return false;
        boolean drawn = false;
        for (int x = 0; x <= 1; x++) {
            for (int y = 0; y <= 1; y++) {
                Entry child = cache.get(key(z - 1, 2 * tx + x, 2 * ty + y));
                if (child == null) continue;
                quadrant.set(x == 0 ? dst.left : dst.centerX(), y == 0 ? dst.centerY() : dst.top,
                        x == 0 ? dst.centerX() : dst.right, y == 0 ? dst.bottom : dst.centerY());
                canvas.drawBitmap(child.bitmap, null, quadrant, paint);
                drawn = true;
            }
        }
        return drawn;
    }

    private boolean drawParentFallback(Canvas canvas, int z, int tx, int ty, RectF target) {
        for (int up = 1; up <= MAX_ZOOM - z; up++) {
            int pz = z + up;
            int px = Math.floorDiv(tx, 1 << up);
            int py = Math.floorDiv(ty, 1 << up);
            Entry parent = cache.get(key(pz, px, py));
            if (parent == null) continue;
            int cells = 1 << up;
            int ox = Math.floorMod(tx, cells);
            int oy = Math.floorMod(ty, cells);
            int cellPx = Math.max(1, SIDE / cells);
            int sx = ox * cellPx;
            int sy = (cells - 1 - oy) * cellPx;
            src.set(sx, sy, sx + cellPx, sy + cellPx);
            canvas.drawBitmap(parent.bitmap, src, target, paint);
            return true;
        }
        return false;
    }

    private void request(int z, int x, int y, long k, long rev) {
        CompanionClient client = connection;
        if (client == null || client.authHeader == null) return;
        if (inflight.contains(k) || missing.contains(k)) return;
        if (inflight.size() >= 12) return;
        inflight.add(k);
        executor().execute(() -> {
            Bitmap decoded = null;
            boolean notFound = false;
            try {
                byte[] bytes = client.fetchGpsAsset("/api/gps/tile",
                        "z=" + z + "&x=" + x + "&y=" + y, MAX_TILE_BYTES);
                decoded = BitmapFactory.decodeByteArray(bytes, 0, bytes.length);
            } catch (CompanionClient.HttpException e) {
                if (e.code == 404) notFound = true;
            } catch (Exception ignored) {
            }
            Bitmap finalBmp = decoded;
            boolean finalMissing = notFound;
            ui.post(() -> {
                inflight.remove(k);
                if (finalBmp != null) {
                    cache.put(k, new Entry(finalBmp, rev));
                    missing.remove(k);
                    if (onLoaded != null) onLoaded.run();
                } else if (finalMissing) {
                    if (missing.size() >= MAX_MISSING_ENTRIES) missing.clear();
                    missing.add(k);
                }
            });
        });
    }
}
