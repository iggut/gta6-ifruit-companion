package com.gta6.ifruit;

public final class CockpitLayoutTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        CockpitLayout.Plan portrait = CockpitLayout.compute(412, 915, false, true, true);
        require(portrait.mode == CockpitLayout.Mode.SINGLE_PANE && portrait.mapWeight == 1.0f, "portrait");
        require(!portrait.showStationStrip && portrait.minTouchTargetDp >= 48, "portrait touch target");

        CockpitLayout.Plan landscape = CockpitLayout.compute(780, 390, false, true, true);
        require(landscape.mode == CockpitLayout.Mode.LANDSCAPE_SPLIT, "landscape split");
        require(landscape.mapWeight > landscape.sideWeight && landscape.showStationStrip, "landscape weights");

        CockpitLayout.Plan foldInner = CockpitLayout.compute(960, 820, true, true, true);
        require(foldInner.mode == CockpitLayout.Mode.WIDE_COCKPIT, "Fold7 inner wide cockpit");
        require(foldInner.preserveCenterGutter && foldInner.minTouchTargetDp >= 48, "center gutter preserved");
    }
}
