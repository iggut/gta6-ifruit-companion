package com.gta6.ifruit;

/** Gyro angular increments in radians. Keeps the original Steady response as the default. */
final class CameraMotion {
    static final int RAW = 0, STEADY = 1, CINEMA = 2, GLIDE = 3;
    private final Handset.Gyro pan = new Handset.Gyro(), tilt = new Handset.Gyro();
    private float heldYaw, heldPitch;
    private int preset = STEADY;
    private boolean locked;
    float yaw, pitch;

    void set(int profile, boolean horizonLock) {
        preset = profile >= RAW && profile <= GLIDE ? profile : STEADY;
        locked = horizonLock;
        reset();
    }

    void reset() {
        pan.reset();
        tilt.reset();
        yaw = pitch = heldYaw = heldPitch = 0;
    }

    void step(float dx, float dy, float vertical, float seconds) {
        if (!(seconds > 0 && seconds < .2f) || !Float.isFinite(vertical)
                || !(Math.abs(dx) <= .7f && Math.abs(dy) <= .7f)) {
            reset();
            return;
        }
        yaw = preset == RAW ? dx : pan.step(dx * Handset.yawWeight(vertical), seconds);
        pitch = locked ? 0 : preset == RAW ? dy : tilt.step(dy, seconds);
        if (preset == RAW || preset == STEADY) return;

        // An exponential follow in angular space. Store the unspent rotation rather
        // than scaling down the pan, so a steady sweep ends on its intended frame.
        float tau = preset == CINEMA ? .058f : .125f;
        float blend = (float) -Math.expm1(-seconds / tau);
        heldYaw += yaw;
        heldPitch += pitch;
        yaw = heldYaw * blend;
        pitch = heldPitch * blend;
        heldYaw -= yaw;
        heldPitch -= pitch;
    }
}
