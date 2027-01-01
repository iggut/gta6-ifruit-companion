package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PorterDuff;
import android.graphics.PorterDuffColorFilter;
import android.graphics.RectF;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;
import android.os.Handler;
import android.os.Looper;
import android.util.LruCache;

import java.util.HashSet;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Fetches and caches real 64×64 BC7 blip sprites decoded on the paired PC and
 * draws them on their exact in-game plate shape (Square, Octagon, Circle, Bare).
 */
final class GpsIcons {
    static final int SHAPE_BARE = 0;
    static final int SHAPE_SQUARE = 1;
    static final int SHAPE_OCTAGON = 2;
    static final int SHAPE_CIRCLE = 3;
    static final int MAX_ICON_BYTES = 32 * 1024;
    private static final int MAX_CACHE = 128;

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Runnable onLoaded;
    private final Paint platePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint outlinePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint glyphPaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final Path path = new Path();
    private final RectF rect = new RectF();
    private final LruCache<String, Bitmap> cache = new LruCache<>(MAX_CACHE);
    private final Set<String> inflight = new HashSet<>();
    private final Set<String> missing = new HashSet<>();
    private long mapRev;
    private String origin;
    private ExecutorService loader;
    private volatile CompanionClient connection;

    GpsIcons(Runnable onLoaded) {
        this.onLoaded = onLoaded;
        outlinePaint.setStyle(Paint.Style.STROKE);
        outlinePaint.setColor(0xcc0d0c1a);
    }

    static boolean isValidSpriteHex(String sprite) {
        if (sprite == null || sprite.length() != 8) return false;
        for (int i = 0; i < 8; i++) {
            char c = sprite.charAt(i);
            if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return false;
        }
        return !"00000000".equals(sprite);
    }

    /** Returns 0 = hidden, 1 = small dot, 2 = full icon plate. */
    static int lookAtZoom(float metresPerPixel, float smallBelow, float hiddenBelow) {
        // Approximate GTA VI flat map zoom (~0.25 at ~1.5 m/px, ~0.5 at ~0.5 m/px).
        float gameZoom = Math.max(0.02f, Math.min(1.0f, 1.0f / Math.max(0.5f, metresPerPixel * 0.55f)));
        if (hiddenBelow > 0f && gameZoom < hiddenBelow) return 0;
        if (smallBelow > 0f && gameZoom < smallBelow) return 1;
        return 2;
    }

    void update(String sessionOrigin, long rev) {
        if (sessionOrigin != null && !sessionOrigin.equals(origin)) {
            origin = sessionOrigin;
            missing.clear();
        }
        if (rev > mapRev) {
            mapRev = rev;
            missing.clear();
        }
    }

    void pair(CompanionClient client) {
        if (connection != null && client != null
                && (!connection.base.equals(client.base)
                || !String.valueOf(connection.authHeader).equals(String.valueOf(client.authHeader)))) {
            cache.evictAll();
            missing.clear();
            inflight.clear();
        }
        connection = client;
    }

    void trim(boolean visible) { cache.trimToSize(visible ? 32 : 0); }

    void shutdown() {
        if (loader != null) {
            loader.shutdownNow();
            loader = null;
        }
        inflight.clear();
    }

    private ExecutorService executor() {
        if (loader == null || loader.isShutdown()) {
            loader = Executors.newFixedThreadPool(2);
        }
        return loader;
    }

    private Bitmap get(String spriteHex) {
        if (!isValidSpriteHex(spriteHex)) return null;
        Bitmap cached = cache.get(spriteHex);
        if (cached != null) return cached;
        CompanionClient client = connection;
        if (client == null || client.authHeader == null) return null;
        if (inflight.contains(spriteHex) || missing.contains(spriteHex) || inflight.size() >= 12) return null;
        inflight.add(spriteHex);
        executor().execute(() -> {
            Bitmap bmp = null;
            boolean notFound = false;
            try {
                byte[] bytes = client.fetchGpsAsset("/api/gps/icon", "sprite=" + spriteHex, MAX_ICON_BYTES);
                bmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.length);
            } catch (CompanionClient.HttpException e) {
                if (e.code == 404) notFound = true;
            } catch (Exception ignored) {
            }
            Bitmap finalBmp = bmp;
            boolean finalMissing = notFound;
            ui.post(() -> {
                inflight.remove(spriteHex);
                if (finalBmp != null) {
                    cache.put(spriteHex, finalBmp);
                    missing.remove(spriteHex);
                    if (onLoaded != null) onLoaded.run();
                } else if (finalMissing) {
                    if (missing.size() > 256) missing.clear();
                    missing.add(spriteHex);
                }
            });
        });
        return null;
    }

    void drawSmall(Canvas c, float cx, float cy, float unit, int plateColor) {
        float half = 4.2f * unit;
        rect.set(cx - half, cy - half, cx + half, cy + half);
        platePaint.setStyle(Paint.Style.FILL);
        platePaint.setColor(0xd00d0c1a);
        c.drawRoundRect(rect.left - unit, rect.top - unit, rect.right + unit, rect.bottom + unit,
                2.5f * unit, 2.5f * unit, platePaint);
        platePaint.setColor(plateColor);
        c.drawRoundRect(rect, 2f * unit, 2f * unit, platePaint);
    }

    void drawBlip(Canvas c, float cx, float cy, float size, String spriteHex,
                  int plateColor, int glyphColor, int shape, float unit) {
        float r = size * 0.5f;
        Bitmap sprite = get(spriteHex);

        if (shape != SHAPE_BARE) {
            buildPlate(path, cx, cy, r, shape);
            platePaint.setStyle(Paint.Style.FILL);
            platePaint.setColor(0x66000000);
            c.save();
            c.translate(0, 1.2f * unit);
            c.drawPath(path, platePaint);
            c.restore();

            platePaint.setColor(plateColor);
            c.drawPath(path, platePaint);
            outlinePaint.setStrokeWidth(Math.max(1.2f, 1.3f * unit));
            c.drawPath(path, outlinePaint);
        }

        if (sprite != null) {
            float inset = shape == SHAPE_BARE ? r : r * 0.72f;
            rect.set(cx - inset, cy - inset, cx + inset, cy + inset);
            if (shape == SHAPE_BARE) {
                glyphPaint.setColorFilter(new PorterDuffColorFilter(0xcc0d0c1a, PorterDuff.Mode.SRC_IN));
                for (float dx = -unit; dx <= unit; dx += unit * 2) {
                    c.drawBitmap(sprite, null, new RectF(rect.left + dx, rect.top, rect.right + dx, rect.bottom), glyphPaint);
                }
            }
            glyphPaint.setColorFilter(new PorterDuffColorFilter(glyphColor, PorterDuff.Mode.SRC_IN));
            c.drawBitmap(sprite, null, rect, glyphPaint);
            glyphPaint.setColorFilter(null);
        } else {
            // Crisp fallback dot/diamond until the BC7 sprite downloads.
            platePaint.setStyle(Paint.Style.FILL);
            if (shape == SHAPE_BARE) {
                platePaint.setColor(0xd80d0c1a);
                c.drawCircle(cx, cy, r * 0.72f, platePaint);
                platePaint.setColor(plateColor);
                c.drawCircle(cx, cy, r * 0.52f, platePaint);
            } else {
                platePaint.setColor(glyphColor);
                c.drawCircle(cx, cy, Math.max(2f, r * 0.30f), platePaint);
            }
        }
    }

    Drawable createRowIcon(Context context, String spriteHex, int plateColor, int glyphColor,
                           int shape, int sizePx) {
        Bitmap out = Bitmap.createBitmap(sizePx, sizePx, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(out);
        float unit = Math.max(1f, context.getResources().getDisplayMetrics().density * 0.75f);
        drawBlip(c, sizePx / 2f, sizePx / 2f, sizePx * 0.86f, spriteHex, plateColor, glyphColor, shape, unit);
        return new BitmapDrawable(context.getResources(), out);
    }

    private static void buildPlate(Path path, float cx, float cy, float r, int shape) {
        path.reset();
        if (shape == SHAPE_CIRCLE) {
            path.addCircle(cx, cy, r, Path.Direction.CW);
        } else if (shape == SHAPE_OCTAGON) {
            float cut = r * 0.42f;
            path.moveTo(cx - cut, cy - r);
            path.lineTo(cx + cut, cy - r);
            path.lineTo(cx + r, cy - cut);
            path.lineTo(cx + r, cy + cut);
            path.lineTo(cx + cut, cy + r);
            path.lineTo(cx - cut, cy + r);
            path.lineTo(cx - r, cy + cut);
            path.lineTo(cx - r, cy - cut);
            path.close();
        } else {
            float rad = r * 0.46f;
            path.addRoundRect(cx - r, cy - r, cx + r, cy + r, rad, rad, Path.Direction.CW);
        }
    }

    static int rgb(int r, int g, int b) {
        return Color.rgb(Math.max(0, Math.min(255, r)),
                Math.max(0, Math.min(255, g)),
                Math.max(0, Math.min(255, b)));
    }
}
