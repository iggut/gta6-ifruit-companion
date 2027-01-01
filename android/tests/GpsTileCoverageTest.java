package com.gta6.ifruit;

/** Exercise the actual tile selection and request order without an Android Canvas. */
public final class GpsTileCoverageTest {
    private static void check(boolean ok, String why) {
        if (!ok) throw new AssertionError(why);
    }

    private static void viewport(int width, int height, double east, double north, int metres) {
        float w = width / 2f, h = height / 2f;
        float scale = (float)metres / Math.min(width, height);
        GpsTiles.Window window = new GpsTiles.Window();
        GpsMapProjection.Course course = new GpsMapProjection.Course();
        for (int degrees = 0; degrees < 360; degrees += 5) {
            float ahead = degrees == 0 ? 0 : height * (height > width ? .155f : .09f);
            course.set(degrees, ahead);
            float diagonal = (float)Math.hypot(w, h + ahead);
            window.set(east, north, degrees == 0 ? w : diagonal, degrees == 0 ? h : diagonal, scale);
            check(GpsTiles.validTile(window.z, window.x0, window.y0)
                    && GpsTiles.validTile(window.z, window.x1, window.y1), "invalid request near map edge");
            for (int corner = 0; corner < 4; corner++) {
                float dx = (corner & 1) == 0 ? .5f - w : w - .5f;
                float dy = (corner & 2) == 0 ? .5f - h : h - .5f;
                int tx = GpsTiles.worldToTile(east + course.inverseX(dx, dy) * scale, window.z);
                int ty = GpsTiles.worldToTile(north - course.inverseY(dx, dy) * scale, window.z);
                check(tx >= window.x0 && tx <= window.x1 && ty >= window.y0 && ty <= window.y1,
                        "corner lost at " + degrees + " degrees and " + metres + " m");
            }
        }
    }

    private static void scheduling() {
        GpsTiles.Requests next = new GpsTiles.Requests();
        next.reset(0);
        next.offer(1, -14, 8, 5);
        next.offer(1, -13, 8, 4);
        next.offer(3, -4, 1, 6);
        next.offer(3, -4, 1, 0); // a closer cell needs the same parent
        next.offer(1, -13, 6, 0);
        next.offer(3, -4, 1, 1);
        check(next.count == 3, "duplicate or unbounded requests");
        check(next.zoom[0] == 3 && next.x[0] == -4 && next.y[0] == 1, "lost coarse parent");
        check(next.zoom[1] == 1 && next.x[1] == -13 && next.y[1] == 6, "centre detail delayed");
        check(next.zoom[2] == 1 && next.x[2] == -13 && next.y[2] == 8, "wrong neighbouring tile");
        next.reset(3);
        next.offer(5, 10, 20, 0);
        check(next.count == 0, "queued stale viewport behind busy loaders");
        next.reset(2);
        next.offer(5, 10, 20, 65);
        next.offer(5, -3, -1, 0);
        check(next.count == 1 && next.x[0] == -3 && next.y[0] == -1, "failed to reprioritize pan");
    }

    private static void overview() {
        GpsMapProjection.Bounds bounds = GpsMapProjection.Bounds.of(-14336, -11264, 7168, 13312);
        GpsTiles.Window window = new GpsTiles.Window();
        for (int[] size : new int[][]{{1116,2480}, {2480,1116}, {1080,2520}, {1600,1600}}) {
            float scale = bounds.fit(size[0], size[1], 3f) / Math.min(size[0], size[1]);
            window.overview(bounds, scale);
            check(window.z == 4, "full map unnecessarily downsampled");
            check(window.cx == -1 && window.cy == 0, "focus follows player instead of world");
            check((window.x1-window.x0+1)*(window.y1-window.y0+1) <= 64, "overview tile budget");
            check(window.x0 == -4 && window.x1 == 2 && window.y0 == -4 && window.y1 == 3,
                    "missing border geometry");
        }
    }

    public static void main(String[] args) {
        for (int metres : new int[]{150, 300, 540, 1200, 4800, 19200}) {
            // REDMAGIC maploaded, checkmap and cleared, including negative tile boundaries.
            viewport(1116, 2480, -6805, 2243, metres);
            viewport(1116, 2480, -6321, 3282, metres);
            viewport(1116, 2480, -6285, 3076, metres);
            viewport(1116, 2480, -1, 4096, metres);
            viewport(2480, 1116, -6144, 4096, metres);
            viewport(1080, 2520, -22500, 22500, metres);
            viewport(1968, 2184, 20000, -21000, metres);
        }
        overview();
        scheduling();
        System.out.println("GPS corner coverage and tile request priority passed");
    }
}
