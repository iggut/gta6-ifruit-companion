package com.gta6.ifruit;

/** Keep game-world positions separate from capture-relative offsets. */
final class GpsMapProjection {
    static final int MIN = 150, MAX = 24000;
    static final float LEGACY_ZOOM_OUT = 19200f;

    // Preserve the original browsing distance, but also let a player at
    // either edge of the world inspect the opposite coast at close zoom.
    static float pan(float offset, double player, double low, double high) {
        double min = Math.min(-12000, low - player);
        double max = Math.max(12000, high - player);
        return (float)Math.max(min, Math.min(max, offset));
    }

    /** Host-supplied map frame, independent of which squares have streamed in.
     * Its centre stays fixed in the game world even while the player moves. */
    static final class Bounds {
        final float west, south, east, north;

        private Bounds(float west, float south, float east, float north) {
            this.west = west;
            this.south = south;
            this.east = east;
            this.north = north;
        }

        static Bounds of(double west, double south, double east, double north) {
            if (!(west >= -25000 && south >= -25000 && east <= 25000 && north <= 25000
                    && east - west >= MIN && north - south >= MIN)) return null;
            return new Bounds((float)west, (float)south, (float)east, (float)north);
        }

        float centerX() { return (west + east) / 2f; }
        float centerY() { return (south + north) / 2f; }

        // MapView uses metres along the shorter screen axis. Leave a small
        // horizontal gutter and keep the poles clear of the navigation cards.
        float fit(int width, int height, float density) {
            if (width <= 0 || height <= 0) return LEGACY_ZOOM_OUT;
            float insetY = Math.min(96 * density, height * .18f);
            float scale = Math.max((east - west) / (.94f * width),
                    (north - south) / (height - 2 * insetY));
            return scale * Math.min(width, height);
        }
    }

    /** Screen-space transform shared by map drawing, hit testing and panning.
     * X is right and Y is down. The host heading is clockwise from north. */
    static final class Course {
        private float c = 1, s;
        float degrees, ahead;
        void set(float angle, float offset) {
            degrees = angle;
            ahead = offset;
            c = (float)Math.cos(Math.toRadians(angle));
            s = (float)Math.sin(Math.toRadians(angle));
        }
        static float nearest(float from, float to) {
            return from + (float)Math.IEEEremainder(to - from, 360);
        }
        float x(float x, float y) { return c*x + s*y; }
        float y(float x, float y) { return c*y - s*x + ahead; }
        float inverseX(float x, float y) { return c*x - s*(y-ahead); }
        float inverseY(float x, float y) { return s*x + c*(y-ahead); }
    }

    static final class World {
        final double east, north;
        private World(double east, double north) { this.east = east; this.north = north; }

        static World at(double east, double north) {
            if (!(east >= -10500 && east <= 8000 && north >= -9000 && north <= 10500)) return null;
            return new World(east, north);
        }

        // Signed remainder gives a nearby grid line on either side of zero.
        float gridX(float step, float scale) { return (float)(-(east % step) / scale); }
        float gridY(float step, float scale) { return (float)((north % step) / scale); }
        String label() { return "X " + Math.round(east) + "   Y " + Math.round(north) + " m"; }
    }

    static final class Fix {
        final String origin;
        final double east, north;
        private Fix(String origin, double east, double north) {
            this.origin = origin;
            this.east = east;
            this.north = north;
        }
        boolean stationary(Fix sample) {
            return sample != null && origin.equals(sample.origin)
                    && Math.hypot(east - sample.east, north - sample.north) < 4;
        }
    }

    static Fix fix(String origin, double east, double north) {
        if (origin == null || origin.isEmpty() || origin.length() > 128
                || !(Math.abs(east) <= 25000 && Math.abs(north) <= 25000)) return null;
        return new Fix(origin, east, north);
    }

    static boolean validJpeg(int w, int h, String mime) {
        return w > 0 && w <= 2048 && w == h && "image/jpeg".equals(mime);
    }

    // Logarithmic steps allow fine alignment of either a city block or a region.
    static int width(int progress) {
        return (int)Math.round(MIN * Math.pow((double)MAX / MIN, progress / 1000.0));
    }
    static int progress(int width) {
        return (int)Math.round(1000 * Math.log((double)width / MIN) / Math.log((double)MAX / MIN));
    }

    final Fix center;
    final int metres;
    GpsMapProjection(Fix center, int metres) {
        this.center = center;
        this.metres = Math.max(MIN, Math.min(MAX, metres));
    }
    boolean compatible(Fix current) {
        return current != null && current.origin.equals(center.origin);
    }
    // Keep the standard zoom steps, without shrinking a closer view.
    float fit(float viewWidth) {
        while (viewWidth > metres && viewWidth > 150) viewWidth *= .5f;
        return viewWidth;
    }

    float x(Fix current, float scale) { return (float)((center.east - current.east) / scale); }
    float y(Fix current, float scale) { return (float)((current.north - center.north) / scale); }
    float size(float scale) { return metres / scale; }
}
