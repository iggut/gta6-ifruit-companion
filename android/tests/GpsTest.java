package com.gta6.ifruit;

public final class GpsTest {
    private static void check(boolean condition) {
        if (!condition) throw new AssertionError();
    }
    public static void main(String[] args) {
        Handset.Drive pair = new Handset.Drive(600, 0, 8, 2000, 8, 765, "left", 90, "right", 60);
        Handset.Drive.Display page = new Handset.Drive.Display(pair, false);
        check(page.detail.equals("Then right in 60 m"));
        check(page.notice.contains("Then right in 60 m") && page.notice.contains("765 m remaining"));
        Handset.Drive invalid = new Handset.Drive(600, 0, 8, 2000, 8, 765, "left", 90, "right", 900);
        check(new Handset.Drive.Display(invalid, false).detail.equals("765 m remaining"));

        // Relative east/north offsets always refer to the very snapshot tapped.
        GpsPlan fix = new GpsPlan(29, 100, 1250);
        check(fix.fresh(100) && !fix.fresh(1350));
        check(fix.pick(100, 70, 200, 240, 4, 1350) == null);
        GpsPlan.Change change = fix.pick(90, 70, 200, 240, 4, 300);
        check(change.x == -40 && change.y == 200);
        check(change.json(1000).equals("{\"t\":\"gps\",\"action\":\"set\",\"revision\":29,\"x\":-40,\"y\":200}"));
        check(change.json(5000) == null);
        check(new GpsPlan(0, 100, 500).pick(90, 70, 200, 240, 4, 150) == null);
        check(fix.pick(80, 62, 100, 100, Float.NaN, 300) == null);
        check(fix.clear(230).json(400).equals("{\"t\":\"gps\",\"action\":\"clear\",\"revision\":29}"));
        check(fix.clear(1600) == null);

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
        check(voice.next("left", 190) && !voice.next("left", 170));
        check(voice.next("left", 30) && !voice.next("left", 29));
        check(!voice.next("", 0) && !voice.next("left", Double.NaN));
        check(voice.next("right", 20));
        System.out.println("Interactive GPS and consecutive turns passed");
    }
}
