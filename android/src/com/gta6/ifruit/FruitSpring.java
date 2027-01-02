package com.gta6.ifruit;

/** Pure-math analytic damped harmonic oscillator for spring animations. */
final class FruitSpring {
    private FruitSpring() {}

    /** Normalized so f(0) == 0 and f(1) == 1 across under-, critical-, and over-damped curves. */
    static float sample(float t, float dampingRatio, float frequency) {
        if (t <= 0f) return 0f;
        if (t >= 1f) return 1f;
        double zeta = Math.max(0.05, dampingRatio);
        double omega = Math.max(0.5, frequency);
        double rawEnd = raw(1.0, zeta, omega);
        if (Math.abs(rawEnd) < 1e-6) return t;
        double value = raw(t, zeta, omega) / rawEnd;
        return Double.isFinite(value) ? (float) value : t;
    }

    private static double raw(double t, double zeta, double omega) {
        if (zeta < 0.999) {
            double wd = omega * Math.sqrt(1.0 - zeta * zeta);
            double decay = Math.exp(-zeta * omega * t);
            return 1.0 - decay * (Math.cos(wd * t) + (zeta * omega / wd) * Math.sin(wd * t));
        }
        double decay = Math.exp(-omega * t);
        return 1.0 - decay * (1.0 + omega * t);
    }
}
