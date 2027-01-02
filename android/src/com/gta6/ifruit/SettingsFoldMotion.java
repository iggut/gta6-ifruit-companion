package com.gta6.ifruit;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.graphics.Color;
import android.graphics.RenderEffect;
import android.graphics.Shader;
import android.graphics.drawable.ColorDrawable;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.os.Build;
import android.view.View;
import android.view.animation.PathInterpolator;

final class SettingsFoldMotion implements SensorEventListener {
    private static final PathInterpolator EASE = new PathInterpolator(.3f, .15f, .25f, 1f);
    private static final float HALFWAY = .5f;
    private static final int HALF_DURATION_MS = 220;
    private static final int COVER_REVEAL_MS = 160;
    private static final long QUICK_SAMPLE_GAP_NS = 150_000_000L;
    private static final int MAX_BLUR_LEVEL = 20;

    private final View settings;
    private final SensorManager sensors;
    private final Sensor hinge;
    private final ColorDrawable blackout = new ColorDrawable(Color.BLACK);
    private boolean listening, blackoutShown;
    private float previousAngle = Float.NaN;
    private long previousSample;
    private float progress, blurDensity;
    private RenderEffect[] blurLevels;
    private ValueAnimator transition;

    SettingsFoldMotion(View settings) {
        this.settings = settings;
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
            // Focus can briefly move away during the cover display handoff.
            sensors.unregisterListener(this);
            listening = false;
        }
    }

    @Override public void onSensorChanged(SensorEvent event) {
        if (!listening || !settings.isShown()) return;
        if (!ValueAnimator.areAnimatorsEnabled()) {
            cancel();
            return;
        }
        float angle = event.values[0];
        if (!Float.isFinite(angle) || angle < 0f || angle > 185f || angle == previousAngle) return;
        float previous = previousAngle;
        long sampleGap = event.timestamp - previousSample;
        previousAngle = angle;
        previousSample = event.timestamp;

        boolean openingFromClosed = previous <= 5f && angle > 5f;
        if (openingFromClosed) {
            // Keep the closed display clear at rest. Start the reverse handoff
            // at black when Android first reports that the hinge has opened.
            stopAnimation();
            apply(1f);
        }

        if (angle <= 5f) {
            if (!Float.isNaN(previous) && previous > 5f) {
                if (progress < HALFWAY) {
                    animateTo(HALFWAY, Math.min(100, segmentDuration(HALFWAY)), this::finishClosing);
                } else {
                    finishClosing();
                }
            }
        } else if (angle >= 175f) {
            if (openingFromClosed) {
                animateTo(HALFWAY, segmentDuration(HALFWAY), this::finishOpening);
            } else if (progress > 0f || transition != null) {
                finishOpening();
            }
        } else if (Math.abs(angle - 90f) <= 2f) {
            int duration = segmentDuration(HALFWAY);
            if (!Float.isNaN(previous) && sampleGap > 0 && sampleGap <= QUICK_SAMPLE_GAP_NS) {
                duration = Math.min(100, duration);
            }
            animateTo(HALFWAY, duration, null);
        } else {
            float target = 1f - angle / 180f;
            animateTo(target, Math.min(95, segmentDuration(target)), null);
        }
    }

    @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}

    private void finishClosing() {
        // Black is the handoff frame. Reveal the cover once the closing segment finishes.
        animateTo(1f, segmentDuration(1f), () -> animateTo(0f, COVER_REVEAL_MS, null));
    }

    private void finishOpening() {
        animateTo(0f, segmentDuration(0f), null);
    }

    private int segmentDuration(float target) {
        return Math.max(60, Math.round(HALF_DURATION_MS * Math.abs(target - progress) / HALFWAY));
    }

    private void animateTo(float target, int duration, Runnable after) {
        stopAnimation();
        ValueAnimator animator = ValueAnimator.ofFloat(progress, target);
        transition = animator;
        animator.setDuration(duration);
        animator.setInterpolator(EASE);
        animator.addUpdateListener(frame -> apply((float) frame.getAnimatedValue()));
        animator.addListener(new AnimatorListenerAdapter() {
            @Override public void onAnimationEnd(Animator ended) {
                if (transition != ended) return;
                transition = null;
                if (after != null) after.run();
            }
        });
        animator.start();
    }

    private void apply(float amount) {
        progress = amount;
        if (Build.VERSION.SDK_INT >= 31) settings.setRenderEffect(blur(amount));
        int alpha = Math.round(255f * Math.max(0f, 2f * amount - 1f));
        if (alpha > 0) {
            resize();
            blackout.setAlpha(alpha);
            if (!blackoutShown) {
                settings.getOverlay().add(blackout);
                blackoutShown = true;
            }
        } else if (blackoutShown) {
            settings.getOverlay().remove(blackout);
            blackoutShown = false;
        }
    }

    void resize() {
        blackout.setBounds(0, 0, settings.getWidth(), settings.getHeight());
    }

    private RenderEffect blur(float amount) {
        int level = Math.round(amount * MAX_BLUR_LEVEL);
        if (level == 0) return null;
        float density = settings.getResources().getDisplayMetrics().density;
        if (blurLevels == null || blurDensity != density) {
            blurLevels = new RenderEffect[MAX_BLUR_LEVEL + 1];
            blurDensity = density;
        }
        if (blurLevels[level] == null) {
            float radius = level * .9f * density;
            blurLevels[level] = RenderEffect.createBlurEffect(radius, radius, Shader.TileMode.CLAMP);
        }
        return blurLevels[level];
    }

    void cancel() {
        stopAnimation();
        previousAngle = Float.NaN;
        previousSample = 0;
        apply(0f);
    }

    private void stopAnimation() {
        ValueAnimator animator = transition;
        transition = null;
        if (animator != null) animator.cancel();
    }
}
