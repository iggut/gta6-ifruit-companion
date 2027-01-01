package com.gta6.ifruit;

import android.app.Activity;
import android.content.SharedPreferences;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.widget.ArrayAdapter;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.TextView;
import android.widget.Toast;
import java.util.Locale;

/** Only the camera owns these controls. Never remove the route's shutter or recording guards. */
final class CameraTools {
    private static final String[] PROFILES = {"Off", "Steady", "Cinema", "Glide"};
    private final SharedPreferences prefs;
    private final PhoneScreen screen;
    private final CameraBar bar;
    private final int slop;
    private final CameraTracking tracking;
    final CameraMotion motion = new CameraMotion();
    private boolean clean, tap;
    private float downX, downY;
    private long epoch;

    CameraTools(Activity host, SharedPreferences prefs, PhoneScreen screen, CameraBar bar,
                CameraTracking.Pan pan) {
        this.prefs = prefs;
        this.bar = bar;
        tracking = host.getApplication() instanceof CameraTracking.Factory
                ? ((CameraTracking.Factory) host.getApplication()).create(host, bar.findViewById(R.id.camNotices), pan) : null;
        this.screen = screen;
        bar.findViewById(R.id.camGuide).setOnClickListener(v -> {
            if (!v.isShown()) return;
            int grid = (guide() + 1) % CameraGuides.LABELS.length;
            prefs.edit().putInt("camera_guide", grid).apply();
            updateGuide(grid);
            screen.cameraView(true, grid, false);
            HapticPlayer.feedback(v, android.view.HapticFeedbackConstants.CLOCK_TICK);
            v.announceForAccessibility(v.getContentDescription());
        });
        slop = ViewConfiguration.get(screen.getContext()).getScaledTouchSlop();
    }

    private void updateGuide(int grid) {
        View gridButton = bar.findViewById(R.id.camGuide);
        gridButton.setSelected(grid != 0);
        String label = "Framing guides, " + CameraGuides.LABELS[grid];
        gridButton.setContentDescription(label);
        gridButton.setTooltipText(label);
    }

    void updateHud(boolean gyroOn, float gain) {
        View gyro = bar.findViewById(R.id.camGyro);
        gyro.setSelected(gyroOn);
        gyro.setContentDescription(gyroOn ? "Gyro on" : "Gyro off");
        gyro.setTooltipText(gyro.getContentDescription());
        TextView info = bar.findViewById(R.id.camProfile);
        int preset = profile();
        String name = preset == CameraMotion.RAW ? "RAW" : PROFILES[preset].toUpperCase(Locale.US);
        info.setText(gyroOn ? String.format(Locale.US, "%s  %.2f×", name, gain) : "GYRO OFF");
        updateGuide(guide());
    }

    private int profile() {
        if (!prefs.getBoolean("smooth_camera", true)) return CameraMotion.RAW;
        int value = prefs.getInt("camera_motion", CameraMotion.STEADY);
        return value > 0 && value < PROFILES.length ? value : CameraMotion.STEADY;
    }

    private int guide() {
        int value = prefs.getInt("camera_guide", 0);
        return value >= 0 && value < CameraGuides.LABELS.length ? value : 0;
    }

    void focus(boolean focused) {
        if (tracking != null) tracking.focus(focused);
    }

    void route(boolean active) {
        if (tracking != null) tracking.stop();
        epoch++;
        restore();
        motion.set(profile(), prefs.getBoolean("camera_lock", false));
        screen.cameraView(active, active ? guide() : 0, false);
    }

    boolean restore() {
        if (!clean) return false;
        clean = tap = false;
        screen.cameraView(true, guide(), false);
        bar.clean(false);
        return true;
    }

    // Defer tiny movements until we know this finger is aiming. Never consume a pinch.
    boolean restoreTap(MotionEvent event) {
        if (!clean) return false;
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            tap = true;
            downX = event.getX();
            downY = event.getY();
            return false;
        }
        if (!tap) return false;
        if (event.getPointerCount() != 1 || action == MotionEvent.ACTION_CANCEL
                || event.getEventTime()-event.getDownTime() > ViewConfiguration.getLongPressTimeout()
                || Math.hypot(downX-event.getX(), downY-event.getY()) > slop) {
            tap = false;
            return false;
        }
        if (action == MotionEvent.ACTION_UP) return restore();
        return action == MotionEvent.ACTION_MOVE;
    }

    final class Options {
        final ScrollView scroll;
        private final long opened = epoch;
        private final Spinner profileChoice, guideChoice;
        private final CheckBox pitch, hide, physical;
        Options(LinearLayout box, boolean allowClean) {
            profileChoice = choose(box, "Gyro stabilization", PROFILES, profile());
            pitch = toggle(box, "Horizon lock · hold tilt while panning", prefs.getBoolean("camera_lock", false));
            guideChoice = choose(box, "Framing guides", CameraGuides.LABELS, guide());
            hide = toggle(box, "Hide controls · tap or Back to restore", false);
            hide.setEnabled(allowClean);
            physical = tracking == null ? null : tracking.addOption(box);
            scroll = new ScrollView(box.getContext());
            scroll.addView(box);
        }

        void save(boolean allowClean) {
            if (epoch != opened) return;
            int preset = profileChoice.getSelectedItemPosition();
            int grid = guideChoice.getSelectedItemPosition();
            SharedPreferences.Editor edit = prefs.edit().putBoolean("smooth_camera", preset != CameraMotion.RAW)
                    .putBoolean("camera_lock", pitch.isChecked()).putInt("camera_guide", grid);
            if (preset != CameraMotion.RAW) edit.putInt("camera_motion", preset);
            edit.apply();
            motion.set(preset, pitch.isChecked());
            if (allowClean && hide.isChecked()) {
                clean = true;
                bar.clean(true);
                Toast.makeText(screen.getContext(), "Tap the picture or press Back to show controls",
                        Toast.LENGTH_SHORT).show();
            }
            screen.cameraView(true, grid, clean);
            if (physical != null && physical.isChecked()) tracking.request();
        }
    }

    private static Spinner choose(LinearLayout box, String label, String[] items, int value) {
        TextView title = new TextView(box.getContext());
        title.setText(label);
        title.setPadding(0, box.getPaddingTop(), 0, 0);
        box.addView(title);
        Spinner picker = new Spinner(box.getContext());
        picker.setContentDescription(label);
        ArrayAdapter<String> adapter = new ArrayAdapter<>(box.getContext(),
                android.R.layout.simple_spinner_item, items);
        adapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        picker.setAdapter(adapter);
        picker.setSelection(value);
        picker.setMinimumHeight((int) (48 * box.getResources().getDisplayMetrics().density));
        box.addView(picker);
        return picker;
    }

    private static CheckBox toggle(LinearLayout box, String label, boolean enabled) {
        CheckBox option = new CheckBox(box.getContext());
        option.setText(label);
        option.setChecked(enabled);
        box.addView(option);
        return option;
    }
}
