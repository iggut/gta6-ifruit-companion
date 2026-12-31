package com.gta6.ifruit;

public class CameraMotionTest {
    static void check(boolean ok, String message) {
        if (!ok) throw new AssertionError(message);
    }

    private static double pan(int hz, int profile) {
        float dt = 1f / hz;
        CameraMotion motion = new CameraMotion();
        motion.set(profile, false);
        double angle = 0, before = 0, shake = 0;
        for (int i = 1; i <= hz * 6; i++) {
            double now = (double) i / hz;
            double position = now <= 3 ? .004 * Math.sin(16 * Math.PI * now) : 0;
            position += Math.min(1, Math.max(0, now-3));
            motion.step((float) (position-before), 0, 0, dt);
            before = position;
            angle += motion.yaw;
            if (now > 1 && now <= 3) shake += angle * angle;
            if (now == 4) check(angle > .80 && angle <= 1.001, "unusable delay");
        }
        check(Math.abs(angle-1) < .0001, "lost intentional travel");
        return Math.sqrt(shake / (2 * hz));
    }

    public static void main(String[] args) {
        for (int hz : new int[] {30, 50, 60, 100, 200}) {
            double raw = pan(hz, CameraMotion.RAW);
            double steady = pan(hz, CameraMotion.STEADY);
            double cinema = pan(hz, CameraMotion.CINEMA);
            double glide = pan(hz, CameraMotion.GLIDE);
            check(steady < .4 * raw && cinema < .58 * steady && glide < .70 * cinema, "preset noise " + hz);
        }
        CameraMotion motion = new CameraMotion();
        motion.set(CameraMotion.RAW, true);
        motion.step(.1f, .2f, 0, .02f);
        check(motion.yaw == .1f && motion.pitch == 0, "pitch lock must preserve pan");
        motion.set(CameraMotion.STEADY, false);
        Handset.Gyro old = new Handset.Gyro();
        for (int i=0; i<75; i++) {
            motion.step(.001f, .005f, .7f, .02f);
            check(motion.yaw == old.step(.001f * Handset.yawWeight(.7f), .02f), "legacy steady");
        }
        motion.set(CameraMotion.CINEMA, true);
        motion.step(0, 0, 0, .02f);
        check(motion.yaw == 0 && motion.pitch == 0, "no tail after changing profile");
        for (float dt : new float[] {0, -.1f, .4f, Float.NaN}) {
            motion.step(.03f, .03f, 0, .02f);
            motion.step(.2f, .2f, 0, dt);
            motion.step(0, 0, 0, .02f);
            check(motion.yaw == 0 && motion.pitch == 0, "no tail after invalid samples");
        }
        motion.step(.01f, .02f, 0, .02f);
        motion.reset();
        motion.step(0, 0, 0, .02f);
        check(motion.yaw == 0 && motion.pitch == 0, "no tail on reacquire");
        System.out.println("Camera motion tests passed");
    }
}
