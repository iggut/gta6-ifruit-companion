package com.gta6.ifruit;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.RectF;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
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
    private static final int LOADERS = 3;
    private static final long RETRY_MS = 1_200;

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Runnable onLoaded;
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Paint grid = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Rect src = new Rect();
    private final RectF dst = new RectF();
    private final RectF quadrant = new RectF();
    private final LruCache<Long, Entry> cache = new LruCache<>(MAX_CACHE_ENTRIES);
    private final Set<Long> inflight = new HashSet<>();
    private final LruCache<Long, Long> unavailable = new LruCache<>(MAX_MISSING_ENTRIES);
    private final Window window = new Window();
    private final Requests requests = new Requests();
    private ExecutorService loader;
    private volatile CompanionClient connection;
    private long mapRev, generation;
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
        grid.setColor(0x16344751);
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
                && x >= -MAX_TILE_COORD && x <= MAX_TILE_COORD
                && y >= -MAX_TILE_COORD && y <= MAX_TILE_COORD;
    }

    /** The tile budget sets detail, never coverage. At the widest level even
     * a ninth row can contain an on-screen corner on a tall, rotated phone. */
    static final class Window {
        int z, x0, y0, x1, y1, cx, cy;

        /** Budget detail for the map itself, not the empty space above and
         * below it on a tall handset. Vertices can extend 2048 m from a
         * 1024 m square's centre, so retain the full 1536 m overhang. */
        void overview(GpsMapProjection.Bounds bounds, float scale) {
            float mpp = Math.min(16f, scale);
            set(bounds.centerX(), bounds.centerY(),
                    ((bounds.east - bounds.west) / 2f + 1536f) / mpp,
                    ((bounds.north - bounds.south) / 2f + 1536f) / mpp, mpp);
        }

        void set(double x, double y, float halfW, float halfH, float scale) {
            z = zoomForView(halfW, halfH, scale);
            for (;;) {
                x0 = worldToTile(x - halfW * scale, z);
                y0 = worldToTile(y - halfH * scale, z);
                x1 = worldToTile(x + halfW * scale, z);
                y1 = worldToTile(y + halfH * scale, z);
                if (z == MAX_ZOOM || validTile(z, x0, y0) && validTile(z, x1, y1)) break;
                z++;
            }
            cx = worldToTile(x, z);
            cy = worldToTile(y, z);
        }
    }

    /** Keep only work a free loader can start this frame. A fast pan must
     * not queue dozens of HTTPS requests for positions already off screen. */
    static final class Requests {
        private final long[] ids = new long[LOADERS];
        private final int[] scores = new int[LOADERS];
        final int[] zoom = new int[LOADERS], x = new int[LOADERS], y = new int[LOADERS];
        private int limit;
        int count;

        void reset(int busy) {
            count = 0;
            limit = LOADERS - busy;
        }

        void offer(int z, int tx, int ty, int score) {
            long id = key(z, tx, ty);
            int pos = 0;
            while (pos < count && scores[pos] <= score) {
                if (ids[pos] == id) return;
                pos++;
            }
            if (pos >= limit) return;
            int end = pos;
            while (end < count && ids[end] != id) end++;
            if (end == count && count < limit) count++;
            for (int i = Math.min(end, limit - 1); i > pos; i--) {
                ids[i] = ids[i-1];
                scores[i] = scores[i-1];
                zoom[i] = zoom[i-1];
                x[i] = x[i-1];
                y[i] = y[i-1];
            }
            ids[pos] = id;
            scores[pos] = score;
            zoom[pos] = z;
            x[pos] = tx;
            y[pos] = ty;
        }
    }

    void pair(CompanionClient client) {
        if (connection != null && (client == null || !connection.base.equals(client.base)
                || !String.valueOf(connection.authHeader).equals(String.valueOf(client.authHeader)))) {
            clear();
            serverHasTiles = false;
            origin = null;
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
            unavailable.evictAll();
        }
        serverHasTiles = hasTiles;
    }

    boolean hasTiles() {
        return serverHasTiles && connection != null && connection.authHeader != null;
    }

    void clear() {
        generation++;
        mapRev = 0;
        cache.evictAll();
        unavailable.evictAll();
        inflight.clear();
        ui.removeCallbacks(retry);
    }

    void trim(boolean visible) { cache.trimToSize(visible ? 24 : 0); }

    void shutdown() {
        clear();
        connection = null;
        if (loader != null) {
            loader.shutdownNow();
            loader = null;
        }
    }

    private ExecutorService executor() {
        if (loader == null || loader.isShutdown()) {
            loader = Executors.newFixedThreadPool(LOADERS);
        }
        return loader;
    }

    // Transparent terrain and unavailable squares share a quiet, world-aligned
    // background. Never invent land, water or roads where the game has no data.
    void backdrop(Canvas canvas, double centerX, double centerY, float halfW, float halfH, float scale) {
        canvas.drawColor(0xff879a9d);
        float metres = tileSpan(zoomForScale(scale)) * .5f;
        float step = metres / scale;
        float x = (float) (-(centerX % metres) / scale);
        float y = (float) ((centerY % metres) / scale);
        x -= step * (float) Math.floor((halfW + x) / step);
        y -= step * (float) Math.floor((halfH + y) / step);
        for (; x <= halfW; x += step) canvas.drawLine(x, -halfH, x, halfH, grid);
        for (; y <= halfH; y += step) canvas.drawLine(-halfW, y, halfW, y, grid);
    }

    void draw(Canvas canvas, double centerX, double centerY, float halfW, float halfH, float scale,
              GpsMapProjection.Bounds overview) {
        if (!hasTiles() || !(scale > 0f) || !Float.isFinite(scale)) return;
        if (overview == null) window.set(centerX, centerY, halfW, halfH, scale);
        else {
            window.overview(overview, scale);
            window.cx = worldToTile(centerX, window.z);
            window.cy = worldToTile(centerY, window.z);
        }
        requests.reset(inflight.size());
        int z = window.z;
        double span = tileSpan(z);
        long now = SystemClock.uptimeMillis();
        for (int ty = window.y0; ty <= window.y1; ty++) {
            for (int tx = window.x0; tx <= window.x1; tx++) {
                if (!validTile(z, tx, ty)) continue;
                // Calculate shared edges identically on both sides of each seam.
                dst.set((float)((tx * span - centerX) / scale),
                        (float)((centerY - (ty + 1) * span) / scale),
                        (float)(((tx + 1) * span - centerX) / scale),
                        (float)((centerY - ty * span) / scale));
                if (canvas.quickReject(dst, Canvas.EdgeType.AA)) continue;
                long k = key(z, tx, ty);
                Entry entry = cache.get(k);
                int dx = tx - window.cx, dy = ty - window.cy;
                int distance = dx * dx + dy * dy;
                if (entry != null) {
                    canvas.drawBitmap(entry.bitmap, null, dst, paint);
                    if (entry.rev < mapRev) queue(z, tx, ty, 200 + distance, now);
                } else {
                    boolean covered = drawParentFallback(canvas, z, tx, ty, dst);
                    if (!covered) covered = drawChildren(canvas, z, tx, ty);
                    // A first coarse picture can cover up to 16 cells. Bring
                    // the centre into focus before requesting distant parents.
                    if (!covered && (z <= 2 || overview != null && z < MAX_ZOOM)) {
                        int up = Math.min(2, MAX_ZOOM - z);
                        queue(z + up, Math.floorDiv(tx, 1 << up), Math.floorDiv(ty, 1 << up), distance, now);
                    }
                    int priority = distance == 0 ? 0 : (covered ? 100 : 50) + distance;
                    queue(z, tx, ty, priority, now);
                }
            }
        }
        for (int i = 0; i < requests.count; i++)
            request(requests.zoom[i], requests.x[i], requests.y[i]);
    }

    // When widening the view, retain detail from the previous level until
    // this larger tile arrives. World Y increases north, canvas Y increases south.
    private boolean drawChildren(Canvas canvas, int z, int tx, int ty) {
        if (z <= MIN_ZOOM) return false;
        int drawn = 0;
        for (int x = 0; x <= 1; x++) {
            for (int y = 0; y <= 1; y++) {
                Entry child = cache.get(key(z - 1, 2 * tx + x, 2 * ty + y));
                if (child == null) continue;
                quadrant.set(x == 0 ? dst.left : dst.centerX(), y == 0 ? dst.centerY() : dst.top,
                        x == 0 ? dst.centerX() : dst.right, y == 0 ? dst.bottom : dst.centerY());
                canvas.drawBitmap(child.bitmap, null, quadrant, paint);
                drawn++;
            }
        }
        return drawn == 4;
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

    private void queue(int z, int x, int y, int score, long now) {
        long k = key(z, x, y);
        if (inflight.contains(k)) return;
        Long until = unavailable.get(k);
        if (until != null && until > now) return;
        requests.offer(z, x, y, score);
    }

    private final Runnable retry = this::redraw;
    private void redraw() {
        if (onLoaded != null) onLoaded.run();
    }

    private void request(int z, int x, int y) {
        CompanionClient client = connection;
        if (client == null || client.authHeader == null) return;
        long k = key(z, x, y), rev = mapRev, ticket = generation;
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
                if (ticket != generation) return;
                inflight.remove(k);
                if (finalBmp != null) {
                    cache.put(k, new Entry(finalBmp, rev));
                    unavailable.remove(k);
                } else if (rev == mapRev) {
                    if (finalMissing) {
                        cache.remove(k);
                        unavailable.put(k, Long.MAX_VALUE);
                    } else {
                        unavailable.put(k, SystemClock.uptimeMillis() + RETRY_MS);
                        if (!ui.hasCallbacks(retry)) ui.postDelayed(retry, RETRY_MS);
                    }
                }
                // A 404 frees a slot too. Later visible tiles must advance
                // even if an entire batch was missing on a stationary map.
                redraw();
            });
        });
    }
}
