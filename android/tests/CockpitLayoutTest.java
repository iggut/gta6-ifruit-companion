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
        require(foldInner.preserveCenterGutter && foldInner.mapWeight == foldInner.sideWeight
                && foldInner.minTouchTargetDp >= 48, "equal panes center the gutter");
        CockpitLayout.Plan foldInnerPortrait = CockpitLayout.compute(true, 750, 832,
                CockpitLayout.isUnfoldedOrTablet(750, 832), true, true);
        require(foldInnerPortrait.mode == CockpitLayout.Mode.WIDE_COCKPIT
                && foldInnerPortrait.preserveCenterGutter, "Fold7 inner at default density in portrait");

        CockpitLayout.Plan disabled = CockpitLayout.compute(false, 960, 820, true, true, true);
        require(disabled.mode == CockpitLayout.Mode.SINGLE_PANE && disabled.mapWeight == 1.0f, "disabled forces single pane");
        require(!disabled.showStationStrip && !disabled.preserveCenterGutter, "disabled clears split flags");

        require(!CockpitLayout.isUnfoldedOrTablet(915, 412), "landscape phone is not tablet");
        require(!CockpitLayout.isUnfoldedOrTablet(1427, 642),
                "REDMAGIC landscape stays in the phone layout at its large logical size");
        CockpitLayout.Plan phoneLand = CockpitLayout.compute(true, 915, 412,
                CockpitLayout.isUnfoldedOrTablet(915, 412), true, false);
        require(phoneLand.mode == CockpitLayout.Mode.LANDSCAPE_SPLIT, "landscape phone split");
        require(!phoneLand.preserveCenterGutter && !phoneLand.showStationStrip, "no gutter or stations when absent");

        require(CockpitLayout.isUnfoldedOrTablet(960, 820), "Fold7 inner is unfolded/tablet");
        CockpitLayout.Plan wideNoStations = CockpitLayout.compute(true, 960, 820,
                CockpitLayout.isUnfoldedOrTablet(960, 820), false, false);
        require(wideNoStations.mode == CockpitLayout.Mode.WIDE_COCKPIT && wideNoStations.preserveCenterGutter, "wide cockpit");
        require(!wideNoStations.showStationStrip && !wideNoStations.showAlertCard, "optional strips hidden");
    }
}
