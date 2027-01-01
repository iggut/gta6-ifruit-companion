package com.gta6.ifruit;

/** Pure layout solver for CarPlay / Android Auto-style driving split screens (P8). */
final class CockpitLayout {
    enum Mode { SINGLE_PANE, LANDSCAPE_SPLIT, WIDE_COCKPIT }

    static final int MIN_TOUCH_DP = 48;

    static final class Plan {
        final Mode mode;
        final float mapWeight;
        final float sideWeight;
        final boolean showStationStrip;
        final boolean showAlertCard;
        final boolean preserveCenterGutter;
        final int minTouchTargetDp;

        Plan(Mode mode, float mapWeight, float sideWeight, boolean showStationStrip,
                boolean showAlertCard, boolean preserveCenterGutter, int minTouchTargetDp) {
            this.mode = mode;
            this.mapWeight = mapWeight;
            this.sideWeight = sideWeight;
            this.showStationStrip = showStationStrip;
            this.showAlertCard = showAlertCard;
            this.preserveCenterGutter = preserveCenterGutter;
            this.minTouchTargetDp = minTouchTargetDp;
        }
    }

    private CockpitLayout() {}

    static boolean isUnfoldedOrTablet(int widthDp, int heightDp) {
        int shorter = Math.min(widthDp, heightDp);
        int longer = Math.max(widthDp, heightDp);
        return shorter >= 600 && longer < shorter * 2L;
    }

    static Plan compute(boolean enabled, int widthDp, int heightDp, boolean unfoldedOrTablet,
            boolean hasAlert, boolean hasStations) {
        if (!enabled) {
            return new Plan(Mode.SINGLE_PANE, 1.0f, 0.0f, false, hasAlert, false, MIN_TOUCH_DP);
        }
        return compute(widthDp, heightDp, unfoldedOrTablet, hasAlert, hasStations);
    }

    static Plan compute(int widthDp, int heightDp, boolean unfoldedOrTablet,
            boolean hasAlert, boolean hasStations) {
        boolean landscape = widthDp > heightDp;
        if (unfoldedOrTablet && widthDp >= 720) {
            return new Plan(Mode.WIDE_COCKPIT, 0.5f, 0.5f, hasStations, hasAlert, true, MIN_TOUCH_DP);
        }
        if (landscape && widthDp >= 600) {
            return new Plan(Mode.LANDSCAPE_SPLIT, 0.58f, 0.42f, hasStations, hasAlert, false, MIN_TOUCH_DP);
        }
        return new Plan(Mode.SINGLE_PANE, 1.0f, 0.0f, false, hasAlert, false, MIN_TOUCH_DP);
    }
}
