package com.gta6.ifruit;

import android.Manifest;
import android.app.Activity;
import android.app.Application;
import android.content.pm.PackageManager;
import android.os.SystemClock;
import android.text.method.LinkMovementMethod;
import android.text.Html;
import android.view.MotionEvent;
import android.view.View;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import com.google.ar.core.Anchor;
import com.google.ar.core.ArCoreApk;
import com.google.ar.core.Camera;
import com.google.ar.core.Config;
import com.google.ar.core.Frame;
import com.google.ar.core.Pose;
import com.google.ar.core.Session;
import com.google.ar.core.TrackingState;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Included only in the local AR preview. Each camera session needs an explicit opt-in. */
public final class ArApplication extends Application implements CameraTracking.Factory {
    // Serialize teardown and reacquisition of the real camera, even across activity restarts.
    private final ExecutorService sessions = Executors.newSingleThreadExecutor();

    @Override public CameraTracking create(Activity activity, LinearLayout bar, CameraTracking.Pan pan) {
        return new Tracker(activity, bar, pan);
    }

    private final class Tracker implements CameraTracking {
        private final Activity host;
        private final Pan pan;
        private final Button indicator, hold;
        private boolean holdToPan = true;
        private boolean requested;
        private volatile Run current;

        Tracker(Activity host, LinearLayout bar, Pan pan) {
            this.host = host;
            this.pan = pan;
            indicator = new Button(host);
            indicator.setOnClickListener(v -> stop());
            indicator.setVisibility(View.GONE);
            // Keep Save/Retake above the AR indicator and keep Stop visible in clean mode.
            bar.addView(indicator, 1);
            hold = new Button(host);
            hold.setText("Hold to pan");
            hold.setVisibility(View.GONE);
            hold.setOnTouchListener((v, e) -> {
                Run run = current;
                if (run != null && run.requiresHold) {
                    switch (e.getActionMasked()) {
                        case MotionEvent.ACTION_DOWN:
                            run.press = new Object();
                            break;
                        case MotionEvent.ACTION_UP:
                        case MotionEvent.ACTION_POINTER_DOWN:
                        case MotionEvent.ACTION_CANCEL:
                            run.press = null;
                            break;
                    }
                }
                return false; // keep the button's normal pressed feedback
            });
            bar.addView(hold, 2);
        }

        @Override public CheckBox addOption(LinearLayout box) {
            TextView info = new TextView(host);
            info.setText(Html.fromHtml("Physical pan uses the rear camera to track sideways and vertical " +
                    "movement. Companion sends only aiming input to the game. Keep clear of obstacles.<br><br>" +
                    "This application runs on <a href=\"https://play.google.com/store/apps/details?id=com.google.ar.core\">" +
                    "Google Play Services for AR</a> (ARCore), which is provided by Google and governed by the " +
                    "<a href=\"https://policies.google.com/privacy\">Google Privacy Policy</a>.",
                    Html.FROM_HTML_MODE_COMPACT));
            info.setMovementMethod(LinkMovementMethod.getInstance());
            box.addView(info);
            CheckBox option = new CheckBox(host);
            option.setText("Use rear camera for physical pan this session");
            box.addView(option);
            CheckBox holdOption = new CheckBox(host);
            holdOption.setText("Only pan while holding the button");
            holdToPan = true;
            holdOption.setChecked(true);
            holdOption.setOnCheckedChangeListener((button, checked) -> holdToPan = checked);
            box.addView(holdOption);
            return option;
        }

        @Override public void request() {
            requested = true;
            if (host.hasWindowFocus()) focus(true);
        }

        private void note(String text) {
            Toast.makeText(host, text, Toast.LENGTH_LONG).show();
        }

        @Override public void focus(boolean focused) {
            if (!focused) {
                stop();
                return;
            }
            if (!requested) return;
            requested = false;
            try {
                ArCoreApk apk = ArCoreApk.getInstance();
                ArCoreApk.Availability available = apk.checkAvailability(host);
                if (!available.isSupported()) {
                    note(available.isUnsupported() ? "Physical pan is unavailable on this phone"
                            : "Checking AR support. Try physical pan again shortly.");
                    return;
                }
                if (apk.requestInstall(host, true) != ArCoreApk.InstallStatus.INSTALLED) {
                    note("After AR setup, reopen Camera Pro and enable physical pan.");
                    return;
                }
                if (host.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
                    note("After granting camera access, enable physical pan again.");
                    host.requestPermissions(new String[]{Manifest.permission.CAMERA}, 7911);
                    return;
                }
                if (!host.hasWindowFocus()) return;
                View root = host.getWindow().getDecorView();
                Run run = new Run(root.getDisplay().getRotation(), root.getWidth(), root.getHeight());
                current = run;
                hold.setVisibility(run.requiresHold ? View.VISIBLE : View.GONE);
                indicator.setText("Finding AR features · Stop");
                indicator.setVisibility(View.VISIBLE);
                sessions.execute(run);
            } catch (Exception | LinkageError unavailable) {
                stop();
                note("Could not start AR. Check Google Play Services for AR.");
            }
        }

        @Override public void stop() {
            requested = false;
            current = null;
            hold.setVisibility(View.GONE);
            indicator.setVisibility(View.GONE);
        }

        private final class Run implements Runnable {
            final int rotation, width, height;
            final boolean requiresHold = holdToPan;
            private volatile Object press = requiresHold ? null : new Object();
            final ArMotion motion = new ArMotion();
            // A fast relocalization can finish before the UI handles old poses.
            // Give each uninterrupted tracking period its own identity.
            private volatile Object tracking;

            Run(int rotation, int width, int height) {
                this.rotation = rotation;
                this.width = width;
                this.height = height;
            }

            private void setTracking(boolean active) {
                if ((tracking != null) == active) return;
                beginPeriod(active);
            }

            private void beginPeriod(boolean active) {
                Object period = active ? new Object() : null;
                tracking = period;
                host.runOnUiThread(() -> {
                    if (current == this && tracking == period)
                        indicator.setText(active ? "AR physical pan · Stop" : "AR paused · Stop");
                });
            }

            private void push(Object gesture, float x, float y) {
                Object period = tracking;
                long received = SystemClock.elapsedRealtime();
                host.runOnUiThread(() -> {
                    if (current != this || press != gesture || period == null || tracking != period || !host.hasWindowFocus()) return;
                    View root = host.getWindow().getDecorView();
                    if (root.getDisplay().getRotation() != rotation || root.getWidth() != width
                            || root.getHeight() != height) {
                        stop();
                        return;
                    }
                    if (SystemClock.elapsedRealtime() - received <= 100) pan.move(x, y);
                });
            }

            @Override public void run() {
                if (current != this) return;
                Session session = null;
                boolean resumed = false;
                try {
                    session = new Session(host);
                    session.configure(new Config(session)
                            .setPlaneFindingMode(Config.PlaneFindingMode.DISABLED)
                            .setLightEstimationMode(Config.LightEstimationMode.DISABLED)
                            .setUpdateMode(Config.UpdateMode.BLOCKING)
                            .setTextureUpdateMode(Config.TextureUpdateMode.EXPOSE_HARDWARE_BUFFER));
                    session.setDisplayGeometry(rotation, width, height);
                    if (current != this) return;
                    session.resume();
                    resumed = true;
                    track(session);
                } catch (Exception | LinkageError unavailable) {
                    // Turn off the optional input. Never log physical positions or camera data.
                } finally {
                    tracking = null;
                    host.runOnUiThread(() -> {
                        if (current != this) return;
                        stop();
                        note("AR tracking ended. Check camera access and room lighting.");
                    });
                    if (session != null) {
                        try {
                            if (resumed) session.pause();
                        } finally {
                            session.close();
                        }
                    }
                }
            }

            private void track(Session session) throws Exception {
                Pose previous = null;
                Object gesture = null;
                Anchor origin = null;
                long stamp = 0;
                long lastTracking = SystemClock.elapsedRealtime();
                try {
                    while (current == this) {
                        Frame frame = session.update();
                        if (current != this) return;
                        // A frozen feed can report TRACKING with the same timestamp.
                        long received = SystemClock.elapsedRealtime();
                        long gap = received - lastTracking;
                        if (gap > 15000) return;
                        // Sensor timestamps can stay adjacent when delivery stalls.
                        // Discard both the old position and any smoothed remainder.
                        if (gap >= 200 && tracking != null) {
                            setTracking(false);
                            previous = null;
                            motion.reset();
                        }
                        Camera camera = frame.getCamera();
                        if (camera.getTrackingState() == TrackingState.STOPPED) return;
                        if (camera.getTrackingState() != TrackingState.TRACKING
                                || (origin != null && origin.getTrackingState() != TrackingState.TRACKING)) {
                            setTracking(false);
                            if (origin != null) origin.detach();
                            origin = null;
                            previous = null;
                            motion.reset();
                            continue;
                        }
                        long now = frame.getTimestamp();
                        if (now <= stamp) continue;
                        lastTracking = received;
                        setTracking(true);
                        // A new press starts at the current position, even if release
                        // and re-press both happened between camera frames.
                        Object active = press;
                        if (active != gesture) {
                            gesture = active;
                            previous = null;
                            motion.reset();
                        }
                        if (gesture == null) {
                            stamp = now;
                            continue;
                        }
                        // ARCore may refine its world coordinates between frames. Keep both
                        // poses relative to one local anchor, then resolve travel in screen axes.
                        Pose pose = camera.getDisplayOrientedPose();
                        if (origin == null) origin = session.createAnchor(pose);
                        Pose local = origin.getPose().inverse().compose(pose);
                        if (previous != null) {
                            Pose delta = previous.inverse().compose(local);
                            if (!motion.sample(delta.tx(), delta.ty(), delta.tz(), (now - stamp) * 1e-9f)) {
                                // ARCore can correct a pose without reporting PAUSED.
                                // Retire queued pans before using this pose as the new baseline.
                                beginPeriod(true);
                            } else if (motion.right != 0 || motion.up != 0) {
                                push(gesture, motion.right, motion.up);
                            }
                        }
                        previous = local;
                        stamp = now;
                    }
                } finally {
                    if (origin != null) origin.detach();
                }
            }
        }
    }
}
