package com.gta6.ifruit;

/**
 * Pure gesture recognizer for the iFruit touchscreen:
 * - Instant tap dispatch (< 18 dp slop, < 420 ms)
 * - Axis-locked drag with immediate first step at 32 dp and repeats every 50 dp
 * - Deliberate axis switching when perpendicular travel exceeds 55 dp & 1.7x primary
 * - Quick flick rescue on fast short swipes (>= 18 dp, < 240 ms, >= 260 dp/s)
 * - Long-press (420 ms) -> Action (X)
 * - Two-finger tap -> Back (B)
 * - Optional natural scroll (inverts vertical swipe direction)
 *
 * Kept free of Android framework classes so it can be unit-tested directly on JVM.
 */
public final class TouchController {
    public interface Callbacks {
        void onTap(float x, float y);
        void onDirection(String btn, int ms, float x, float y);
        void onBack(float x, float y);
        void onAction(float x, float y);
        void onWake();
    }

    public static final float TAP_SLOP_DP = 18f;
    public static final float AXIS_LOCK_DP = 14f;
    public static final float FIRST_STEP_DP = 32f;
    public static final float REPEAT_STEP_DP = 50f;
    public static final float SWITCH_PERP_DP = 55f;
    public static final float FLICK_MIN_DP = 18f;
    public static final float FLICK_VEL_DP_S = 260f;

    public static final long LONG_PRESS_MS = 420L;
    private static final long MENU_HOLD_MS = 800L;
    public static final long TAP_MAX_MS = LONG_PRESS_MS;
    public static final long FLICK_MAX_MS = 240L;
    public static final long TWO_FINGER_MAX_MS = 350L;
    public static final long SECOND_FINGER_MAX_MS = 175L;

    private static final int AXIS_NONE = 0;
    private static final int AXIS_X = 1;
    private static final int AXIS_Y = 2;
    private static final float EDGE_SLOP_DP = 26f;
    private static final float RAW_BACK_TRAVEL_DP = 30f;

    private final Callbacks callbacks;
    private float density;
    private boolean naturalScroll;
    private boolean sideways;

    private boolean active;
    private float downX, downY, lastX, lastY;
    private float accX, accY;
    private long downTimeMs;
    private boolean twoFingers, moved, movedForHold;
    private double furthest;
    private float secondX, secondY;
    private int lockedAxis;
    private int stepsSent;
    private boolean longPressFired;
    private boolean edgeStart, backArmed;

    public TouchController(Callbacks callbacks, float density) {
        this.callbacks = callbacks;
        this.density = Math.max(0.5f, density);
    }

    public void setDensity(float density) {
        this.density = Math.max(0.5f, density);
    }

    public void setNaturalScroll(boolean naturalScroll) {
        this.naturalScroll = naturalScroll;
    }

    // A landscape app can still be packed clockwise while Android is
    // locked to portrait. Convert only controller swipes. Raw drags are
    // decoded on the host from their original stream coordinates.
    void setSideways(boolean packed) { sideways = packed; }

    String displayDirection(String key) {
        if (!sideways) return key;
        switch (key) {
            case "UP": return "RIGHT";
            case "DOWN": return "LEFT";
            case "LEFT": return "UP";
            case "RIGHT": return "DOWN";
            default: return key;
        }
    }

    public void onDown(float x, float y, long timeMs) {
        onDown(x, y, timeMs, false);
    }

    void onDown(float x, float y, long timeMs, boolean controllerEdge) {
        edgeStart = controllerEdge;
        backArmed = false;
        active = true;
        downX = lastX = x;
        downY = lastY = y;
        accX = accY = 0f;
        downTimeMs = timeMs;
        twoFingers = moved = movedForHold = false;
        furthest = 0;
        lockedAxis = AXIS_NONE;
        stepsSent = 0;
        longPressFired = false;
    }

    // Raw and controller gestures share the same Back recognizer. A finger
    // that moved out and back before the second landed was still a drag.
    double trackFirst(float x, float y) {
        double distance = Math.hypot(x - downX, y - downY);
        furthest = Math.max(furthest, distance);
        if (distance >= TAP_SLOP_DP * density) moved = true;
        if (distance >= 8 * density) movedForHold = true;
        return distance;
    }

    // A focused editor owns the picture. Recognize only a short local tap,
    // without running the controller callbacks for movement, Select or Back.
    boolean finishLocalTap(float x, float y, long timeMs) {
        trackFirst(x, y);
        long duration = timeMs - downTimeMs;
        boolean tap = active && !twoFingers && !moved && duration >= 0 && duration < TAP_MAX_MS;
        onCancel();
        return tap;
    }

    enum RawLift { TAP, DRAG, CANCEL, BACK }
    enum RawEdge { WAIT, ARM, SCROLL }

    private boolean rawBackAt(float x, float y) {
        return x - downX >= RAW_BACK_TRAVEL_DP * density
                && Math.abs(y - downY) <= EDGE_SLOP_DP * density;
    }

    RawEdge rawEdgeMove(float x, float y) {
        // Once Back owns this contact a turn cannot start a new scroll.
        if (!active || twoFingers || backArmed) return RawEdge.WAIT;
        if (rawBackAt(x, y)) {
            backArmed = true;
            return RawEdge.ARM;
        }
        return Math.abs(y - downY) > EDGE_SLOP_DP * density ? RawEdge.SCROLL : RawEdge.WAIT;
    }

    // Coalescing can discard every intermediate move. If the finger left
    // the tap area and came back, a normal lift would then select the item.
    RawLift rawLift(float x, float y, float phoneHeight, boolean menuTouch,
                    long eventTimeMs, boolean edge) {
        if (!active || twoFingers || phoneHeight <= 0) return RawLift.CANCEL;
        double distance = trackFirst(x, y);
        if (edge) {
            // Android can deliver the entire swipe on UP. An armed swipe
            // ending short or outside the strip cancels like controller Back.
            if (rawBackAt(x, y)) return RawLift.BACK;
            if (backArmed) return RawLift.CANCEL;
        }
        // VISE measures travel against the fitted 2:1 screen (session.rs).
        // A short swipe still needs its final position, even in landscape.
        double radius = menuTouch ? 0.021 * phoneHeight : TAP_SLOP_DP * density;
        if (distance >= radius) return RawLift.DRAG;
        if (moved || furthest >= radius) return RawLift.CANCEL;
        // A rejected hold must not activate the short-tap action. The edge
        // strip defers DOWN until release, so it cannot establish a hold.
        long duration = eventTimeMs - downTimeMs;
        if (menuTouch && duration >= MENU_HOLD_MS && (edge || !validMenuHold(duration)))
            return RawLift.CANCEL;
        return RawLift.TAP;
    }

    private boolean validMenuHold(long duration) {
        return !longPressFired && !movedForHold && duration >= MENU_HOLD_MS && duration <= 30_000;
    }

    // Measure the actual stationary contact before the release enters the command queue.
    long menuHoldMs(float x, float y, long eventTimeMs, boolean menuTouch) {
        if (!menuTouch || !active || twoFingers) return 0;
        trackFirst(x, y);
        long duration = eventTimeMs - downTimeMs;
        return validMenuHold(duration) ? duration : 0;
    }

    void onSecondDown(float x, float y, float x2, float y2, long timeMs) {
        trackFirst(x, y);
        if (!active || twoFingers || moved || longPressFired || stepsSent > 0
                || timeMs - downTimeMs > SECOND_FINGER_MAX_MS) {
            onCancel();
            return;
        }
        secondX = x2;
        secondY = y2;
        twoFingers = true;
    }

    // Include the first lift itself. Android may coalesce the final move into it.
    void onTwoFingers(float x, float y, float x2, float y2, long timeMs, boolean lifting) {
        if (!active || !twoFingers) return;
        trackFirst(x, y);
        if (moved || Math.hypot(x2 - secondX, y2 - secondY) >= TAP_SLOP_DP * density
                || timeMs - downTimeMs >= TWO_FINGER_MAX_MS) {
            onCancel();
        } else if (lifting) {
            onCancel();
            callbacks.onBack(x, y);
        }
    }

    /** Called by the host timer at LONG_PRESS_MS after ACTION_DOWN. Returns true if X fired. */
    public boolean onLongPressTimer(boolean phoneOpen) {
        if (!active || !phoneOpen || twoFingers || backArmed || stepsSent > 0 || lockedAxis != AXIS_NONE || longPressFired) {
            return false;
        }
        longPressFired = true;
        callbacks.onAction(lastX, lastY);
        return true;
    }

    /** Returns true if a long-press timer should be cancelled because the finger moved past slop. */
    public boolean onMove(float x, float y, boolean phoneOpen) {
        if (!active) return false;
        trackFirst(x, y);
        float dx = x - lastX;
        float dy = y - lastY;
        lastX = x;
        lastY = y;

        float totalDx = x - downX;
        float totalDy = y - downY;
        boolean cancelLongPress = Math.hypot(totalDx, totalDy) >= AXIS_LOCK_DP * density;

        if (!phoneOpen || twoFingers || longPressFired) {
            return cancelLongPress;
        }

        // Android may still take this edge swipe and deliver CANCEL followed
        // by system Back. Never emit a direction or Back while it is armed.
        if (edgeStart && !backArmed) {
            if (Math.abs(totalDy) > EDGE_SLOP_DP * density || totalDx <= -FIRST_STEP_DP * density)
                edgeStart = false;
            else if (totalDx >= FIRST_STEP_DP * density) backArmed = true;
        }
        if (backArmed) return true;

        accX += dx;
        accY += dy;

        if (lockedAxis == AXIS_NONE) {
            float lockPx = AXIS_LOCK_DP * density;
            if (Math.hypot(accX, accY) >= lockPx) {
                lockedAxis = Math.abs(accX) >= Math.abs(accY) ? AXIS_X : AXIS_Y;
            }
        } else {
            // Allow deliberate perpendicular axis switch mid-drag.
            float switchPx = SWITCH_PERP_DP * density;
            float ax = Math.abs(accX), ay = Math.abs(accY);
            if (lockedAxis == AXIS_X && ay >= switchPx && ay > ax * 1.7f) {
                lockedAxis = AXIS_Y;
                accX = 0f;
            } else if (lockedAxis == AXIS_Y && ax >= switchPx && ax > ay * 1.7f) {
                lockedAxis = AXIS_X;
                accY = 0f;
            }
        }

        if (lockedAxis == AXIS_X) {
            float threshold = (stepsSent == 0 ? FIRST_STEP_DP : REPEAT_STEP_DP) * density;
            while (Math.abs(accX) >= threshold) {
                String btn = direction(true, accX);
                callbacks.onDirection(btn, 55, x, y);
                accX -= Math.signum(accX) * threshold;
                accY = 0f;
                stepsSent++;
                threshold = REPEAT_STEP_DP * density;
            }
        } else if (lockedAxis == AXIS_Y) {
            float threshold = (stepsSent == 0 ? FIRST_STEP_DP : REPEAT_STEP_DP) * density;
            while (Math.abs(accY) >= threshold) {
                String btn = direction(false, accY);
                callbacks.onDirection(btn, 55, x, y);
                accY -= Math.signum(accY) * threshold;
                accX = 0f;
                stepsSent++;
                threshold = REPEAT_STEP_DP * density;
            }
        }
        return cancelLongPress;
    }

    public void onUp(float x, float y, long timeMs, float vxPxPerSec, float vyPxPerSec, boolean phoneOpen) {
        if (!active) return;
        // Android can coalesce the last movement into ACTION_UP.
        if (twoFingers) {
            onCancel();
            return;
        }
        onMove(x, y, phoneOpen);
        active = false;
        float dx = x - downX;
        float dy = y - downY;
        double dist = Math.hypot(dx, dy);
        long dt = Math.max(0L, timeMs - downTimeMs);

        if (backArmed) {
            // Reversing the gesture cancels it without selecting what's underneath.
            if (phoneOpen && dx >= FIRST_STEP_DP * density && Math.abs(dy) <= EDGE_SLOP_DP * density)
                callbacks.onBack(x, y);
            return;
        }
        if (!phoneOpen) {
            if (!moved && dt < TAP_MAX_MS) {
                callbacks.onWake();
            }
            return;
        }
        if (longPressFired) {
            return;
        }
        if (stepsSent > 0) return;
        if (!moved && dt < TAP_MAX_MS) {
            callbacks.onTap(x, y);
            return;
        }
        double velDpS = Math.hypot(vxPxPerSec, vyPxPerSec) / density;
        if (dist >= FLICK_MIN_DP * density && dt < FLICK_MAX_MS && velDpS >= FLICK_VEL_DP_S) {
            boolean horizontal = Math.abs(dx) >= Math.abs(dy);
            callbacks.onDirection(direction(horizontal, horizontal ? dx : dy), 55, x, y);
        }
    }

    public void onCancel() {
        active = false;
        edgeStart = backArmed = false;
        longPressFired = false;
        stepsSent = 0;
        lockedAxis = AXIS_NONE;
    }

    private String direction(boolean horizontal, float delta) {
        if (horizontal != sideways) return delta > 0 ? "RIGHT" : "LEFT";
        boolean down = sideways ? delta < 0 : delta > 0;
        if (naturalScroll) down = !down;
        return down ? "DOWN" : "UP";
    }
}
