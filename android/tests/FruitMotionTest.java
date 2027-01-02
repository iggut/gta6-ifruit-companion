package com.gta6.ifruit;

public final class FruitMotionTest {
    private static void require(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }

    public static void main(String[] args) {
        // 1. Exact spring endpoints and finiteness across 101 samples.
        require(FruitSpring.sample(0f, 0.72f, 10f) == 0f, "under-damped start must be 0");
        require(FruitSpring.sample(1f, 0.72f, 10f) == 1f, "under-damped end must be 1");
        require(FruitSpring.sample(0f, 1.0f, 10f) == 0f, "critical start must be 0");
        require(FruitSpring.sample(1f, 1.0f, 10f) == 1f, "critical end must be 1");

        float maxUnder = 0f;
        float prevCritical = -1f;
        for (int i = 0; i <= 100; i++) {
            float t = i / 100f;
            float u = FruitSpring.sample(t, 0.62f, 11f);
            float c = FruitSpring.sample(t, 1.0f, 10f);
            require(Float.isFinite(u), "under-damped sample not finite at t=" + t);
            require(Float.isFinite(c), "critical sample not finite at t=" + t);
            if (u > maxUnder) maxUnder = u;
            require(c <= 1.0001f, "critical damping must not overshoot: " + c + " at t=" + t);
            require(c >= prevCritical - 1e-5f, "critical damping must be monotonic at t=" + t);
            prevCritical = c;
        }
        require(maxUnder > 1.01f, "under-damped spring should overshoot slightly, max=" + maxUnder);

        // 2. Out-of-range clamping.
        require(FruitSpring.sample(-0.5f, 0.72f, 10f) == 0f, "negative t clamps to 0");
        require(FruitSpring.sample(1.5f, 0.72f, 10f) == 1f, "t > 1 clamps to 1");

        // 3. Split geometry availability and pane invariants.
        float d = 2.625f; // Typical phone/foldable density
        require(!SplitLayout.isAvailable(1080, 2520, d), "portrait phone must not split");
        require(SplitLayout.isAvailable(2400, 1040, d), "landscape phone must split");
        require(SplitLayout.isAvailable(2160, 2350, d), "unfolded square-ish display must split");
        require(!SplitLayout.isAvailable(1000, 600, d), "narrow window below 640dp must not split");

        int total = 2400;
        int div = Math.round(SplitLayout.DIVIDER_DP * d);
        int space = total - div;
        int min = Math.round(184 * d);
        int max = space - Math.round(400 * d);
        require(SplitLayout.clampPhoneWidth(0, space, d) == min, "clamp low");
        require(SplitLayout.clampPhoneWidth(total, space, d) == max, "clamp high");

        for (boolean phoneOnLeft : new boolean[]{true, false}) {
            for (int req : new int[]{0, 520, 900, 2000}) {
                SplitLayout.Bounds b = SplitLayout.computeBounds(total, req, d, phoneOnLeft);
                require(b.dividerWidth == div, "divider width mismatch");
                require(b.phoneWidth >= min && b.phoneWidth <= max, "phone width out of bounds: " + b.phoneWidth);
                require(b.phoneWidth + b.mapWidth + b.dividerWidth == total, "widths must sum to total");
                if (phoneOnLeft) {
                    require(b.phoneLeft == 0, "phoneLeft must be 0 when on left");
                    require(b.phoneLeft + b.phoneWidth == b.dividerLeft, "phone must touch divider");
                    require(b.dividerLeft + b.dividerWidth == b.mapLeft, "divider must touch map");
                    require(b.mapLeft + b.mapWidth == total, "map must reach right edge");
                } else {
                    require(b.mapLeft == 0, "mapLeft must be 0 when swapped");
                    require(b.mapLeft + b.mapWidth == b.dividerLeft, "map must touch divider");
                    require(b.dividerLeft + b.dividerWidth == b.phoneLeft, "divider must touch phone");
                    require(b.phoneLeft + b.phoneWidth == total, "phone must reach right edge");
                }
            }
        }
        System.out.println("FruitMotionTest OK");
    }
}
