package com.gta6.ifruit;

import android.content.Context;
import android.content.res.Resources;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;

import java.util.HashMap;
import java.util.Map;

/**
 * Renders bundled original vector blip glyphs ({@code map_glyph_<key>.xml}) on their
 * exact in-game plate shape (Square, Octagon, Circle, Bare) with a subtle iPhone finish:
 * soft drop shadow, gentle vertical plate gradient, top glass highlight and inner edge.
 */
final class GpsIcons {
    static final int SHAPE_BARE = 0;
    static final int SHAPE_SQUARE = 1;
    static final int SHAPE_OCTAGON = 2;
    static final int SHAPE_CIRCLE = 3;

    private final Context context;
    private final Paint shadowPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint platePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint glossPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint innerEdgePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint outlinePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final RectF rect = new RectF();
    private final Matrix shaderMatrix = new Matrix();
    private final LinearGradient glossShader;
    private final Map<Integer, LinearGradient> plateShaders = new HashMap<>();
    private final Map<String, Drawable> glyphs = new HashMap<>();

    GpsIcons(Context context) {
        this.context = context;
        shadowPaint.setStyle(Paint.Style.FILL);
        shadowPaint.setColor(0xff000000);
        platePaint.setStyle(Paint.Style.FILL);
        glossPaint.setStyle(Paint.Style.FILL);
        glossShader = new LinearGradient(0f, 0f, 0f, 1f, 0x40ffffff, 0x00ffffff, Shader.TileMode.CLAMP);
        glossPaint.setShader(glossShader);
        innerEdgePaint.setStyle(Paint.Style.STROKE);
        innerEdgePaint.setColor(0x30ffffff);
        outlinePaint.setStyle(Paint.Style.STROKE);
        outlinePaint.setColor(0xcc0d0c1a);
    }

    private LinearGradient plateShader(int plateColor) {
        LinearGradient shader = plateShaders.get(plateColor);
        if (shader == null) {
            if (plateShaders.size() >= 128) plateShaders.clear();
            int topColor = blend(plateColor, Color.WHITE, 0.16f);
            int botColor = blend(plateColor, Color.BLACK, 0.10f);
            shader = new LinearGradient(0f, 0f, 0f, 1f, topColor, botColor, Shader.TileMode.CLAMP);
            plateShaders.put(plateColor, shader);
        }
        return shader;
    }

    /** Returns 0 = hidden, 1 = small dot, 2 = full icon plate. */
    static int lookAtZoom(float metresPerPixel, float smallBelow, float hiddenBelow) {
        // Approximate GTA VI flat map zoom (~0.25 at ~1.5 m/px, ~0.5 at ~0.5 m/px).
        float gameZoom = Math.max(0.02f, Math.min(1.0f, 1.0f / Math.max(0.5f, metresPerPixel * 0.55f)));
        if (hiddenBelow > 0f && gameZoom < hiddenBelow) return 0;
        if (smallBelow > 0f && gameZoom < smallBelow) return 1;
        return 2;
    }

    private Drawable glyph(String key) {
        Drawable cached = glyphs.get(key);
        if (cached != null) return cached;
        if (context == null) return null;
        Resources res = context.getResources();
        String pkg = context.getPackageName();
        int id = res.getIdentifier("map_glyph_" + key, "drawable", pkg);
        if (id == 0 && !"poi".equals(key)) {
            id = res.getIdentifier("map_glyph_poi", "drawable", pkg);
        }
        if (id == 0) return null;
        Drawable d = res.getDrawable(id, context.getTheme());
        if (d == null) return null;
        d = d.mutate();
        glyphs.put(key, d);
        return d;
    }

    void drawSmall(Canvas c, float cx, float cy, float unit, int plateColor) {
        float half = 4.2f * unit;
        float corner = 2f * unit;
        rect.set(cx - half, cy - half, cx + half, cy + half);
        platePaint.setShader(null);
        platePaint.setColor(0xd00d0c1a);
        c.drawRoundRect(rect.left - unit, rect.top - unit, rect.right + unit, rect.bottom + unit,
                2.5f * unit, 2.5f * unit, platePaint);
        platePaint.setColor(plateColor);
        c.drawRoundRect(rect, corner, corner, platePaint);

        // Subtle top glass highlight.
        float glossSpan = Math.max(1f, (cy + unit * 0.6f) - rect.top);
        shaderMatrix.setScale(1f, glossSpan);
        shaderMatrix.postTranslate(0f, rect.top);
        glossShader.setLocalMatrix(shaderMatrix);
        c.save();
        path.reset();
        path.addRoundRect(rect, corner, corner, Path.Direction.CW);
        c.clipPath(path);
        c.drawRect(rect.left, rect.top, rect.right, cy + unit * 0.6f, glossPaint);
        c.restore();
    }

    void drawBlip(Canvas c, float cx, float cy, float size, String title, String sprite,
                  int plateColor, int glyphColor, int shape, float unit) {
        float r = size * 0.5f;
        Drawable d = glyph(GpsGlyph.key(title, sprite));

        if (shape != SHAPE_BARE) {
            buildPlate(path, cx, cy, r, shape);

            // a. Soft drop shadow.
            shadowPaint.setShadowLayer(2.2f * unit, 0f, 1.1f * unit, 0x66000000);
            c.drawPath(path, shadowPaint);
            shadowPaint.clearShadowLayer();

            // b. Vertical plate gradient: lightened 16% at top -> darkened 10% at bottom.
            LinearGradient plate = plateShader(plateColor);
            shaderMatrix.setScale(1f, Math.max(1f, size));
            shaderMatrix.postTranslate(0f, cy - r);
            plate.setLocalMatrix(shaderMatrix);
            platePaint.setShader(plate);
            c.drawPath(path, platePaint);
            platePaint.setShader(null);

            // c. Clipped top glass highlight (~48% height).
            float glossBottom = cy - r + size * 0.48f;
            float glossSpan = Math.max(1f, glossBottom - (cy - r));
            shaderMatrix.setScale(1f, glossSpan);
            shaderMatrix.postTranslate(0f, cy - r);
            glossShader.setLocalMatrix(shaderMatrix);
            c.save();
            c.clipPath(path);
            c.drawRect(cx - r, cy - r, cx + r, glossBottom, glossPaint);
            c.restore();

            // d. Subtle inner white rim.
            if (r > 1.2f * unit) {
                float innerScale = (r - 1.1f * unit) / r;
                innerEdgePaint.setStrokeWidth(Math.max(0.75f, 0.8f * unit));
                c.save();
                c.translate(cx, cy);
                c.scale(innerScale, innerScale);
                c.translate(-cx, -cy);
                c.drawPath(path, innerEdgePaint);
                c.restore();
            }

            // e. Dark hairline outer edge for game-map legibility.
            outlinePaint.setStrokeWidth(Math.max(1.2f, 1.3f * unit));
            c.drawPath(path, outlinePaint);

            // f. Tinted vector glyph inside the plate.
            if (d != null) {
                float inset = r * 0.70f;
                d.setBounds(Math.round(cx - inset), Math.round(cy - inset),
                        Math.round(cx + inset), Math.round(cy + inset));
                d.setTint(glyphColor);
                d.draw(c);
                d.setTintList(null);
            } else {
                platePaint.setColor(glyphColor);
                c.drawCircle(cx, cy, Math.max(2f, r * 0.30f), platePaint);
            }
        } else {
            // Bare glyph (e.g. saved favourites, floating game markers).
            int tint = luminance(glyphColor) < 0.2f ? plateColor : glyphColor;
            if (d != null) {
                float inset = r * 0.90f;
                int l = Math.round(cx - inset);
                int t = Math.round(cy - inset);
                int ri = Math.round(cx + inset);
                int b = Math.round(cy + inset);
                int off = Math.max(1, Math.round(unit));

                d.setTint(0xcc0d0c1a);
                d.setBounds(l - off, t, ri - off, b);
                d.draw(c);
                d.setBounds(l + off, t, ri + off, b);
                d.draw(c);
                d.setBounds(l, t - off, ri, b - off);
                d.draw(c);
                d.setBounds(l, t + off, ri, b + off);
                d.draw(c);

                d.setTint(tint);
                d.setBounds(l, t, ri, b);
                d.draw(c);
                d.setTintList(null);
            } else {
                platePaint.setShader(null);
                platePaint.setColor(0xd80d0c1a);
                c.drawCircle(cx, cy, r * 0.72f, platePaint);
                platePaint.setColor(tint);
                c.drawCircle(cx, cy, r * 0.52f, platePaint);
            }
        }
    }

    Drawable createRowIcon(String title, String sprite, int plateColor, int glyphColor,
                           int shape, int sizePx) {
        Bitmap out = Bitmap.createBitmap(sizePx, sizePx, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(out);
        float unit = Math.max(1f, context.getResources().getDisplayMetrics().density * 0.75f);
        drawBlip(c, sizePx / 2f, sizePx / 2f, sizePx * 0.86f, title, sprite, plateColor, glyphColor, shape, unit);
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

    private static int blend(int a, int b, float ratio) {
        float inv = 1f - ratio;
        int r = Math.round(Color.red(a) * inv + Color.red(b) * ratio);
        int g = Math.round(Color.green(a) * inv + Color.green(b) * ratio);
        int bl = Math.round(Color.blue(a) * inv + Color.blue(b) * ratio);
        return Color.argb(Color.alpha(a),
                Math.max(0, Math.min(255, r)),
                Math.max(0, Math.min(255, g)),
                Math.max(0, Math.min(255, bl)));
    }

    private static float luminance(int color) {
        return (0.2126f * Color.red(color) + 0.7152f * Color.green(color) + 0.0722f * Color.blue(color)) / 255f;
    }

    static int rgb(int r, int g, int b) {
        return Color.rgb(Math.max(0, Math.min(255, r)),
                Math.max(0, Math.min(255, g)),
                Math.max(0, Math.min(255, b)));
    }
}
