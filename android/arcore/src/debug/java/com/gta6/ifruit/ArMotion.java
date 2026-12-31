package com.gta6.ifruit;

/** AR camera movement, in metres relative to the preceding display-oriented pose. */
final class ArMotion {
    private float pendingX, pendingY;
    float right, up;

    void reset() {
        right = up = pendingX = pendingY = 0;
    }

    // False starts a new reference and invalidates outstanding UI movement.
    // A valid stationary sample is distinct from a tracking discontinuity.
    boolean sample(float x, float y, float z, float seconds) {
        // Treat a large correction as relocalization, never a pan. Check depth
        // too, even though the game's Camera has no continuous dolly input.
        float limit = .02f + seconds * 1.8f;
        if (!(seconds > 0 && seconds < .2f) || !(x*x + y*y + z*z <= limit*limit)) {
            reset();
            return false;
        }
        pendingX += x;
        pendingY += y;
        float distance = (float) Math.hypot(pendingX, pendingY);
        // Leave a small neutral zone to ignore hand tremor and tracking noise.
        // Decay sub-deadband drift so slow residual bias never accumulates past the threshold.
        if (distance <= .006f) {
            float keep = (float) Math.exp(-seconds / .5f);
            pendingX *= keep;
            pendingY *= keep;
            right = up = 0;
            return true;
        }
        float gain = (1 - .006f / distance) * (float) -Math.expm1(-seconds / .055f);
        right = pendingX * gain;
        up = pendingY * gain;
        pendingX -= right;
        pendingY -= up;
        return true;
    }
}
