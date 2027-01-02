package com.gta6.ifruit;

/** Pure geometry helpers for the side-by-side live phone and GPS layout. */
final class SplitLayout {
    static final float SPLIT_CORNER_DP = 20f;
    static final int DIVIDER_DP = 40;

    static final class Bounds {
        final int phoneLeft, phoneWidth, mapLeft, mapWidth, dividerLeft, dividerWidth;

        Bounds(int phoneLeft, int phoneWidth, int mapLeft, int mapWidth, int dividerLeft, int dividerWidth) {
            this.phoneLeft = phoneLeft;
            this.phoneWidth = phoneWidth;
            this.mapLeft = mapLeft;
            this.mapWidth = mapWidth;
            this.dividerLeft = dividerLeft;
            this.dividerWidth = dividerWidth;
        }
    }

    private SplitLayout() {}

    static boolean isAvailable(int width, int height, float density) {
        return width >= Math.round(640 * density) && height >= Math.round(300 * density)
                && (width > height || width >= Math.round(700 * density) && height < width * 1.6f);
    }

    static int clampPhoneWidth(int width, int space, float density) {
        int min = Math.round(184 * density);
        int max = space - Math.round(400 * density);
        return Math.max(min, Math.min(width, max));
    }

    static Bounds computeBounds(int totalWidth, int phoneWidth, float density, boolean phoneOnLeft) {
        int dividerWidth = Math.round(DIVIDER_DP * density);
        int space = totalWidth - dividerWidth;
        int clampedPhone = clampPhoneWidth(phoneWidth, space, density);
        int mapWidth = space - clampedPhone;
        int split = phoneOnLeft ? clampedPhone : mapWidth;
        return new Bounds(
                phoneOnLeft ? 0 : split + dividerWidth,
                clampedPhone,
                phoneOnLeft ? split + dividerWidth : 0,
                mapWidth,
                split,
                dividerWidth);
    }
}
