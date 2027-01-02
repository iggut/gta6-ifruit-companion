package com.gta6.ifruit;

/** Dimensions for the floating controls above the full-screen map. */
final class CockpitLayout {
    private CockpitLayout() {}

    static int controlsWidthDp(boolean enabled, int widthDp, int heightDp) {
        if (!enabled || heightDp <= 0 || widthDp < 600) return 0;
        boolean expanded = widthDp >= 720 && heightDp >= 600 && heightDp < 2L * widthDp;
        if (widthDp <= heightDp && !expanded) return 0;
        return Math.min(300, Math.max(224, widthDp / 3));
    }
}
