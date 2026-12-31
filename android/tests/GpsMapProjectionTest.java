package com.gta6.ifruit;

public final class GpsMapProjectionTest {
    private static void check(boolean value) {
        if (!value) throw new AssertionError();
    }
    public static void main(String[] args) {
        GpsMapProjection.Fix capture = GpsMapProjection.fix("runner-1", 200, 350);
        check(GpsMapProjection.fix("", 0, 0) == null);
        check(GpsMapProjection.fix("runner-1", Double.NaN, 0) == null);
        check(GpsMapProjection.fix("runner-1", 0, -10e10) == null);
        check(!capture.stationary(null));
        check(capture.stationary(GpsMapProjection.fix("runner-1", 202, 352)));
        check(!capture.stationary(GpsMapProjection.fix("runner-1", 204, 354)));
        check(!capture.stationary(GpsMapProjection.fix("runner-2", 200, 350)));
        GpsMapProjection frame = new GpsMapProjection(capture, 1200);
        check(frame.x(capture, 3) == 0 && frame.y(capture, 3) == 0 && frame.size(3) == 400);
        // Start close enough to see the road, respecting a closer manual zoom.
        check(frame.fit(1200) == 1200);
        GpsMapProjection local = new GpsMapProjection(capture, 680);
        check(local.fit(1200) == 600 && local.fit(300) == 300);
        check(new GpsMapProjection(capture, 235).fit(1200) == 150);
        // The player moves east and north. The saved picture moves west and down.
        GpsMapProjection.Fix current = GpsMapProjection.fix("runner-1", 320, 410);
        check(frame.compatible(current));
        check(frame.x(current, 3) == -40 && frame.y(current, 3) == 20);
        check(frame.x(current, 1.5f) == -80 && frame.size(1.5f) == 800);
        check(!frame.compatible(GpsMapProjection.fix("runner-2", 320, 410)));
        check(!frame.compatible(null));
        check(GpsMapProjection.validJpeg(2048, 2048, "image/jpeg"));
        check(!GpsMapProjection.validJpeg(2049, 2049, "image/jpeg"));
        check(!GpsMapProjection.validJpeg(0, 0, "image/jpeg"));
        check(!GpsMapProjection.validJpeg(1920, 1080, "image/jpeg"));
        check(!GpsMapProjection.validJpeg(640, 640, "image/png"));
        for (int width : new int[]{150, 400, 1200, 1800, 6550, 24000})
            check(Math.abs(GpsMapProjection.width(GpsMapProjection.progress(width)) - width) < width * .005);
        System.out.println("GPS still map projection and alignment passed");
    }
}
