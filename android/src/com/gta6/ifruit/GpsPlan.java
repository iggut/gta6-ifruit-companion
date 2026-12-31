package com.gta6.ifruit;

/** A diagram is always north up, centred on the car. Keep its revision with a
 * selected offset while a newer diagram may arrive in the background. */
final class GpsPlan {
    private final long revision, received, expires;
    GpsPlan(long revision, long received, long lifetime) {
        this.revision = revision;
        this.received = received;
        expires = received + Math.min(1600, lifetime);
    }

    boolean fresh(long now) {
        return revision > 0 && revision <= 0xffffffffL && now >= received && now < expires;
    }

    Change pick(float x, float y, int width, int height, float scale, long now) {
        if (width <= 0 || height <= 0 || !(x >= 0 && x <= width && y >= 0 && y <= height)
                || !(scale > 0) || !Float.isFinite(scale)) return null;
        return select(Math.round((x - width / 2f) * scale), Math.round((height / 2f - y) * scale), now);
    }

    Change select(int east, int north, long now) {
        if (east < -20000 || east > 20000 || north < -20000 || north > 20000
                || !fresh(now)) return null;
        return new Change(false, east, north);
    }

    Change clear(long now) {
        return fresh(now) ? new Change(true, 0, 0) : null;
    }

    final class Change {
        final int x, y;
        final boolean clear;
        Change(boolean clear, int x, int y) {
            this.clear = clear;
            this.x = x;
            this.y = y;
        }
        String json(long now) {
            // Leave margin for the original sample age and wire delay (host limit 6 s).
            if (now < received || now - received >= 4000) return null;
            return "{\"t\":\"gps\",\"action\":\"" + (clear ? "clear" : "set")
                    + "\",\"revision\":" + revision + (clear ? "" : ",\"x\":" + x + ",\"y\":" + y) + "}";
        }
    }

    static boolean matches(String name, String query) {
        return name.toLowerCase(java.util.Locale.ROOT).contains(query.trim().toLowerCase(java.util.Locale.ROOT));
    }

    /** Reserve symbol, route and text bounds in screen pixels before labelling
     * each point. Try both sides and leave crowded markers accessible by tap. */
    static final class Labels {
        // At most 80 dots, 121 road segments, a final line, the pin, player and 4 names.
        private final float[] bounds = new float[4 * 209];
        private float w, h, unit;
        private int used;

        void reset(float halfWidth, float halfHeight, float unit) {
            used = 0;
            w = halfWidth - 5 * unit;
            h = halfHeight - 25 * unit;
            this.unit = unit;
            dot(0, 0, 17);
        }
        private void reserve(float l, float t, float r, float b) {
            bounds[used++] = l;
            bounds[used++] = t;
            bounds[used++] = r;
            bounds[used++] = b;
        }
        void dot(float x, float y, float radius) {
            float pad = radius * unit;
            reserve(x - pad, y - pad, x + pad, y + pad);
        }
        void route(float x, float y, float xx, float yy) {
            float pad = 3 * unit;
            reserve(Math.min(x, xx) - pad, Math.min(y, yy) - pad,
                    Math.max(x, xx) + pad, Math.max(y, yy) + pad);
        }
        float place(float x, float y, float width) {
            float t = y - 10 * unit, b = y + 10 * unit;
            if (t < -h || b > h) return Float.NaN;
            for (int side = 0; side < 2; side++) {
                float text = side == 0 ? x + 10 * unit : x - width - 10 * unit;
                float l = text - 4 * unit, r = text + width + 4 * unit;
                if (l < -w || r > w) continue;
                int i = 0;
                while (i < used && (r < bounds[i] || b < bounds[i+1]
                        || l > bounds[i+2] || t > bounds[i+3])) i += 4;
                if (i == used) {
                    reserve(l, t, r, b);
                    return text;
                }
            }
            return Float.NaN;
        }
    }

    /** Say each maneuver once when approaching, and once when imminent. */
    static final class Voice {
        private String last = "";
        private int stage;
        boolean next(String turn, double ahead) {
            if (turn.isEmpty() || !(ahead >= 0) || ahead > 250) {
                stage = 0;
                last = "";
                return false;
            }
            if (!last.equals(turn)) {
                stage = 0;
                last = turn;
            }
            int now = ahead <= 45 ? 2 : 1;
            if (now <= stage) return false;
            stage = now;
            return true;
        }
    }
}
