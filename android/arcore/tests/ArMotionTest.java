package com.gta6.ifruit;

public class ArMotionTest {
    static void check(boolean b) {
        if (!b) throw new AssertionError();
    }

    public static void main(String[] args) {
        ArMotion motion = new ArMotion();
        double x = 0, y = 0;
        for (int i = 0; i < 120; i++) {
            motion.sample(i % 2 == 0 ? .003f : -.003f, 0, 0, .033f);
            check(motion.right == 0 && motion.up == 0);
        }
        for (int hz : new int[]{24, 30, 60}) {
            motion.reset();
            x = y = 0;
            for (int i = 0; i < 3 * hz; i++) {
                motion.sample(i < hz ? .20f / hz : 0, i < hz ? -.15f / hz : 0, .002f, 1f / hz);
                x += motion.right;
                y += motion.up;
            }
            check(x > .19 && x < .20 && y < -.14 && y > -.15);
        }
        motion.sample(.03f, 0, 0, .03f);
        motion.reset();
        motion.sample(0, 0, 0, .03f);
        check(motion.right == 0 && motion.up == 0);
        motion.sample(.04f, 0, 0, .03f);
        motion.sample(.05f, 0, .9f, .03f);
        check(motion.right == 0 && motion.up == 0);
        motion.sample(Float.NaN, .01f, 0, .03f);
        check(motion.right == 0 && motion.up == 0);
        motion.sample(.05f, .02f, 0, .51f);
        check(motion.right == 0 && motion.up == 0);
        // Slow sub-deadband drift (8 mm/s for 3 s) decays without triggering pan,
        // while a deliberate 3 cm/s pan for 1 s still emits rightward input.
        motion.reset();
        for (int i = 0; i < 90; i++) {
            motion.sample(.008f / 30f, 0, 0, 1f / 30f);
            check(motion.right == 0 && motion.up == 0);
        }
        x = 0;
        for (int i = 0; i < 30; i++) {
            motion.sample(.03f / 30f, 0, 0, 1f / 30f);
            x += motion.right;
        }
        check(x > .01);
        System.out.println("AR pan policy tests passed");
    }
}
