package com.gta6.ifruit;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;

/** Host JVM only. The real tracker owns the worker. The test decides when the UI processes callbacks. */
public final class ArTrackingTest {
    // Minimal platform stand-ins for ArApplication. No device, camera or network is opened.
    static class Application {}
    static class Manifest { static class permission { static final String CAMERA = "camera"; } }
    static class PackageManager { static final int PERMISSION_GRANTED = 0; }
    static class SystemClock {
        static volatile long time = 10000;
        static long elapsedRealtime() { return time; }
    }
    static class View {
        static final int VISIBLE = 0, GONE = 8;
        int width = 1000, visibility;
        int getWidth() { return width; }
        int getHeight() { return 2000; }
        View getDisplay() { return this; }
        int getRotation() { return 0; }
        void setVisibility(int value) { visibility = value; }
    }
    static class Activity {
        final View root = new View();
        final BlockingQueue<Runnable> ui = new LinkedBlockingQueue<>();
        boolean focus = true, granted;
        int prompts;
        int checkSelfPermission(String ignored) { return granted ? 0 : -1; }
        void requestPermissions(String[] names, int code) { prompts++; }
        boolean hasWindowFocus() { return focus; }
        Activity getWindow() { return this; }
        View getDecorView() { return root; }
        void runOnUiThread(Runnable task) { ui.add(task); }
        void drain() { Runnable task; while ((task = ui.poll()) != null) task.run(); }
    }
    static class TextView extends View {
        TextView(Activity host) {}
        void setText(String value) {}
        void setMovementMethod(Object o) {}
    }
    static class CheckBox extends TextView { CheckBox(Activity host) { super(host); } }
    static class Button extends TextView {
        java.util.function.Consumer<Button> click;
        Button(Activity host) { super(host); }
        void setOnClickListener(java.util.function.Consumer<Button> handler) { click = handler; }
    }
    static class LinearLayout {
        Button stop;
        void addView(View v) {}
        void addView(Button button, int index) { stop = button; }
    }
    static class Html {
        static int FROM_HTML_MODE_COMPACT;
        static String fromHtml(String html, int flags) { return html; }
    }
    static class LinkMovementMethod { static Object getInstance() { return null; } }
    static class Toast {
        static int LENGTH_LONG;
        static Toast makeText(Activity a, String message, int length) { return new Toast(); }
        void show() {}
    }
    static class ArCoreApk {
        static class Availability {
            boolean isSupported() { return true; }
            boolean isUnsupported() { return false; }
        }
        enum InstallStatus { INSTALLED }
        static ArCoreApk getInstance() { return new ArCoreApk(); }
        Availability checkAvailability(Activity host) { return new Availability(); }
        InstallStatus requestInstall(Activity host, boolean ask) { return InstallStatus.INSTALLED; }
    }
    static class Config {
        enum PlaneFindingMode { DISABLED }
        enum LightEstimationMode { DISABLED }
        enum UpdateMode { BLOCKING }
        enum TextureUpdateMode { EXPOSE_HARDWARE_BUFFER }
        Config(Session session) {}
        Config setPlaneFindingMode(PlaneFindingMode mode) { return this; }
        Config setLightEstimationMode(LightEstimationMode mode) { return this; }
        Config setUpdateMode(UpdateMode mode) { return this; }
        Config setTextureUpdateMode(TextureUpdateMode mode) { return this; }
    }
    enum TrackingState { TRACKING, PAUSED, STOPPED }
    // Translation-only fixtures. Rotation and world tracking still need a physical check.
    static class Pose {
        final float x, y, z;
        Pose(float x, float y, float z) { this.x=x; this.y=y; this.z=z; }
        float tx() { return x; }
        float ty() { return y; }
        float tz() { return z; }
        Pose inverse() { return new Pose(-x,-y,-z); }
        Pose compose(Pose p) { return new Pose(x+p.x,y+p.y,z+p.z); }
    }
    static class Anchor {
        final Pose origin;
        Anchor(Pose origin) { this.origin = origin; Session.anchors++; }
        Pose getPose() { return origin; }
        TrackingState getTrackingState() { return TrackingState.TRACKING; }
        void detach() { Session.anchors--; }
    }
    static class Camera {
        TrackingState state;
        Pose pose;
        TrackingState getTrackingState() { return state; }
        Pose getDisplayOrientedPose() { return pose; }
    }
    static class Frame extends Camera {
        final long ns;
        Frame(TrackingState state, int tick, float x, float y, float z) {
            this.state=state;
            pose=new Pose(x,y,z);
            ns=tick*33_000_000L;
        }
        Camera getCamera() { return this; }
        long getTimestamp() { return ns; }
    }
    static class Session {
        static int active, anchors;
        static final BlockingQueue<Frame> frames = new LinkedBlockingQueue<>();
        static final BlockingQueue<String> events = new LinkedBlockingQueue<>();
        Session(Activity host) {}
        void configure(Config config) {}
        void setDisplayGeometry(int rotation, int width, int height) {}
        void resume() { active++; assert active == 1 : "overlapping camera sessions"; }
        void pause() { active--; assert active == 0; }
        void close() { assert active == 0 && anchors == 0; events.add("closed"); }
        Anchor createAnchor(Pose pose) { return new Anchor(pose); }
        Frame update() throws Exception {
            events.add("waiting");
            return frames.take();
        }
    }

    // Use the real status/route gate and look wire format at the enqueue boundary.
    static class Route extends Activity {
        boolean resumed = true, cameraMode = true, lock, controls = true;
        final Route prefs = this;
        final List<String> looks = new ArrayList<>();
        final PhoneSession session = new PhoneSession("", "", "");
        Route() {
            CompanionClient.Status status = new CompanionClient.Status();
            status.batchInput = status.camera = status.phoneVisible = status.scopedInput = status.frameRoutes = true;
            status.routeId = 49;
            session.updateStatus(status, 9900);
            session.stageFrame(49, 9920);
            session.presented(49, 9950);
        }
        boolean canTouch() { return controls; }
        boolean getBoolean(String key, boolean fallback) { assert key.equals("camera_lock"); return lock; }
        long now() { return SystemClock.elapsedRealtime(); }
        void enqueueLook(float x, float y, long when) {
            if (session.allowsCamera(49, when, now(), 600))
                looks.add(CompanionClient.lookJson(x,y,49));
        }
    }

    static String event() throws Exception {
        String event = Session.events.poll(2, TimeUnit.SECONDS);
        if (event == null) throw new AssertionError("camera worker timed out");
        return event;
    }
    static void pose(int tick, float x, float y, float z) throws Exception {
        Session.frames.add(new Frame(TrackingState.TRACKING,tick,x,y,z));
        assert event().equals("waiting");
    }
    static void close() throws Exception {
        Session.frames.add(new Frame(TrackingState.STOPPED,0,0,0,0));
        assert event().equals("closed");
    }

    public static void main(String[] args) throws Exception {
        if (!ArTrackingTest.class.desiredAssertionStatus()) throw new IllegalStateException("Run with -ea");
        for (int preset = CameraMotion.RAW; preset <= CameraMotion.GLIDE; preset++) {
            CameraMotion motion = new CameraMotion();
            motion.set(preset, true);
            float sweep = 0;
            for (int i = 0; i < 120; i++) {
                motion.step(.001f, .002f, 0, 1f / 60);
                sweep += motion.yaw;
                assert motion.pitch == 0 : "locked tilt drifted on preset " + preset;
            }
            assert sweep > .1f : "horizon lock prevented yaw";
            motion.set(preset, false);
            motion.step(0, 0, 0, 1f / 60);
            assert motion.pitch == 0 : "stored pitch escaped after unlocking";
        }
        ArApplication app = new ArApplication();
        try {
            check(app);
        } finally {
            java.lang.reflect.Field field = ArApplication.class.getDeclaredField("sessions");
            field.setAccessible(true);
            ((ExecutorService)field.get(app)).shutdownNow();
        }
    }

    static void check(ArApplication app) throws Exception {
        CameraBridge host = new CameraBridge();
        LinearLayout bar = new LinearLayout();
        CameraTracking tracker = app.create(host,bar,host.callback());
        tracker.focus(true);
        tracker.request();
        assert host.prompts == 1 && bar.stop.visibility == View.GONE;
        host.granted = true;
        tracker.focus(true);
        assert bar.stop.visibility == View.GONE : "permission grant must not start tracking";
        tracker.request();
        assert event().equals("waiting");
        pose(1,0,0,0);
        pose(2,0,0,.02f);
        host.drain();
        assert host.looks.isEmpty() : "depth should not pan";
        pose(3,.04f,.03f,.02f);
        host.drain();
        // 3-4-5 cm diagonal, 6 mm neutral zone, 33 ms of exponential follow,
        // default gain 2 and 900 counts per radian. Screen up maps to negative Y.
        float gain = (float) ((1 - .006 / .05) * (1 - Math.exp(-.033 / .055)) * 900);
        assert host.looks.equals(List.of(CompanionClient.lookJson(.04f * gain, -.03f * gain, 49)));
        host.looks.clear();
        host.lock = true;
        pose(4,.08f,.06f,.02f);
        host.drain();
        assert host.looks.size() == 1 && host.looks.remove(0).endsWith("\"dy\":0.00,\"route_id\":49}");
        host.controls = false;
        pose(5,.12f,.09f,.02f);
        host.drain();
        host.controls = true;
        pose(6,.16f,.12f,.02f);
        SystemClock.time += 101;
        host.drain();
        assert host.looks.isEmpty() : "inactive or stale UI accepted input";
        host.session.status.stowing = true;
        pose(7,.20f,.15f,.02f);
        host.drain();
        host.session.status.stowing = false;
        host.session.status.routeId = 50;
        pose(8,.24f,.18f,.02f);
        host.drain();
        assert host.looks.isEmpty() : "stowing or replaced route accepted input";
        host.session.status.routeId = 49;
        pose(9,.28f,.21f,.02f);
        tracker.focus(false);
        tracker.focus(true);
        host.drain();
        assert host.looks.isEmpty() && bar.stop.visibility == View.GONE;
        tracker.request(); // old update() is still blocked
        close();
        assert event().equals("waiting") : "reacquisition must follow teardown";
        pose(1,0,0,0);
        pose(2,.04f,0,0);
        bar.stop.click.accept(bar.stop);
        host.drain();
        assert host.looks.isEmpty() && bar.stop.visibility == View.GONE;
        close();
        tracker.request();
        assert event().equals("waiting");
        pose(1,0,0,0);
        host.root.width++;
        pose(2,.04f,0,0);
        host.drain();
        assert host.looks.isEmpty() && bar.stop.visibility == View.GONE : "resized view accepted motion";
        close();
        System.out.println("AR opt-in, horizon lock, route, focus, Stop and serialized teardown passed");

        List<String> failures = new ArrayList<>();
        tracker.request();
        assert event().equals("waiting");
        pose(1,0,0,0);
        pose(2,.04f,0,0); // delay the UI across a tracking loss and reacquisition
        Session.frames.add(new Frame(TrackingState.PAUSED,0,0,0,0));
        assert event().equals("waiting");
        pose(3,.4f,0,0);
        host.drain();
        if (!host.looks.isEmpty()) failures.add("pre-loss pan replayed after relocalization");
        host.looks.clear();
        pose(4,.44f,0,0);
        close();
        host.drain();
        if (!host.looks.isEmpty()) failures.add("pan replayed after tracking stopped");
        host.looks.clear();

        tracker.request();
        assert event().equals("waiting");
        pose(3,0,0,0);
        pose(2,.04f,0,0); // out-of-order pose is not a valid reference for the next sample
        pose(4,0,0,0);
        host.drain();
        if (!host.looks.isEmpty()) failures.add("out-of-order pose changed aiming");
        SystemClock.time += 15001;
        Session.frames.add(new Frame(TrackingState.TRACKING,4,0,0,0));
        if (!event().equals("closed")) {
            failures.add("frozen timestamps kept the camera active");
            tracker.stop();
            close();
        }
        host.drain();
        if (!failures.isEmpty()) throw new AssertionError(failures);
        System.out.println("AR loss, reacquisition, invalid timestamp and frozen-frame teardown passed");
    }
}
