package com.gta6.ifruit;

import android.animation.ValueAnimator;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.os.Build;
import android.view.View;
import android.view.ViewTreeObserver;
import android.view.animation.PathInterpolator;
import android.widget.LinearLayout;

final class SettingsFoldMotion implements ViewTreeObserver.OnPreDrawListener, SensorEventListener {
    private static final PathInterpolator SETTLE = new PathInterpolator(.22f, .76f, .24f, 1f);
    private static final long HINGE_IDLE_MS = 180;
    private static final long MAX_SAMPLE_GAP_NS = 250_000_000L;

    private final View settings, artwork, primary, secondary;
    private final LinearLayout columns;
    private final SensorManager sensors;
    private final Sensor hinge;
    private final Runnable settleHinge = () -> settleOpen(150, 0);
    private boolean opening, listening;
    private float previousAngle = Float.NaN;
    private long previousSample;
    private ViewTreeObserver pending;

    SettingsFoldMotion(View settings) {
        this.settings = settings;
        artwork = settings.findViewById(R.id.settingsArtwork);
        columns = settings.findViewById(R.id.settingsColumns);
        primary = settings.findViewById(R.id.settingsPrimary);
        secondary = settings.findViewById(R.id.settingsSecondary);
        sensors = settings.getContext().getSystemService(SensorManager.class);
        hinge = Build.VERSION.SDK_INT >= 30 && sensors != null
                ? sensors.getDefaultSensor(Sensor.TYPE_HINGE_ANGLE) : null;
    }

    void watchHinge(boolean active) {
        if (hinge == null) return;
        active = active && ValueAnimator.areAnimatorsEnabled();
        if (active == listening) return;
        if (active) {
            listening = sensors.registerListener(this, hinge, SensorManager.SENSOR_DELAY_UI);
        } else {
            sensors.unregisterListener(this);
            listening = false;
            previousAngle = Float.NaN;
            cancel();
        }
    }

    void play(boolean opening) {
        cancel();
        if (!settings.isShown() || settings.getWidth() == 0 || !ValueAnimator.areAnimatorsEnabled()) return;
        this.opening = opening;
        pending = settings.getViewTreeObserver();
        pending.addOnPreDrawListener(this);
    }

    @Override public boolean onPreDraw() {
        clearPending();
        if (!settings.isShown()) return true;

        // The live views keep their focus and scroll position while the new pane settles.
        if (opening) {
            setOpenPose(1f);
            settleOpen(330, 24);
        } else {
            artwork.setPivotX(direction() < 0 ? artwork.getWidth() : 0);
            artwork.setScaleX(1.08f);
            artwork.setAlpha(.9f);
            artwork.animate().scaleX(1f).alpha(1f)
                    .setStartDelay(0).setDuration(240).setInterpolator(SETTLE).start();
            primary.setTranslationX(direction() * 10f * density());
            primary.setAlpha(.88f);
            primary.animate().translationX(0f).alpha(1f)
                    .setStartDelay(0).setDuration(260).setInterpolator(SETTLE).start();
        }
        return true;
    }

    @Override public void onSensorChanged(SensorEvent event) {
        if (!listening) return;
        float angle = event.values[0];
        float previous = previousAngle;
        long gap = event.timestamp - previousSample;
        previousAngle = angle;
        previousSample = event.timestamp;

        // Some phones only report fixed stops. Keep the timed transition until
        // we see consecutive, nearby readings between the endpoints.
        float change = Math.abs(angle - previous);
        if (!(angle > 5f && angle < 175f && previous > 5f && previous < 175f
                && change >= 1f && change <= 40f && gap > 0 && gap <= MAX_SAMPLE_GAP_NS)
                || columns.getOrientation() != LinearLayout.HORIZONTAL
                || !ValueAnimator.areAnimatorsEnabled()) return;

        float open = Math.max(0f, Math.min(1f, (angle - 35f) / 135f));
        cancel();
        setOpenPose(1f - open);
        // A parked half-open screen should remain readable and fully interactive.
        settings.postDelayed(settleHinge, HINGE_IDLE_MS);
    }

    @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}

    private void setOpenPose(float amount) {
        float direction = direction();
        artwork.setPivotX(direction < 0 ? artwork.getWidth() : 0);
        artwork.setScaleX(1f - .12f * amount);
        artwork.setAlpha(1f - .1f * amount);
        secondary.setPivotX(direction < 0 ? secondary.getWidth() : 0);
        secondary.setCameraDistance(secondary.getWidth() * 8f);
        secondary.setRotationY(direction * 32f * amount);
        secondary.setTranslationX(-direction * 8f * density() * amount);
        secondary.setAlpha(1f - .48f * amount);
    }

    private void settleOpen(long duration, long delay) {
        artwork.animate().scaleX(1f).alpha(1f)
                .setStartDelay(0).setDuration(duration).setInterpolator(SETTLE).start();
        secondary.animate().rotationY(0f).translationX(0f).alpha(1f)
                .setStartDelay(delay).setDuration(duration).setInterpolator(SETTLE).start();
    }

    void cancel() {
        clearPending();
        settings.removeCallbacks(settleHinge);
        artwork.animate().cancel();
        artwork.setScaleX(1f);
        artwork.setAlpha(1f);
        primary.animate().cancel();
        primary.setTranslationX(0f);
        primary.setAlpha(1f);
        secondary.animate().cancel();
        secondary.setRotationY(0f);
        secondary.setTranslationX(0f);
        secondary.setAlpha(1f);
    }

    private float direction() {
        return settings.getLayoutDirection() == View.LAYOUT_DIRECTION_RTL ? -1f : 1f;
    }

    private float density() {
        return settings.getResources().getDisplayMetrics().density;
    }

    private void clearPending() {
        if (pending != null && pending.isAlive()) pending.removeOnPreDrawListener(this);
        pending = null;
    }
}
