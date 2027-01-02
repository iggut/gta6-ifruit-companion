package com.gta6.ifruit;

public final class CockpitLayoutTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        require(CockpitLayout.controlsWidthDp(true, 412, 915) == 0, "portrait phone");
        require(CockpitLayout.controlsWidthDp(true, 599, 350) == 0, "narrow landscape");
        require(CockpitLayout.controlsWidthDp(true, 600, 350) == 224, "landscape minimum");
        require(CockpitLayout.controlsWidthDp(true, 780, 390) == 260, "landscape floating controls");
        require(CockpitLayout.controlsWidthDp(true, 750, 832) == 250, "Fold7 inner display");
        require(CockpitLayout.controlsWidthDp(true, 960, 820) == 300, "wide panel has a maximum width");
        require(CockpitLayout.controlsWidthDp(true, 720, 1480) == 0, "tall cover display");
        require(CockpitLayout.controlsWidthDp(true, 1427, 642) == 300, "REDMAGIC landscape");
        require(CockpitLayout.controlsWidthDp(false, 960, 820) == 0, "disabled cockpit");
    }
}
