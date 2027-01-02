package com.gta6.ifruit;

/** Keep the revision with its east/north selection. MapView converts from
 * the current screen rotation and pan before submitting an offset. */
final class GpsPlan {
    private static final long HOLD_MS = 6000;
    private final long revision, received, expires;
    private volatile long invalidated = Long.MAX_VALUE;
    final boolean readOnly;

    GpsPlan(long revision, long received, long lifetime) {
        this(revision, received, lifetime, false);
    }

    GpsPlan(long revision, long received, long lifetime, boolean readOnly) {
        this.readOnly = readOnly;
        this.revision = revision;
        this.received = received;
        expires = received + (lifetime > 0 && lifetime <= 1600 ? lifetime : 0);
    }

    private boolean valid(long now) {
        return revision > 0 && revision <= 0xffffffffL && expires > received && now >= received;
    }

    private long deadline() { return Math.min(expires, invalidated); }

    boolean fresh(long now) {
        return valid(now) && now < deadline();
    }

    boolean writable(long now) {
        return !readOnly && fresh(now);
    }

    /** Keep the map legible through a brief dropout. This never extends authority to act. */
    boolean visible(long now) {
        return valid(now) && now < deadline() + HOLD_MS;
    }

    /** Milliseconds left to the next change in presentation, or zero once hidden. */
    long nextTransition(long now) {
        if (!visible(now)) return 0;
        return deadline() - now + (fresh(now) ? 0 : HOLD_MS);
    }

    /** A missing response and a negative server response use the same lifecycle. */
    static GpsPlan receive(GpsPlan previous, GpsPlan sample, long now) {
        boolean current = sample != null && sample.fresh(now);
        if (previous != null && (!current || sample.readOnly || !previous.fresh(now)))
            previous.invalidated = Math.min(previous.invalidated, now);
        if (current) return sample;
        return previous != null && previous.visible(now) ? previous : null;
    }

    Change pick(float x, float y, int width, int height, float scale, long now) {
        if (width <= 0 || height <= 0 || !(x >= 0 && x <= width && y >= 0 && y <= height)
                || !(scale > 0) || !Float.isFinite(scale)) return null;
        return select(Math.round((x - width / 2f) * scale), Math.round((height / 2f - y) * scale), now);
    }

    Change select(int east, int north, long now) {
        if (east < -20000 || east > 20000 || north < -20000 || north > 20000
                || !writable(now)) return null;
        return new Change("set", false, east, north);
    }

    Change teleport(int east, int north, long now) {
        if (east < -20000 || east > 20000 || north < -20000 || north > 20000
                || !writable(now)) return null;
        return new Change("teleport", false, east, north);
    }

    Change clear(long now) {
        return writable(now) ? new Change("clear", true, 0, 0) : null;
    }

    final class Change {
        final String action;
        final int x, y;
        final boolean clear;
        Change(boolean clear, int x, int y) {
            this(clear ? "clear" : "set", clear, x, y);
        }
        Change(String action, boolean clear, int x, int y) {
            this.action = action;
            this.clear = clear;
            this.x = x;
            this.y = y;
        }
        boolean isTeleport() { return "teleport".equals(action); }
        long remaining(long now) {
            // Leave margin for the original sample age and wire delay (host limit 6 s).
            return now < received || now >= invalidated ? 0 : Math.max(0, 4000 - (now - received));
        }
        String json(long now) {
            if (remaining(now) == 0) return null;
            return "{\"t\":\"gps\",\"action\":\"" + action
                    + "\",\"revision\":" + revision + (clear ? "" : ",\"x\":" + x + ",\"y\":" + y) + "}";
        }
    }

    static boolean matches(String name, String query) {
        String key = name.toLowerCase(java.util.Locale.ROOT).replace('_', ' ');
        for (String word : query.trim().toLowerCase(java.util.Locale.ROOT).split("\\s+"))
            if (!key.contains(word)) return false;
        return true;
    }

    static int minutes(double metres, double speed) {
        if (!(metres > 0 && metres <= 100000)) return 0;
        // A stopped vehicle should not show infinite time. Use a city pace until moving.
        double pace = speed >= 3 ? Math.min(speed, 38) : 12;
        return Math.max(1, (int)Math.ceil(metres / (60 * pace)));
    }

    static float span(double speed) {
        return speed < 0 ? 540 : (float)Math.min(1500, 420 + 28 * speed);
    }

    /** Reserve symbol, route and text bounds in screen pixels before labelling
     * each point. Try both sides and leave crowded markers accessible by tap. */
    static final class Labels {
        // Up to 200 visible POIs, 121 route segments, pin, player, zoom rail and six labels.
        private final float[] bounds = new float[4 * (200 + 121 + 3 + 6)];
        private float w, h, unit;
        private int used;

        void reset(float halfWidth, float halfHeight, float unit) {
            reset(halfWidth, halfHeight, unit, 0, 0);
        }
        void reset(float halfWidth, float halfHeight, float unit, float carX, float carY) {
            used = 0;
            w = halfWidth - 5 * unit;
            h = halfHeight - Math.min(92 * unit, halfHeight * .44f);
            this.unit = unit;
            dot(carX, carY, 17);
            reserve(halfWidth - 64 * unit, -77 * unit, halfWidth, 77 * unit);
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
        private boolean available(float l, float t, float r, float b) {
            if (l < -w || r > w || t < -h || b > h) return false;
            for (int i = 0; i < used; i += 4) {
                if (r >= bounds[i] && b >= bounds[i+1] && l <= bounds[i+2] && t <= bounds[i+3])
                    return false;
            }
            return true;
        }
        // Leave space around each overview dot without shifting it from its
        // in-game position. The original POI list still handles taps and search.
        boolean landmark(float x, float y) {
            float pad = 7 * unit;
            if (!available(x - pad, y - pad, x + pad, y + pad)) return false;
            dot(x, y, 7);
            return true;
        }
        float place(float x, float y, float width) { return place(x, y, width, 4); }
        float place(float x, float y, float width, float iconRadius) {
            float gap = (iconRadius + 7) * unit;
            float t = y - 10 * unit, b = y + 10 * unit;
            if (t < -h || b > h) return Float.NaN;
            for (int side = 0; side < 2; side++) {
                float text = side == 0 ? x + gap : x - width - gap;
                float l = text - 4 * unit, r = text + width + 4 * unit;
                if (available(l, t, r, b)) {
                    reserve(l, t, r, b);
                    return text;
                }
            }
            return Float.NaN;
        }
    }

    private static double urgentDistance(double speed) {
        return Math.min(75, Math.max(16, 3 * speed));
    }

    /** Only these local phrases can be sent to Android speech or played from resources. */
    enum Cue {
        ON("Spoken guidance enabled."),
        ARRIVED("You have arrived."),
        LEFT("Turn left now."),
        LEFT_SOON("Prepare to turn left."),
        RIGHT("Turn right now."),
        RIGHT_SOON("Prepare to turn right."),
        KEEP_LEFT("Stay left."),
        KEEP_LEFT_SOON("Prepare to keep left."),
        KEEP_RIGHT("Stay right."),
        KEEP_RIGHT_SOON("Prepare to keep right."),
        U_TURN("Turn around."),
        U_TURN_SOON("Prepare to turn around.");

        final String text;
        Cue(String text) { this.text = text; }

        // Use full units on local speech engines. Avoid a long preview when the
        // junction is close. Unrecognized map strings can never become speech.
        String speech(Handset.Drive drive, boolean miles) {
            if (!name().endsWith("_SOON")) return text;
            // Budget until the urgent cue, which replaces any ongoing speech.
            // A two-turn instruction took up to 4.36 s on the test handset.
            double room = drive.ahead - urgentDistance(drive.speed);
            if (room < 4 * drive.speed) return text;
            String distance = miles ? 25 * Math.round(drive.ahead / (.3048 * 25)) + " feet"
                    : 10 * Math.round(drive.ahead / 10) + " meters";
            String then = previewFollowing(drive) ? instruction(drive.following) : "";
            return "In " + distance + ", " + instruction(drive.action) + "."
                    + (then.isEmpty() ? "" : " Then " + then + ".");
        }

        private boolean previewFollowing(Handset.Drive drive) {
            return name().endsWith("_SOON") && drive.gap <= 100
                    && drive.ahead - urgentDistance(drive.speed) >= 5.5 * drive.speed
                    && !instruction(drive.following).isEmpty();
        }

        // Only the original speech budget determines whether a second clause
        // is playing. Slowing down or approaching the junction cannot add one.
        boolean followingChanged(Handset.Drive spoken, Handset.Drive current) {
            return previewFollowing(spoken)
                    && (!spoken.following.equals(current.following) || current.gap > 100);
        }

        private static String instruction(String turn) {
            switch (turn) {
                case "left": return "turn left";
                case "right": return "turn right";
                case "keep_left": return "keep left";
                case "keep_right": return "keep right";
                case "u_turn": return "turn around";
                default: return "";
            }
        }
    }

    /** Detects clearing or replacing a waypoint without using absolute coordinates. */
    static final class PinTracker {
        private String origin;
        private int targetX, targetY;
        private boolean active;

        boolean resetNeeded(String session, boolean pin, boolean hasOffset,
                            int offsetX, int offsetY, int pinX, int pinY) {
            if (!pin) {
                boolean was = active;
                active = false;
                origin = null;
                return was;
            }
            if (session == null || session.isEmpty() || !hasOffset) {
                active = true;
                origin = null;
                return false;
            }
            int x = offsetX + pinX, y = offsetY + pinY;
            boolean changed = active && origin != null && (!origin.equals(session)
                    || Math.hypot(x - targetX, y - targetY) > 15);
            active = true;
            origin = session;
            targetX = x;
            targetY = y;
            return changed;
        }

        void clear() {
            active = false;
            origin = null;
        }
    }

    /** One preview and one short instruction per junction. Allow more lead time
     * at highway speeds. Repeated status/map frames must never repeat a cue. */
    static final class Voice {
        private String last = "";
        private int stage;
        private double afterTurn, previewDistance;
        private long previewAt;
        private final boolean oncePerTurn;

        Voice() { this(false); }
        Voice(boolean oncePerTurn) { this.oncePerTurn = oncePerTurn; }

        void clear() {
            last = "";
            stage = 0;
        }

        // The road remaining beyond the junction stays constant as we approach.
        // This distinguishes two rights even if the nearer one passed during a
        // gap in updates. Allow a few metres of route sampling error.
        boolean sameTurn(Handset.Drive drive) {
            return last.equals(drive.action) && Math.abs(drive.road - drive.ahead - afterTurn) <= 4;
        }

        // Keep a near-identical preview together when the game replans mid-sentence.
        // The imminent instruction at each junction is never subject to this guard.
        boolean samePreview(Handset.Drive drive, long at) {
            return stage == 1 && last.equals(drive.action) && at - previewAt < 2500
                    && Math.abs(previewDistance - drive.ahead) < 15;
        }

        // Enter at 35 m, leave at 40 m so small route corrections cannot
        // interrupt arrival speech or re-arm the final turn.
        boolean stillArrived(Handset.Drive drive) {
            return last.equals("arrived") && drive.direct >= 0
                    && drive.direct < 40 && drive.road < 40;
        }

        Cue next(Handset.Drive drive) {
            return next(drive, System.nanoTime() / 1_000_000L);
        }

        Cue next(Handset.Drive drive, long at) {
            // A lost sample cancels playback but does not mean the pin was removed.
            if (drive == null) return null;
            if (drive.direct < 0) {
                clear();
                return null;
            }
            if (stillArrived(drive)) return null;
            if (last.equals("arrived")) clear();
            if (drive.direct < 35 && drive.road < 35) {
                last = "arrived";
                stage = 0;
                return Cue.ARRIVED;
            }
            if (drive.action.isEmpty() || drive.speed < .8) return null;
            double ahead = drive.ahead;
            if (!sameTurn(drive)) {
                afterTurn = drive.road - ahead;
                stage = samePreview(drive, at) ? 1 : 0;
                last = drive.action;
            }
            if (ahead > Math.min(250, Math.max(150, 10 * drive.speed))) return null;
            double urgent = urgentDistance(drive.speed);
            boolean now = ahead <= urgent;
            // A reroute can start just outside the urgent window. Leave time
            // for a short preview to finish before the next instruction.
            if (!now && ahead - urgent < 2 * drive.speed) return null;
            if (stage >= (now && !oncePerTurn ? 2 : 1)) return null;
            stage = now ? 2 : 1;
            if (!now) {
                previewAt = at;
                previewDistance = ahead;
            }
            switch (last) {
                case "left": return now ? Cue.LEFT : Cue.LEFT_SOON;
                case "right": return now ? Cue.RIGHT : Cue.RIGHT_SOON;
                case "keep_left": return now ? Cue.KEEP_LEFT : Cue.KEEP_LEFT_SOON;
                case "keep_right": return now ? Cue.KEEP_RIGHT : Cue.KEEP_RIGHT_SOON;
                case "u_turn": return now ? Cue.U_TURN : Cue.U_TURN_SOON;
                default: return null;
            }
        }
    }
}
