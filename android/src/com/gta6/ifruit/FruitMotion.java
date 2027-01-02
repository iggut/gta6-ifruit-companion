package com.gta6.ifruit;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.TimeInterpolator;
import android.animation.ValueAnimator;
import android.graphics.RenderEffect;
import android.graphics.Shader;
import android.os.Build;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.view.animation.DecelerateInterpolator;
import android.view.animation.PathInterpolator;

/**
 * Shared iPhone-quality spring physics, motion curves, frosted window polish,
 * and reduced-motion-safe animations across the Android companion.
 */
final class FruitMotion {
    static final PathInterpolator FLUID_OUT = new PathInterpolator(0.22f, 1.0f, 0.36f, 1.0f);
    static final PathInterpolator SPRING_POP = new PathInterpolator(0.18f, 1.10f, 0.32f, 1.0f);
    static final PathInterpolator EXIT_EASE = new PathInterpolator(0.38f, 0.0f, 0.80f, 0.20f);
    static final DecelerateInterpolator PRESS_DOWN = new DecelerateInterpolator(1.6f);

    private static final int TAG_TARGET_VISIBLE = R.id.fruitMotionTarget;
    private static final int TAG_BLUR_RADIUS = R.id.fruitMotionBlur;

    private FruitMotion() {}

    static boolean enabled() {
        return ValueAnimator.areAnimatorsEnabled();
    }

    /**
     * Pure-math analytic damped harmonic oscillator normalized so f(0) == 0 and f(1) == 1.
     * Supports under-damped (0 < dampingRatio < 1) and critically/over-damped (>= 1) motion.
     */
    static float springSample(float t, float dampingRatio, float frequency) {
        return FruitSpring.sample(t, dampingRatio, frequency);
    }

    static TimeInterpolator springInterpolator(float dampingRatio, float frequency) {
        return input -> springSample(input, dampingRatio, frequency);
    }

    static void tactile(View view) {
        tactile(view, 0.94f);
    }

    static void tactile(View view, float pressedScale) {
        if (view == null) return;
        view.setOnTouchListener((v, e) -> {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    v.animate().cancel();
                    if (enabled()) {
                        v.animate().scaleX(pressedScale).scaleY(pressedScale).alpha(0.84f)
                                .setDuration(85).setInterpolator(PRESS_DOWN).start();
                    } else {
                        v.setScaleX(pressedScale);
                        v.setScaleY(pressedScale);
                        v.setAlpha(0.84f);
                    }
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    v.animate().cancel();
                    if (enabled()) {
                        v.animate().scaleX(1f).scaleY(1f).alpha(1f)
                                .setDuration(260).setInterpolator(SPRING_POP).start();
                    } else {
                        v.setScaleX(1f);
                        v.setScaleY(1f);
                        v.setAlpha(1f);
                    }
                    break;
            }
            return false;
        });
    }

    static void polishDialogWindow(Window window, int blurBehindDp, float dimAmount) {
        polishDialogWindow(window, blurBehindDp, dimAmount, true);
    }

    static void polishDialogWindow(Window window, int blurBehindDp, float dimAmount, boolean blurBackground) {
        if (window == null) return;
        window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
        window.setDimAmount(dimAmount);
        if (Build.VERSION.SDK_INT >= 31) {
            float density = window.getContext().getResources().getDisplayMetrics().density;
            int behindPx = Math.max(0, Math.round(blurBehindDp * density));
            int bgPx = blurBackground ? Math.max(0, Math.round((blurBehindDp + 10) * density)) : 0;
            if (behindPx > 0) {
                window.addFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND);
                WindowManager.LayoutParams lp = window.getAttributes();
                lp.setBlurBehindRadius(behindPx);
                window.setAttributes(lp);
            }
            if (bgPx > 0) {
                window.setBackgroundBlurRadius(bgPx);
            }
        }
    }

    static void animateVisibility(View view, boolean show, float slideYDp, long enterMs, long exitMs) {
        if (view == null) return;
        Object current = view.getTag(TAG_TARGET_VISIBLE);
        boolean alreadyTarget = current instanceof Boolean && ((Boolean) current) == show;
        if (alreadyTarget && (show ? view.getVisibility() == View.VISIBLE : view.getVisibility() != View.VISIBLE)) {
            return;
        }
        view.setTag(TAG_TARGET_VISIBLE, show);
        view.animate().cancel();

        float slidePx = slideYDp * view.getResources().getDisplayMetrics().density;
        if (!enabled()) {
            view.setAlpha(1f);
            view.setScaleX(1f);
            view.setScaleY(1f);
            view.setTranslationY(0f);
            view.setVisibility(show ? View.VISIBLE : View.GONE);
            return;
        }

        if (show) {
            if (view.getVisibility() != View.VISIBLE) {
                view.setAlpha(0f);
                view.setScaleX(0.88f);
                view.setScaleY(0.88f);
                view.setTranslationY(slidePx);
                view.setVisibility(View.VISIBLE);
            }
            view.animate().alpha(1f).scaleX(1f).scaleY(1f).translationY(0f)
                    .setDuration(enterMs).setInterpolator(SPRING_POP).start();
        } else {
            if (view.getVisibility() != View.VISIBLE) {
                view.setAlpha(1f);
                view.setScaleX(1f);
                view.setScaleY(1f);
                view.setTranslationY(0f);
                return;
            }
            view.animate().alpha(0f).scaleX(0.90f).scaleY(0.90f).translationY(slidePx * 0.5f)
                    .setDuration(exitMs).setInterpolator(EXIT_EASE)
                    .setListener(new AnimatorListenerAdapter() {
                        private boolean cancelled;
                        @Override public void onAnimationCancel(Animator animation) {
                            cancelled = true;
                        }
                        @Override public void onAnimationEnd(Animator animation) {
                            view.animate().setListener(null);
                            if (cancelled) return;
                            Object target = view.getTag(TAG_TARGET_VISIBLE);
                            if (target instanceof Boolean && !((Boolean) target)) {
                                view.setVisibility(View.GONE);
                            }
                            view.setAlpha(1f);
                            view.setScaleX(1f);
                            view.setScaleY(1f);
                            view.setTranslationY(0f);
                        }
                    }).start();
        }
    }

    static void revealChildrenStaggered(ViewGroup group, int startIndex, float slideYDp) {
        if (group == null || !enabled()) return;
        float slidePx = slideYDp * group.getResources().getDisplayMetrics().density;
        int visibleIndex = 0;
        for (int i = Math.max(0, startIndex); i < group.getChildCount(); i++) {
            View child = group.getChildAt(i);
            if (child.getVisibility() != View.VISIBLE) continue;
            child.animate().cancel();
            child.setAlpha(0f);
            child.setTranslationY(slidePx);
            long delay = Math.min(visibleIndex, 8) * 26L;
            child.animate().alpha(1f).translationY(0f)
                    .setStartDelay(delay).setDuration(240).setInterpolator(FLUID_OUT)
                    .withEndAction(() -> {
                        child.setAlpha(1f);
                        child.setTranslationY(0f);
                    }).start();
            visibleIndex++;
        }
    }

    static void setBackdropBlur(View view, float radiusDp) {
        if (view == null || Build.VERSION.SDK_INT < 31) return;
        float target = enabled() && radiusDp > 0f ? radiusDp : 0f;
        Object prev = view.getTag(TAG_BLUR_RADIUS);
        if (prev instanceof Float && Math.abs(((Float) prev) - target) < 0.01f) return;
        view.setTag(TAG_BLUR_RADIUS, target);
        if (target <= 0f) {
            view.setRenderEffect(null);
        } else {
            float px = target * view.getResources().getDisplayMetrics().density;
            view.setRenderEffect(RenderEffect.createBlurEffect(px, px, Shader.TileMode.CLAMP));
        }
    }

    static void resetTransforms(View view) {
        if (view == null) return;
        view.animate().cancel();
        view.setTranslationX(0f);
        view.setTranslationY(0f);
        view.setScaleX(1f);
        view.setScaleY(1f);
        view.setRotation(0f);
        view.setAlpha(1f);
    }
}
