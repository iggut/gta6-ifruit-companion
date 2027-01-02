package com.gta6.ifruit;

import android.animation.ValueAnimator;
import android.graphics.RenderEffect;
import android.graphics.Shader;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.os.Build;
import android.os.SystemClock;
import android.view.View;
import android.view.ViewTreeObserver;
import android.view.animation.PathInterpolator;
import android.widget.LinearLayout;

final class SettingsFoldMotion implements ViewTreeObserver.OnPreDrawListener, SensorEventListener {
    private static final PathInterpolator SETTLE = new PathInterpolator(.22f, .76f, .24f, 1f);
    private static final long HINGE_IDLE_MS = 180;
    private static final long HALF_HANDOFF_MS = 500;
    private static final float HALFWAY = .5f;
    private static final int MAX_BLUR_LEVEL = 12;
    private static final long MAX_SAMPLE_GAP_NS = 250_000_000L;

    private final View settings, artwork, primary, secondary;
    private final LinearLayout columns;
    private final SensorManager sensors;
    private final Sensor hinge;
    private final Runnable settleHinge = () -> animatePose(true, 0f, 150, 0);
    private boolean opening, listening;
    private float previousAngle = Float.NaN;
    private long previousSample;
    private long halfHandoffUntil;
    private ViewTreeObserver pending;
    private ValueAnimator transition;
    private float glassAmount, blurDensity;
    private RenderEffect[] blurLevels;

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
            previousSample = 0;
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

        // The new viewport inherits the hinge pose even if the panel switches displays.
        if (isHalfOpen(previousAngle)) {
            setPose(opening, HALFWAY);
        } else {
            float from = SystemClock.uptimeMillis() < halfHandoffUntil ? HALFWAY : 1f;
            setPose(opening, from);
            animatePose(opening, 0f, opening ? 330 : 260, opening && from == 1f ? 24 : 0);
        }
        return true;
    }

    @Override public void onSensorChanged(SensorEvent event) {
        if (!listening || !ValueAnimator.areAnimatorsEnabled()) return;
        float angle = event.values[0];
        float previous = previousAngle;
        long gap = previousSample == 0 ? Long.MAX_VALUE : event.timestamp - previousSample;
        previousAngle = angle;
        previousSample = event.timestamp;
        boolean wide = columns.getOrientation() == LinearLayout.HORIZONTAL;

        if (isHalfOpen(angle)) {
            halfHandoffUntil = 0;
            if (pending == null) {
                stopAnimations();
                animatePose(wide, HALFWAY, 170, 0);
            }
            return;
        }
        if (angle <= 5f || angle >= 175f) {
            if (isHalfOpen(previous)) {
                halfHandoffUntil = SystemClock.uptimeMillis() + HALF_HANDOFF_MS;
                if (pending == null) {
                    stopAnimations();
                    animatePose(wide, 0f, 220, 0);
                }
            }
            return;
        }

        float change = Math.abs(angle - previous);
        if (!(wide && previous > 5f && previous < 175f && change >= 1f && change <= 40f
                && gap > 0 && gap <= MAX_SAMPLE_GAP_NS)) {
            // A continuous sensor can leave the midpoint without giving a nearby reading.
            if (isHalfOpen(previous)) {
                stopAnimations();
                animatePose(wide, 0f, 170, 0);
            }
            return;
        }
        float open = Math.max(0f, Math.min(1f, (angle - 35f) / 135f));
        cancel();
        setPose(true, 1f - open);
        settings.postDelayed(settleHinge, HINGE_IDLE_MS);
    }

    @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}

    private static boolean isHalfOpen(float angle) {
        return Math.abs(angle - 90f) <= 2f;
    }

    private void setPose(boolean wide, float amount) {
        glassAmount = amount;
        View moving = wide ? secondary : primary;
        View stationary = wide ? primary : secondary;
        artwork.setAlpha(1f - .14f * amount);
        moving.setAlpha(1f - .28f * amount);
        moving.setTranslationX(direction() * (wide ? -5f : 5f) * density() * amount);
        stationary.setAlpha(1f);
        stationary.setTranslationX(0f);
        if (Build.VERSION.SDK_INT >= 31) {
            // Keep the other pane sharp while the moving glass comes into focus.
            artwork.setRenderEffect(blur(amount * .65f));
            moving.setRenderEffect(blur(amount));
            stationary.setRenderEffect(null);
        }
    }

    private RenderEffect blur(float amount) {
        int level = Math.round(amount * MAX_BLUR_LEVEL);
        if (level == 0) return null;
        float density = density();
        if (blurLevels == null || blurDensity != density) {
            blurLevels = new RenderEffect[MAX_BLUR_LEVEL + 1];
            blurDensity = density;
        }
        if (blurLevels[level] == null) {
            float radius = level * .8f * density;
            blurLevels[level] = RenderEffect.createBlurEffect(radius, radius, Shader.TileMode.CLAMP);
        }
        return blurLevels[level];
    }

    private void animatePose(boolean wide, float amount, long duration, long delay) {
        if (transition != null) transition.cancel();
        transition = ValueAnimator.ofFloat(glassAmount, amount);
        transition.setDuration(duration);
        transition.setStartDelay(delay);
        transition.setInterpolator(SETTLE);
        transition.addUpdateListener(frame -> setPose(wide, (float) frame.getAnimatedValue()));
        transition.start();
    }

    void cancel() {
        stopAnimations();
        setPose(false, 0f);
    }

    private void stopAnimations() {
        clearPending();
        settings.removeCallbacks(settleHinge);
        if (transition != null) {
            transition.cancel();
            transition = null;
        }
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
