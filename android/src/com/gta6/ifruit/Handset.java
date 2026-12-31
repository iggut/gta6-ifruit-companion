package com.gta6.ifruit;

/** Pure handset policies. Gyro inputs are angular deltas in radians. */
final class Handset {
    private static final String[] ARROWS = {"↑", "↗", "→", "↘", "↓", "↙", "←", "↖"};
    static boolean showCall(String ticket, String current, long now, long expires, boolean acted) {
        return !acted && now < expires && !current.isEmpty() && current.equals(ticket);
    }

    static String direction(double degrees) {
        if (!Double.isFinite(degrees))
            return "";
        return ARROWS[(int) Math.round((degrees % 360) / 45) & 7];
    }

    static final class Drive {
        private static final String[] COMPASS = {"Ahead", "Ahead right", "Right", "Behind right",
                "Behind", "Behind left", "Left", "Ahead left"};
        final int lifetime;
        private final double direct, angle, speed, road, gap;
        final double ahead;
        private final String following;
        private final String action;
        private final boolean measured;

        Drive(double metres, double angle, double estimate, int remaining) {
            this(metres, angle, estimate, remaining, -1, -1, "", -1);
        }

        Drive(double metres, double angle, double estimate, int remaining, double vehicle,
              double road, String turn, double ahead) {
            this(metres, angle, estimate, remaining, vehicle, road, turn, ahead, "", -1);
        }

        Drive(double metres, double angle, double estimate, int remaining, double vehicle,
              double road, String turn, double ahead, String next, double gap) {
            lifetime = Math.min(3500, Math.max(0, remaining));
            direct = metres >= 0 && metres < 100000 && Double.isFinite(angle) ? metres : -1;
            this.angle = angle % 360;
            measured = vehicle >= 0 && vehicle <= 150;
            speed = measured ? vehicle : estimate >= 0 && estimate <= 120 ? estimate : -1;
            this.road = direct >= 0 && road >= 5 && road < 100000 ? road : -1;
            this.ahead = ahead;
            action = ahead >= 0 && ahead <= this.road ? turn : "";
            this.gap = gap;
            following = gap > 0 && ahead + gap <= this.road ? next : "";
        }

        static String range(double metres, boolean miles) {
            if (miles) return metres < 160.9344 ? Math.round(metres / .3048) + " ft"
                    : String.format(java.util.Locale.US, "%.2f mi", metres / 1609.344);
            return metres < 1000 ? Math.round(metres) + " m"
                    : String.format(java.util.Locale.US, "%.1f km", metres / 1000);
        }

        static final class Display {
            final String speed, units, distance, heading, detail, notice, description;
            enum Symbol { BEARING, TURN, KEEP, U_TURN, ROUTE, ARRIVED, PIN }
            final Symbol symbol;
            final double bearing;
            Display(Drive d, boolean miles) {
                speed = d.speed < 0 ? "—" : Long.toString(Math.round(d.speed * (miles ? 3600 / 1609.344 : 3.6)));
                units = (d.measured || d.speed < 0 ? "" : "Est. ") + (miles ? "mph" : "km/h");
                String spoken = d.speed < 0 ? "Speed unavailable" : (d.measured ? "" : "Estimated ")
                        + speed + (miles ? " miles per hour" : " kilometres per hour");
                String instruction = "";
                double arrow = Double.NaN;
                switch (d.action) {
                    case "left": instruction = "Turn left"; arrow = -90; break;
                    case "right": instruction = "Turn right"; arrow = 90; break;
                    case "keep_left": instruction = "Keep left"; arrow = -45; break;
                    case "keep_right": instruction = "Keep right"; arrow = 45; break;
                    case "u_turn": instruction = "U-turn"; arrow = 180; break;
                }
                if (d.direct < 0) {
                    distance = "Set a waypoint";
                    heading = "Navigation";
                    detail = "On the game map";
                    symbol = Symbol.PIN;
                    bearing = Double.NaN;
                    notice = "Driving · Set a waypoint on the game map";
                    description = spoken + ". Set a waypoint";
                } else if (d.direct < 35 && d.road < 35) {
                    distance = "At waypoint";
                    heading = "Arrived";
                    detail = "Within " + range(35, miles);
                    symbol = Symbol.ARRIVED;
                    bearing = Double.NaN;
                    notice = "Waypoint reached";
                    description = spoken + ". At waypoint";
                } else if (d.road > 0) {
                    String total = range(d.road, miles);
                    bearing = arrow;
                    if (instruction.isEmpty()) {
                        distance = total;
                        heading = "Follow route";
                        detail = "Remaining";
                        symbol = Symbol.ROUTE;
                        notice = "Follow route · " + total + " remaining";
                    } else {
                        distance = range(d.ahead, miles);
                        heading = instruction;
                        String then = "";
                        switch (d.following) {
                            case "left": then = "left"; break;
                            case "right": then = "right"; break;
                            case "keep_left": then = "keep left"; break;
                            case "keep_right": then = "keep right"; break;
                            case "u_turn": then = "U-turn"; break;
                        }
                        detail = then.isEmpty() ? total + " remaining"
                                : "Then " + then + " in " + range(d.gap, miles);
                        symbol = d.action.equals("u_turn") ? Symbol.U_TURN
                                : d.action.startsWith("keep_") ? Symbol.KEEP : Symbol.TURN;
                        notice = instruction + " in " + distance
                                + (then.isEmpty() ? "" : " · " + detail) + " · " + total + " remaining";
                    }
                    description = spoken + ". " + notice;
                } else {
                    bearing = d.angle;
                    String side = COMPASS[(int) Math.round(bearing / 45) & 7];
                    distance = range(d.direct, miles);
                    heading = "Direct to pin";
                    detail = side;
                    symbol = Symbol.BEARING;
                    notice = direction(bearing) + "  Direct to pin · " + distance;
                    description = spoken + ". Direct to waypoint, " + side + ", " + distance;
                }
            }
        }
    }

    static boolean validIcon(String value) {
        return value != null && value.matches("[0-9a-f]{16}") && !value.equals("0000000000000000")
                && !value.equals("54632661c87478b8");
    }

    // atan2(y,x) becomes undefined when the lens points straight up or
    // down. Fade only yaw near that pole. Pitch and touch still work.
    static float yawWeight(float vertical) {
        float t = Math.max(0, Math.min(1, (.995f - Math.abs(vertical)) / .045f));
        return t * t * (3 - 2 * t);
    }

    static final class Gyro {
        private float rising, falling, previousRate, velocity, trend, steady;
        private float pan, fine, follow, hold, activity;

        void reset() {
            rising = falling = previousRate = velocity = trend = steady = pan = fine = follow = hold = activity = 0;
        }

        private static float blend(float x) {
            x = Math.min(1, Math.max(0, x));
            return x * x * (3 - 2 * x);
        }

        float step(float delta, float seconds) {
            if (!Float.isFinite(delta) || !(seconds > 0 && seconds < .2f)) {
                reset();
                return 0;
            }
            float quick = (float) -Math.expm1(-seconds / .021f);
            float smooth = (float) -Math.expm1(-seconds / .038f);
            // Estimate the sustained turn separately from hand tremor. Speed
            // up the estimate when two consecutive samples agree that the
            // turn has changed by at least .30 rad/s in the same direction.
            float rate = delta / seconds;
            float change = rate - steady, prior = previousRate - steady;
            float alpha = (float) -Math.expm1(-seconds / .075f);
            // Keep the peak through a brief stop even when the sustained
            // estimate below snaps to zero after two agreeing samples.
            activity = Math.max(Math.abs(rate), activity * (1 - alpha));
            // Repeated increases and decreases are evidence of shake.
            // A single acceleration has no opposing movement to count.
            float diff = rate - previousRate;
            rising = rising * (1 - alpha) + Math.max(0, diff);
            falling = falling * (1 - alpha) + Math.max(0, -diff);
            float jitter = Math.min(.20f, Math.min(rising, falling));
            previousRate = rate;
            float agreed = change * prior > 0 ? Math.min(Math.abs(change), Math.abs(prior)) : 0;
            alpha += (1 - alpha) * blend((agreed - jitter - .30f) / .22f);
            velocity += alpha * (rate - velocity);
            trend += alpha * (velocity - trend);
            steady += alpha * (trend - steady);

            // Send the sustained part down the quick path. Never borrow
            // displacement from a future sample or move against a reversal.
            float speed = Math.abs(steady);
            float sustained = speed * blend((speed - .37f) / .28f);
            float turn = delta * steady > 0
                    ? Math.copySign(Math.min(Math.abs(delta), sustained * seconds), delta) : 0;
            // Respond to a large flick even on its first sample.
            turn += (delta - turn) * blend((Math.abs(rate) - .85f) / .25f);
            pan += turn;
            fine += delta - turn;
            float direct = quick * pan;
            pan -= direct;
            float first = smooth * fine;
            fine -= first;
            follow += first;
            float second = smooth * follow;
            follow -= second;
            // At the start of a pan the two paths can briefly add up to
            // more than the input speed. Defer only the overlap, so either
            // path can still finish after a stop or a direction change.
            float total = direct + second;
            float recent = Math.max(Math.abs(rate), Math.max(Math.abs(velocity), Math.abs(trend)));
            float limit = Math.max(1.06f * recent * seconds, Math.max(Math.abs(direct), Math.abs(second)));
            if (Math.abs(total) > limit) {
                float output = Math.copySign(limit, total);
                follow += total - output;
                total = output;
            }
            // Only damp small, alternating movements. A constant slow pan
            // has zero jitter. Return any deferred angle gradually even
            // after a stop. Limit the extra lag to 1.5 mrad per axis.
            float motion = Math.max(speed, Math.max(Math.abs(velocity), activity * .40f));
            float weight = 1 - blend((motion - .030f) / .065f);
            float stored = weight * blend(jitter / .025f) * total;
            float previous = hold;
            float retain = (float) Math.exp(-seconds / .065f);
            hold = Math.max(-.0015f, Math.min(.0015f, (hold + stored) * retain));
            // Releasing a deferred angle into a new turn can create a
            // larger stick command than either movement alone. Keep the
            // larger component and defer any overlap. At rest the stored
            // component must still be able to drain on its own.
            float result = total + (previous - hold);
            float ceiling = Math.max(Math.abs(total), Math.abs(previous) * (1 - retain));
            if (Math.abs(result) > ceiling) {
                float allowed = Math.copySign(ceiling, result);
                hold += result - allowed;
                return allowed;
            }
            return result;
        }
    }

    static final class Dedup {
        private final int[] ids = new int[32];
        private final long[] times = new long[32];
        private int index;
        boolean first(int id, long now) {
            if (id <= 0)
                return false;
            for (int i = 0; i < ids.length; i++)
                if (ids[i] == id) {
                    // Count silence since the last snapshot carrying this ID.
                    // A continuous stream must never bring back a dismissed text.
                    boolean quiet = now - times[i] > 10000;
                    times[i] = now;
                    return quiet;
                }
            times[index] = now;
            ids[index] = id;
            index = (index + 1) % ids.length;
            return true;
        }
    }
}
