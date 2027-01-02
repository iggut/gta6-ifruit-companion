package com.gta6.ifruit;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.graphics.Color;
import android.graphics.Rect;
import android.graphics.RenderEffect;
import android.graphics.Shader;
import android.graphics.drawable.ColorDrawable;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.os.Build;
import android.view.View;
import android.view.WindowManager;
import android.view.animation.PathInterpolator;

final class SettingsFoldMotion implements SensorEventListener {
    private static final PathInterpolator EASE = new PathInterpolator(.3f, .15f, .25f, 1f);
    private static final float HALFWAY = .5f;
    private static final int HALF_DURATION_MS = 220;
    private static final int INNER_REVEAL_MS = 165;
    private static final int CLOSE_TO_BLACK_MS = 72;
    private static final int COVER_REVEAL_MS = 160;
    private static final int COVER_FALLBACK_MS = 450;
    private static final long QUICK_SAMPLE_GAP_NS = 150_000_000L;
    private static final int MAX_BLUR_LEVEL = 20;

    private final View settings;
    private final SensorManager sensors;
    private final Sensor hinge;
    private final ColorDrawable blackout = new ColorDrawable(Color.BLACK);
    private final Runnable revealCover = () -> animateTo(0f, COVER_REVEAL_MS, null);
    private boolean listening, blackoutShown;
    private boolean awaitingInner, revealingInner, closingToBlack;
    private int panelShortEdge, panelLongEdge;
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

        if (angle <= 5f) {
            boolean wasClosing = !awaitingInner && !Float.isNaN(previous) && previous > 5f;
            awaitingInner = true;
            revealingInner = false;
            if (wasClosing) {
                finishClosing();
                if (transition == null) scheduleCoverFallback();
            }
            return;
        }
        if (awaitingInner || revealingInner) return;

        if (angle >= 175f) {
            closingToBlack = false;
            if (progress > 0f || transition != null) finishOpening();
        } else if (angle < 88f && angle < previous) {
            finishClosing();
        } else if (Math.abs(angle - 90f) <= 2f) {
            closingToBlack = false;
            int duration = segmentDuration(HALFWAY);
            if (!Float.isNaN(previous) && sampleGap > 0 && sampleGap <= QUICK_SAMPLE_GAP_NS) {
                duration = Math.min(100, duration);
            }
            animateTo(HALFWAY, duration, null);
        } else {
            closingToBlack = false;
            float target = 1f - angle / 180f;
            animateTo(target, Math.min(95, segmentDuration(target)), null);
        }
    }

    @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}

    private void finishClosing() {
        if (closingToBlack) return;
        closingToBlack = true;
        animateTo(1f, CLOSE_TO_BLACK_MS, () -> {
            if (awaitingInner) scheduleCoverFallback();
        });
    }

    private void scheduleCoverFallback() {
        // A missing resize callback must never leave Settings black.
        settings.removeCallbacks(revealCover);
        settings.postDelayed(revealCover, COVER_FALLBACK_MS);
    }

    void onViewportChanged() {
        resize();
        if (hinge == null || Build.VERSION.SDK_INT < 30) return;
        WindowManager windows = settings.getContext().getSystemService(WindowManager.class);
        Rect bounds = windows.getMaximumWindowMetrics().getBounds();
        int shortEdge = Math.min(bounds.width(), bounds.height());
        int longEdge = Math.max(bounds.width(), bounds.height());
        int oldShortEdge = panelShortEdge;
        int oldLongEdge = panelLongEdge;
        panelShortEdge = shortEdge;
        panelLongEdge = longEdge;
        if (!settings.isShown() || !ValueAnimator.areAnimatorsEnabled() || Float.isNaN(previousAngle)
                || oldShortEdge == 0 || longEdge < oldLongEdge * .72f || longEdge > oldLongEdge * 1.38f) return;

        // The cover and inner panel can share one logical display ID. Compare
        // maximum bounds so rotation, split-screen and the keyboard do not trigger a fade.
        if (shortEdge > oldShortEdge * 1.25f) {
            awaitingInner = false;
            revealingInner = true;
            closingToBlack = false;
            settings.removeCallbacks(revealCover);
            apply(1f);
            animateTo(HALFWAY, INNER_REVEAL_MS, () -> {
                revealingInner = false;
                if (previousAngle >= 175f) finishOpening();
            });
        } else if (oldShortEdge > shortEdge * 1.25f) {
            awaitingInner = true;
            revealingInner = false;
            closingToBlack = false;
            settings.removeCallbacks(revealCover);
            apply(1f);
            revealCover.run();
        }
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
        settings.removeCallbacks(revealCover);
        awaitingInner = false;
        revealingInner = false;
        closingToBlack = false;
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
