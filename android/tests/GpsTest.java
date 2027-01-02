package com.gta6.ifruit;

import java.io.File;
import java.util.HashSet;
import java.util.Set;

public final class GpsTest {
    private static Handset.Drive drive(String turn, double metres, double speed) {
        return new Handset.Drive(600, 0, -1, 2000, speed, 680 + metres, turn, metres);
    }

    private static String preview(double ahead, double speed, boolean miles) {
        Handset.Drive turn = new Handset.Drive(200, 45, -1, 1500, speed, 350,
                "right", ahead, "left", 40);
        return GpsPlan.Cue.RIGHT_SOON.speech(turn, miles);
    }

    private static Handset.Drive sample(double road, double ahead, double speed) {
        return new Handset.Drive(170, 0, -1, 2000, speed, road, "right", ahead);
    }

    // PengVIn drive, delta 152.6–163.7 s. A 1.776 s gap expires the map just
    // before the first right. The second right is 159.9 m farther down the road.
    private static void missedMapSample() {
        GpsPlan.Voice voice = new GpsPlan.Voice();
        check(voice.next(sample(271.4, 73.2, 1.50)) == GpsPlan.Cue.RIGHT_SOON);
        check(voice.next(sample(237.4, 39.3, 12.26)) == null);
        check(voice.next(sample(231.9, 33.7, 12.15)) == GpsPlan.Cue.RIGHT);
        check(voice.next(sample(209.0, 10.8, 11.50)) == null);
        check(voice.next(null) == null);
        check(voice.next(sample(204.0, 5.8, 11.11)) == null);
        check(voice.next(sample(198.9, .7, 10.53)) == null);
        check(voice.next(sample(194.1, 155.9, 9.98)) == null);
        check(voice.next(sample(185.4, 147.2, 9.17)) == GpsPlan.Cue.RIGHT_SOON);
        check(voice.next(sample(58.3, 20.0, 10.0)) == GpsPlan.Cue.RIGHT);
        // Two close junctions can pass between updates even if distance never increases.
        check(voice.next(null) == null);
        check(voice.next(sample(35.3, 15.0, 10.0)) == GpsPlan.Cue.RIGHT);
    }

    private static void changingApproach() {
        // PengVIn recalculated while reversing. Two similar left previews
        // arrived 1.38 s apart before either junction was near.
        GpsPlan.Voice v = new GpsPlan.Voice();
        check(v.next(new Handset.Drive(373, 0, -1, 2000, 2, 662.2, "left", 61.6), 21100)
                == GpsPlan.Cue.LEFT_SOON);
        check(v.next(new Handset.Drive(376, 0, -1, 2000, 1.84, 636.2, "left", 53.6), 22480)
                == null);
        check(v.next(new Handset.Drive(362, 0, -1, 2000, 8, 598.7, "left", 16.1), 38630)
                == GpsPlan.Cue.LEFT);
        check(v.next(new Handset.Drive(350, 0, -1, 2000, 10, 580, "left", 15), 39900)
                == GpsPlan.Cue.LEFT);
    }

    private static void mapViewport() {
        check(GpsTiles.zoomForView(256, 384, 1) == 0);
        // The diagonal includes the forward look-ahead during rotation.
        float side = (float)Math.hypot(720, 1600 + 3200 * .155f);
        float scale = 540f / 1440f;
        int level = GpsTiles.zoomForView(side, side, scale);
        check(level > GpsTiles.zoomForScale(scale));
        double tiles = 1 + Math.ceil(2 * side * scale / GpsTiles.tileSpan(level));
        check(tiles * tiles <= 64);
        check(GpsTiles.zoomForView(side, side, 25) == GpsTiles.MAX_ZOOM);

        GpsPlan.Labels layout = new GpsPlan.Labels();
        layout.reset(200, 400, 1, 0, 150);
        check(layout.place(60, 20, 65, 12) < 60); // choose the side away from zoom controls
        check(Float.isNaN(layout.place(0, 150, 50, 9))); // car sits below centre
        check(Float.isNaN(layout.place(0, -325, 50, 9))); // guidance card

        // A crowded overview keeps the original coordinates, reserves only
        // visible dots, and scales the separation with display density.
        for (float unit : new float[]{1, 3}) {
            layout.reset(200 * unit, 400 * unit, unit, -80 * unit, 25 * unit);
            check(!layout.landmark(-70 * unit, 25 * unit)); // player
            check(!layout.landmark(160 * unit, 20 * unit)); // zoom controls
            check(!layout.landmark(0, -350 * unit)); // guidance card
            check(layout.landmark(0, 0));
            check(!layout.landmark(0, 0));
            check(!layout.landmark(8 * unit, 0));
            check(layout.landmark(16 * unit, 0));
            layout.reset(200 * unit, 400 * unit, unit, -80 * unit, 25 * unit);
            check(layout.landmark(8 * unit, 0)); // new view
        }

        // Densest permitted scene still has space for six names next to large icons.
        layout.reset(400, 600, 1);
        layout.dot(220, 210, 10);
        for (int i = 0; i < 121; i++) layout.route(190, i, 192, i + 1);
        for (int i = 0; i < 200; i++) {
            if (i < 6) layout.dot(-150, -200 + 45 * i, 18);
            else layout.dot(-320, 350, 18);
        }
        for (int i = 0; i < 6; i++) check(layout.place(-150, -200 + 45 * i, 70, 17) > -132);
    }

    private static void check(boolean condition) {
        if (!condition) throw new AssertionError();
    }
    public static void main(String[] args) {
        missedMapSample();
        mapViewport();
        // Both drives rerouted with just half a second between the first
        // U-turn preview and the urgent threshold. A full preview won't fit.
        GpsPlan.Voice reroute = new GpsPlan.Voice();
        check(reroute.next(drive("u_turn", 42, 12.3)) == null);
        check(reroute.next(drive("u_turn", 36, 12.2)) == GpsPlan.Cue.U_TURN);
        check(reroute.next(drive("u_turn", 31, 12.2)) == null);
        changingApproach();
        // Stock Vodka replaced a nearby second left during the first sentence.
        Handset.Drive original = new Handset.Drive(372, 0, 2, 2000, 2, 662, "left", 62, "left", 18);
        Handset.Drive replanned = new Handset.Drive(375, 0, 2, 2000, 2, 638, "left", 54, "right", 384);
        check(GpsPlan.Cue.LEFT_SOON.followingChanged(original, replanned));
        check(!GpsPlan.Cue.LEFT.followingChanged(original, replanned));
        check(!GpsPlan.Cue.LEFT_SOON.followingChanged(replanned, original));
        check(!GpsPlan.Cue.LEFT_SOON.followingChanged(original, original));
        Handset.Drive pair = new Handset.Drive(600, 0, 8, 2000, 8, 765, "left", 90, "right", 60);
        Handset.Drive.Display page = new Handset.Drive.Display(pair, false);
        check(page.detail.equals("Then right in 60 m"));
        check(page.notice.contains("Then right in 60 m") && page.notice.contains("765 m remaining"));
        check(GpsPlan.Cue.LEFT_SOON.speech(pair, false).equals("In 90 meters, turn left. Then turn right."));
        check(GpsPlan.Cue.LEFT_SOON.speech(pair, true).equals("In 300 feet, turn left. Then turn right."));
        check(GpsPlan.Cue.LEFT.speech(pair, false).equals("Turn left now."));
        check(GpsPlan.Cue.RIGHT_SOON.speech(drive("right", 123, 12), false).equals("In 120 meters, turn right."));
        // At 10 m/s the urgent cue begins at 30 m. At 50 m only two
        // seconds remain, even though the turn itself is five seconds away.
        check(preview(50, 10, true).equals("Prepare to turn right."));
        check(preview(69, 10, false).equals("Prepare to turn right."));
        check(preview(70, 10, false).equals("In 70 meters, turn right."));
        check(preview(84, 10, false).equals("In 80 meters, turn right."));
        check(preview(85, 10, false).equals("In 90 meters, turn right. Then turn left."));
        // At walking speed use the 16 m floor. At high speed use the 75 m cap.
        check(preview(22, 2, false).equals("Prepare to turn right."));
        check(preview(240, 30, false).equals("In 240 meters, turn right. Then turn left."));
        Handset.Drive invalid = new Handset.Drive(600, 0, 8, 2000, 8, 765, "left", 90, "right", 900);
        check(new Handset.Drive.Display(invalid, false).detail.equals("765 m remaining"));

        // Relative east/north offsets always refer to the very snapshot tapped.
        GpsPlan fix = new GpsPlan(29, 100, 1250);
        check(fix.fresh(100) && !fix.fresh(1350));
        check(fix.pick(100, 70, 200, 240, 4, 1350) == null);
        GpsPlan.Change change = fix.pick(90, 70, 200, 240, 4, 300);
        check(change.x == -40 && change.y == 200);
        check(change.json(1000).equals("{\"t\":\"gps\",\"action\":\"set\",\"revision\":29,\"x\":-40,\"y\":200}"));
        check(change.remaining(99) == 0 && change.remaining(300) == 3800);
        check(change.remaining(4099) == 1 && change.json(4099) != null);
        check(change.remaining(4100) == 0 && change.json(4100) == null);
        check(change.json(5000) == null);
        check(new GpsPlan(0, 100, 500).pick(90, 70, 200, 240, 4, 150) == null);
        check(fix.pick(80, 62, 100, 100, Float.NaN, 300) == null);
        check(fix.clear(230).json(400).equals("{\"t\":\"gps\",\"action\":\"clear\",\"revision\":29}"));
        check(fix.clear(1600) == null);

        // Opt-in teleport command keeps revision binding and freshness limits.
        GpsPlan.Change tp = fix.teleport(120, -45, 300);
        check(tp != null && tp.isTeleport() && !tp.clear);
        check(tp.json(1000).equals("{\"t\":\"gps\",\"action\":\"teleport\",\"revision\":29,\"x\":120,\"y\":-45}"));
        check(tp.json(5000) == null);
        check(fix.teleport(30000, 0, 300) == null);
        check(fix.teleport(0, 0, 1600) == null);

        // Tile coordinate math and zoom clamping match server-side rasterizer.
        check(GpsTiles.zoomForScale(0.1f) == GpsTiles.MIN_ZOOM);
        check(GpsTiles.zoomForScale(1.0f) == 0);
        check(GpsTiles.zoomForScale(2.0f) == 1);
        check(GpsTiles.zoomForScale(120.0f) == GpsTiles.MAX_ZOOM);
        check(GpsTiles.tileSpan(0) == 256f && GpsTiles.tileSpan(1) == 512f);
        check(GpsTiles.worldToTile(-1.0, 0) == -1 && GpsTiles.worldToTile(256.0, 0) == 1);
        check(GpsTiles.tileToWorld(-1, 0) == -256.0 && GpsTiles.tileToWorld(2, 1) == 1024.0);
        check(GpsTiles.validTile(0, 5, -5) && !GpsTiles.validTile(9, 0, 0) && !GpsTiles.validTile(0, 300, 0));
        check(GpsTiles.key(0, 1, 2) != GpsTiles.key(0, 2, 1) && GpsTiles.key(0, -1, -2) != GpsTiles.key(1, -1, -2));

        // Original map glyph mapping, drawable coverage and zoom threshold rules.
        String[] pengvinLabels = {
            "Food", "Clothing", "Weapons", "Garage", "Bank", "House",
            "Boat workshop", "Vehicle respray", "Fuel", "Safehouse",
            "Hospital", "Barber", "Tattoo", "Police", "Nightlife",
            "Nightclub", "Bar", "Cinema", "Airfield", "Helipad",
            "Marina", "Dock", "Pawnshop", "Jeweller", "Liquor store",
            "Mod shop", "Gym", "Mission", "Shop or activity", "Landmark"
        };
        for (String label : pengvinLabels) {
            check(!"poi".equals(GpsGlyph.key(label, "")));
        }
        check("poi".equals(GpsGlyph.key("Point of interest", "")));
        check("favourite".equals(GpsGlyph.key("★ Home", "")));
        check("mission".equals(GpsGlyph.key("◆ Mission", "")));
        check("mission".equals(GpsGlyph.key("◆ Find the dock", "")));
        check("poi".equals(GpsGlyph.key(null, null)));
        check("poi".equals(GpsGlyph.key("", "")));
        Set<String> seenKeys = new HashSet<>();
        for (String key : GpsGlyph.KEYS) {
            check(seenKeys.add(key));
            check(new File("../res/drawable/map_glyph_" + key + ".xml").isFile());
        }
        check(GpsIcons.lookAtZoom(0.5f, 0.4f, 0.1f) == 2);
        check(GpsIcons.lookAtZoom(5.0f, 0.4f, 0.1f) == 1);
        check(GpsIcons.lookAtZoom(25.0f, 0.4f, 0.1f) == 0);

        // Searching should outlive the opening sample while preserving the tapped identity.
        check(GpsPlan.matches("Shop or activity", "  ACTIVITY "));
        check(!GpsPlan.matches("Garage", "market"));
        check(GpsPlan.matches("Food", ""));

        // Names stay clear of every dot and route segment, not only the last name drawn.
        GpsPlan.Labels layout = new GpsPlan.Labels();
        layout.reset(150, 230, 1);
        layout.dot(0, 40, 4);
        layout.dot(30, 40, 4);
        float left = layout.place(0, 40, 65);
        check(left + 65 < -4);
        check(!Float.isNaN(layout.place(0, -105, 65)));
        check(Float.isNaN(layout.place(-45, 45, 65)));
        layout.reset(150, 230, 1);
        layout.route(35, -75, 35, -10);
        check(layout.place(20, -38, 72) < 0);
        check(Float.isNaN(layout.place(10, 214, 72)));
        layout.reset(150, 230, 1);
        check(layout.place(0, 40, 65) > 4);

        GpsPlan.Voice voice = new GpsPlan.Voice();
        check(voice.next(drive("left", 190, 0)) == null);
        check(voice.next(drive("left", 350, 20)) == null);
        check(voice.next(drive("left", 190, 20)) == GpsPlan.Cue.LEFT_SOON);
        check(voice.next(drive("left", 190, 20)) == null);
        check(voice.next(drive("left", 75, 18)) == null);
        check(voice.next(drive("left", 30, 18)) == GpsPlan.Cue.LEFT);
        check(voice.next(drive("left", 29, 0)) == null);
        check(voice.next(drive("left", 33, 18)) == null);
        check(voice.next(drive("left", 3, 10)) == null);
        // The next junction can also be a left turn.
        check(voice.next(new Handset.Drive(600, 0, -1, 2000, 10, 661, "left", 21))
                == GpsPlan.Cue.LEFT);
        check(voice.next(drive("right", 22, 12)) == GpsPlan.Cue.RIGHT);
        check(voice.next(new Handset.Drive(600, 0, 1, 2000, 1, 765, "left", 61, "left", 18))
                == GpsPlan.Cue.LEFT_SOON);
        check(voice.next(new Handset.Drive(600, 0, 1, 2000, 1, 720, "left", 13, "left", 18))
                == GpsPlan.Cue.LEFT);
        check(voice.next(new Handset.Drive(600, 0, 1, 2000, 1, 716, "left", 9, "left", 18))
                == null);
        check(voice.next(drive("left", 18, 1)) == GpsPlan.Cue.LEFT_SOON);
        check(voice.next(drive("keep_left", 22, 2)) == GpsPlan.Cue.KEEP_LEFT_SOON);
        check(voice.next(drive("keep_right", 10, 2)) == GpsPlan.Cue.KEEP_RIGHT);
        check(voice.next(drive("u_turn", 60, 24)) == GpsPlan.Cue.U_TURN);
        check(voice.next(drive("left", Double.NaN, 15)) == null);
        check(voice.next(drive("made_up", 30, 15)) == null);
        check(voice.next(drive("right", 30, -1)) == null);
        check(voice.next(new Handset.Drive(700, 0, 12, 1000, -1, 780, "right", 100))
                == GpsPlan.Cue.RIGHT_SOON);
        check(voice.next(null) == null);
        check(voice.next(drive("right", 100, 12)) == null);
        check(voice.next(new Handset.Drive(-1, 0, 12, 1000)) == null);
        check(voice.next(drive("right", 100, 12)) == GpsPlan.Cue.RIGHT_SOON);
        Handset.Drive arrived = new Handset.Drive(24, 0, 0, 1000);
        check(voice.next(arrived) == GpsPlan.Cue.ARRIVED && voice.next(arrived) == null);
        // Route sampling around the arrival boundary must not alternate
        // between "arrived" and an immediate turn.
        Handset.Drive edge = new Handset.Drive(34, 0, -1, 1000, 5, 36, "right", 8);
        check(voice.next(edge) == null);
        check(voice.next(arrived) == null);
        check(voice.next(new Handset.Drive(36, 0, -1, 1000)) == null);
        check(voice.next(arrived) == null);
        // A new route can be long even if the pin is across the street.
        check(voice.next(new Handset.Drive(34, 0, -1, 1000, 5, 95, "right", 8))
                == GpsPlan.Cue.RIGHT);
        check(voice.next(arrived) == GpsPlan.Cue.ARRIVED);
        voice.clear();
        check(voice.next(arrived) == GpsPlan.Cue.ARRIVED);
        // Leaving without a turn also re-arms arrival.
        check(voice.next(new Handset.Drive(60, 0, -1, 1000)) == null);
        check(voice.next(arrived) == GpsPlan.Cue.ARRIVED);
        // Direct waypoint replacement resets arrival and turn state without clearing first.
        GpsPlan.PinTracker tracker = new GpsPlan.PinTracker();
        check(!tracker.resetNeeded("s1", true, true, 0, 0, 140, 140));
        check(!tracker.resetNeeded("s1", true, true, 80, 0, 62, 138));
        check(tracker.resetNeeded("s1", true, true, 80, 0, 112, 138));
        check(!tracker.resetNeeded("s1", true, true, 90, 0, 102, 138));
        check(tracker.resetNeeded("s2", true, true, 90, 0, 102, 138));
        check(tracker.resetNeeded("s2", false, true, 90, 0, 0, 0));
        check(!tracker.resetNeeded("s2", false, true, 90, 0, 0, 0));
        // Minimal frames lacking origin/offset stay quiet while pinned, yet still reset on clear.
        check(!tracker.resetNeeded("s2", true, true, 0, 0, 100, 100));
        check(!tracker.resetNeeded("", true, false, 0, 0, 500, 500));
        check(!tracker.resetNeeded("s2", true, true, 0, 0, 100, 100));
        check(tracker.resetNeeded("", false, false, 0, 0, 0, 0));
        tracker.clear();
        check(!tracker.resetNeeded("s1", true, true, 0, 0, 100, 100));
        // Every fixed prompt ships in the direct SDK build, without installing TTS.
        for (GpsPlan.Cue cue : GpsPlan.Cue.values()) {
            java.io.File asset = new java.io.File("../res/raw/gps_"
                    + cue.name().toLowerCase(java.util.Locale.ROOT) + ".ogg");
            check(asset.isFile() && asset.length() > 1000 && asset.length() < 30000);
        }
        System.out.println("Interactive GPS and consecutive turns passed");
    }
}
