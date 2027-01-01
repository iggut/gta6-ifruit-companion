package com.gta6.ifruit;

/** The cold home screen can contain fully drawn icons over a flat grey placeholder. */
final class OpeningWallpaper {
    static final int SETTLE_MS = 320;

    static long waitMillis(long elapsed, int width, int height, Pixels pixels) {
        if (elapsed < SETTLE_MS) return SETTLE_MS - elapsed;
        if (elapsed >= 850 || !pending(width, height, pixels)) return 0;
        return 850 - elapsed;
    }

    interface Pixels { int at(int x, int y); }

    static boolean pending(int width, int height, Pixels pixels) {
        if (width < 64 || height < width) return false;
        // Probe the gutters outside the icon grid, avoiding the status bar and bezel.
        int grey = 0;
        for (int i = 2; i <= 9; i++) {
            int y = height * i / 10;
            int inset = width / 32;
            if (placeholder(pixels.at(inset, y))) grey++;
            if (placeholder(pixels.at(width - 1 - inset, y))) grey++;
        }
        return grey >= 13;
    }

    private static boolean placeholder(int pixel) {
        int r = pixel >> 16 & 255, g = pixel >> 8 & 255, b = pixel & 255;
        int low = Math.min(r, Math.min(g, b)), high = Math.max(r, Math.max(g, b));
        return low >= 160 && high <= 222 && high - low <= 18;
    }
}
