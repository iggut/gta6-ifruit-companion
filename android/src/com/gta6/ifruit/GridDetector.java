package com.gta6.ifruit;

import android.graphics.Bitmap;

/**
 * Fast home-grid selection ring detector for the 512x1024 iFruit stream.
 *
 * Uses precomputed trig LUTs, region-only getPixels() (y in [320, 800)), reusable pixel/mask
 * buffers, and a neutral-white chroma check so colorful wallpaper stripes never cause false
 * positives while RGB_565 rounded white rings still match reliably (<2 ms per scan).
 */
public final class GridDetector {
    public static final int STREAM_W = 512;
    public static final int STREAM_H = 1024;
    private static final int ROI_Y0 = 320;
    private static final int ROI_Y1 = 800;
    private static final int ROI_H = ROI_Y1 - ROI_Y0;

    // Measured on GTA VI's 512x1024 iFruit home grid: 4 columns x 4 rows.
    public static final float[] GRID_COLS = {100f, 204f, 308f, 412f};
    public static final float[] GRID_ROWS = {376f, 492f, 608f, 724f};
    public static final float ROW_SPACING = 116f;
    private static final float RING_SCORE_MIN = 0.56f;

    private static final float[] COS8 = new float[8];
    private static final float[] SIN8 = new float[8];
    private static final float[] COS36 = new float[36];
    private static final float[] SIN36 = new float[36];

    static {
        for (int i = 0; i < 8; i++) {
            double rad = Math.toRadians(i * 45.0);
            COS8[i] = (float) Math.cos(rad);
            SIN8[i] = (float) Math.sin(rad);
        }
        for (int i = 0; i < 36; i++) {
            double rad = Math.toRadians(i * 10.0);
            COS36[i] = (float) Math.cos(rad);
            SIN36[i] = (float) Math.sin(rad);
        }
    }

    public static final class RingResult {
        public final int cx;
        public final int cy;
        public final int radius;
        public final float score;

        public RingResult(int cx, int cy, int radius, float score) {
            this.cx = cx;
            this.cy = cy;
            this.radius = radius;
            this.score = score;
        }
    }

    private final int[] pixels = new int[STREAM_W * ROI_H];
    private final boolean[] mask = new boolean[STREAM_W * ROI_H];

    /** Detects the selection ring in a 512x1024 Bitmap. Returns null if not found. */
    public synchronized RingResult detect(Bitmap bmp) {
        if (bmp == null || bmp.getWidth() != STREAM_W || bmp.getHeight() != STREAM_H) {
            return null;
        }
        bmp.getPixels(pixels, 0, STREAM_W, 0, ROI_Y0, STREAM_W, ROI_H);
        return detectRoi(pixels, mask);
    }

    /** Pure pixel-array detector usable directly from JVM unit tests. */
    public static RingResult detectFromFullArgb(int[] fullPixels, int width, int height) {
        if (fullPixels == null || width != STREAM_W || height != STREAM_H) return null;
        int[] roi = new int[STREAM_W * ROI_H];
        System.arraycopy(fullPixels, ROI_Y0 * STREAM_W, roi, 0, roi.length);
        return detectRoi(roi, new boolean[roi.length]);
    }

    private static RingResult detectRoi(int[] px, boolean[] mask) {
        final int n = STREAM_W * ROI_H;
        for (int i = 0; i < n; i++) {
            int p = px[i];
            int r = (p >> 16) & 0xFF;
            int g = (p >> 8) & 0xFF;
            int b = p & 0xFF;
            int max = r >= g ? (r >= b ? r : b) : (g >= b ? g : b);
            int min = r <= g ? (r <= b ? r : b) : (g <= b ? g : b);
            // Neutral bright white: rejects warm/cool wallpaper accents while tolerating JPEG & RGB_565 edges.
            mask[i] = min > 185 && (max - min) < 48;
        }

        int bestCx = -1, bestCy = -1, bestR = 0;
        float bestScore = 0f;

        // Fast pass: score all 16 known home-grid centers directly first (immune to text/widget starvation).
        for (int row = 0; row < GRID_ROWS.length; row++) {
            int gcy = Math.round(GRID_ROWS[row]);
            for (int col = 0; col < GRID_COLS.length; col++) {
                int gcx = Math.round(GRID_COLS[col]);
                for (int cy2 = gcy - 4; cy2 <= gcy + 4; cy2 += 2) {
                    int ry2 = cy2 - ROI_Y0;
                    for (int cx2 = gcx - 4; cx2 <= gcx + 4; cx2 += 2) {
                        for (int r = 42; r <= 46; r += 2) {
                            float sc = scoreThinRing(mask, cx2, ry2, r);
                            if (sc > bestScore) {
                                bestScore = sc;
                                bestCx = cx2;
                                bestCy = cy2;
                                bestR = r;
                            }
                        }
                    }
                }
            }
        }
        if (bestScore >= RING_SCORE_MIN) {
            return new RingResult(bestCx, bestCy, bestR, bestScore);
        }

        // Fallback coarse scan in case the icon grid shifts slightly.
        int refined = 0;
        outer:
        for (int cy = 336; cy <= 786; cy += 6) {
            int ry = cy - ROI_Y0;
            for (int cx = 48; cx <= 466; cx += 6) {
                int hit = 0;
                for (int d = 0; d < 8; d++) {
                    float ct = COS8[d], st = SIN8[d];
                    boolean ok = false;
                    for (int rr = 38; rr <= 50; rr += 2) {
                        if (isMask(mask, cx + ct * rr, ry + st * rr)) {
                            ok = true;
                            break;
                        }
                    }
                    if (ok) hit++;
                }
                if (hit < 6) continue;

                for (int cy2 = cy - 3; cy2 <= cy + 3; cy2 += 3) {
                    int ry2 = cy2 - ROI_Y0;
                    for (int cx2 = cx - 3; cx2 <= cx + 3; cx2 += 3) {
                        for (int r = 40; r <= 46; r += 3) {
                            float sc = scoreThinRing(mask, cx2, ry2, r);
                            if (sc > bestScore) {
                                bestScore = sc;
                                bestCx = cx2;
                                bestCy = cy2;
                                bestR = r;
                            }
                        }
                    }
                }
                if (++refined > 192) break outer;
            }
        }
        return bestScore >= RING_SCORE_MIN ? new RingResult(bestCx, bestCy, bestR, bestScore) : null;
    }

    private static float scoreThinRing(boolean[] mask, int cx, int ry, int r) {
        // Reject solid-white interiors (e.g. WhatUp chat bubbles / cards) that happen to share a bright edge.
        int innerWhite = 0;
        for (int dy = -12; dy <= 12; dy += 12) {
            for (int dx = -12; dx <= 12; dx += 12) {
                if (isMask(mask, cx + dx, ry + dy)) innerWhite++;
            }
        }
        if (innerWhite >= 7) return 0f;

        int thin = 0;
        for (int a = 0; a < 36; a++) {
            float ct = COS36[a], st = SIN36[a];
            boolean rw = isMask(mask, cx + ct * r, ry + st * r)
                    || isMask(mask, cx + ct * (r - 1), ry + st * (r - 1))
                    || isMask(mask, cx + ct * (r + 1), ry + st * (r + 1));
            if (rw && !isMask(mask, cx + ct * (r - 6), ry + st * (r - 6))
                    && !isMask(mask, cx + ct * (r + 6), ry + st * (r + 6))) {
                thin++;
            }
        }
        return thin / 36f;
    }

    private static boolean isMask(boolean[] mask, float xf, float yf) {
        int x = Math.round(xf);
        int y = Math.round(yf);
        return x >= 0 && y >= 0 && x < STREAM_W && y < ROI_H && mask[y * STREAM_W + x];
    }

    public static int nearestCol(float sx) {
        int best = 0;
        float bd = Float.MAX_VALUE;
        for (int c = 0; c < GRID_COLS.length; c++) {
            float d = Math.abs(sx - GRID_COLS[c]);
            if (d < bd) {
                bd = d;
                best = c;
            }
        }
        return best;
    }

    public static int nearestRow(float sy) {
        int best = 0;
        float bd = Float.MAX_VALUE;
        for (int r = 0; r < GRID_ROWS.length; r++) {
            float d = Math.abs(sy - GRID_ROWS[r]);
            if (d < bd) {
                bd = d;
                best = r;
            }
        }
        return best;
    }
}
