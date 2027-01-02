package com.gta6.ifruit;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.graphics.Outline;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.LayerDrawable;
import android.os.Bundle;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.FrameLayout;
import android.widget.ImageButton;

/** Positions the phone's aspect-fit surface beside the live GPS sheet with fluid animations. */
final class LiveGpsSplit {
    static final float SPLIT_CORNER_DP = SplitLayout.SPLIT_CORNER_DP;
    static final int DIVIDER_DP = SplitLayout.DIVIDER_DP;

    private final View root, phone, map;
    private final ImageButton divider;
    private final float density;
    private final int slop;
    private final Drawable paneFrame;
    private boolean active, phoneOnLeft = true, dragging, detentHit, exiting;
    private float phoneShare = Float.NaN, downX;
    private int downWidth, lastDetentZone;
    private ValueAnimator splitAnim;

    LiveGpsSplit(View root, View map) {
        this.root = root;
        this.map = map;
        phone = root.findViewById(R.id.livePhonePane);
        divider = root.findViewById(R.id.liveGpsDivider);
        density = root.getResources().getDisplayMetrics().density;
        slop = ViewConfiguration.get(root.getContext()).getScaledTouchSlop();
        paneFrame = root.getContext().getDrawable(R.drawable.split_pane_frame);

        Drawable pill = root.getContext().getDrawable(R.drawable.split_divider_pill);
        Drawable icon = root.getContext().getDrawable(R.drawable.gps_ic_swap);
        if (pill != null && icon != null) {
            LayerDrawable grabber = new LayerDrawable(new Drawable[]{pill, icon});
            int pw = dp(28), ph = dp(72), iw = dp(18), ih = dp(18);
            grabber.setLayerSize(0, pw, ph);
            grabber.setLayerGravity(0, Gravity.CENTER);
            grabber.setLayerSize(1, iw, ih);
            grabber.setLayerGravity(1, Gravity.CENTER);
            divider.setImageDrawable(grabber);
        }

        phone.setOutlineProvider(new ViewOutlineProvider() {
            @Override public void getOutline(View view, Outline outline) {
                if (active && available()) {
                    outline.setRoundRect(0, 0, view.getWidth(), view.getHeight(), SPLIT_CORNER_DP * density);
                } else {
                    outline.setRect(0, 0, view.getWidth(), view.getHeight());
                }
            }
        });
        phone.setClipToOutline(true);

        divider.setOnClickListener(view -> swapAnimated());
        divider.setOnTouchListener(this::drag);
        divider.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override public void onInitializeAccessibilityNodeInfo(View host, AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.addAction(new AccessibilityNodeInfo.AccessibilityAction(
                        AccessibilityNodeInfo.ACTION_SCROLL_FORWARD, "Make iFruit pane wider"));
                info.addAction(new AccessibilityNodeInfo.AccessibilityAction(
                        AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD, "Make iFruit pane narrower"));
            }

            @Override public boolean performAccessibilityAction(View host, int action, Bundle arguments) {
                if (action == AccessibilityNodeInfo.ACTION_SCROLL_FORWARD
                        || action == AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD) {
                    resize(phoneWidth() + dp(action == AccessibilityNodeInfo.ACTION_SCROLL_FORWARD ? 24 : -24));
                    return true;
                }
                return super.performAccessibilityAction(host, action, arguments);
            }
        });
    }

    boolean available() {
        return SplitLayout.isAvailable(root.getWidth(), root.getHeight(), density);
    }

    boolean isActive() { return active; }

    void setActive(boolean active) {
        cancelAnimations();
        exiting = false;
        this.active = active;
        layout();
    }

    void setActiveAnimated(boolean active) {
        if (!active) {
            setActive(false);
            return;
        }
        cancelAnimations();
        exiting = false;
        boolean wasActive = this.active && available();
        int oldPhoneCenter = phone.getWidth() > 0 ? phone.getLeft() + phone.getWidth() / 2 : root.getWidth() / 2;
        this.active = true;
        layout();
        if (wasActive || !available() || !FruitMotion.enabled() || root.getWidth() <= 0) return;

        SplitLayout.Bounds b = currentBounds();
        float newPhoneCenter = b.phoneLeft + b.phoneWidth / 2f;
        float phoneStartTx = oldPhoneCenter - newPhoneCenter;
        float mapStartTx = (phoneOnLeft ? 1f : -1f) * dp(48);

        phone.setTranslationX(phoneStartTx);
        map.setTranslationX(mapStartTx);
        map.setScaleX(0.96f);
        map.setScaleY(0.96f);
        map.setAlpha(0f);
        divider.setScaleY(0.65f);
        divider.setAlpha(0f);

        ValueAnimator anim = ValueAnimator.ofFloat(0f, 1f);
        splitAnim = anim;
        anim.setDuration(330);
        anim.setInterpolator(FruitMotion.FLUID_OUT);
        anim.addUpdateListener(a -> {
            float t = (float) a.getAnimatedValue();
            float rest = 1f - t;
            phone.setTranslationX(phoneStartTx * rest);
            map.setTranslationX(mapStartTx * rest);
            float scale = 0.96f + 0.04f * t;
            map.setScaleX(scale);
            map.setScaleY(scale);
            map.setAlpha(t);
            divider.setScaleY(0.65f + 0.35f * t);
            divider.setAlpha(t);
        });
        anim.addListener(new AnimatorListenerAdapter() {
            private boolean cancelled;
            @Override public void onAnimationCancel(Animator animation) { cancelled = true; }
            @Override public void onAnimationEnd(Animator animation) {
                if (splitAnim == animation) splitAnim = null;
                if (!cancelled) resetTransforms();
            }
        });
        anim.start();
    }

    void animateExit(Runnable onEnd) {
        if (!active || !available() || !FruitMotion.enabled() || root.getWidth() <= 0) {
            onEnd.run();
            return;
        }
        if (exiting) return;
        cancelAnimations();
        exiting = true;
        SplitLayout.Bounds b = currentBounds();
        float phoneTargetTx = root.getWidth() / 2f - (b.phoneLeft + b.phoneWidth / 2f);
        float mapTargetTx = (phoneOnLeft ? 1f : -1f) * dp(44);

        ValueAnimator anim = ValueAnimator.ofFloat(0f, 1f);
        splitAnim = anim;
        anim.setDuration(230);
        anim.setInterpolator(FruitMotion.FLUID_OUT);
        anim.addUpdateListener(a -> {
            float t = (float) a.getAnimatedValue();
            phone.setTranslationX(phoneTargetTx * t * 0.45f);
            map.setTranslationX(mapTargetTx * t);
            float scale = 1f - 0.04f * t;
            map.setScaleX(scale);
            map.setScaleY(scale);
            map.setAlpha(1f - t);
            divider.setScaleY(1f - 0.3f * t);
            divider.setAlpha(1f - t);
        });
        anim.addListener(new AnimatorListenerAdapter() {
            private boolean cancelled;
            @Override public void onAnimationCancel(Animator animation) { cancelled = true; }
            @Override public void onAnimationEnd(Animator animation) {
                if (splitAnim == animation) splitAnim = null;
                exiting = false;
                resetTransforms();
                if (!cancelled) onEnd.run();
            }
        });
        anim.start();
    }

    void cancelAnimations() {
        ValueAnimator anim = splitAnim;
        splitAnim = null;
        if (anim != null) anim.cancel();
        exiting = false;
        resetTransforms();
    }

    private void resetTransforms() {
        FruitMotion.resetTransforms(phone);
        FruitMotion.resetTransforms(map);
        FruitMotion.resetTransforms(divider);
    }

    private void swapAnimated() {
        if (!active || !available()) return;
        cancelAnimations();
        SplitLayout.Bounds old = currentBounds();
        phoneOnLeft = !phoneOnLeft;
        layout();
        HapticPlayer.feedback(divider, HapticFeedbackConstants.CONTEXT_CLICK);
        if (!FruitMotion.enabled() || root.getWidth() <= 0) return;

        SplitLayout.Bounds next = currentBounds();
        float dxPhone = old.phoneLeft - next.phoneLeft;
        float dxMap = old.mapLeft - next.mapLeft;
        float dxDiv = old.dividerLeft - next.dividerLeft;

        phone.setTranslationX(dxPhone);
        map.setTranslationX(dxMap);
        divider.setTranslationX(dxDiv);

        ValueAnimator anim = ValueAnimator.ofFloat(0f, 1f);
        splitAnim = anim;
        anim.setDuration(360);
        anim.setInterpolator(FruitMotion.FLUID_OUT);
        anim.addUpdateListener(a -> {
            float t = (float) a.getAnimatedValue();
            float rest = 1f - t;
            phone.setTranslationX(dxPhone * rest);
            map.setTranslationX(dxMap * rest);
            divider.setTranslationX(dxDiv * rest);
            float scale = 1f - 0.018f * (float) Math.sin(Math.PI * t);
            phone.setScaleX(scale);
            phone.setScaleY(scale);
            map.setScaleX(scale);
            map.setScaleY(scale);
            divider.setRotation(180f * t);
        });
        anim.addListener(new AnimatorListenerAdapter() {
            private boolean cancelled;
            @Override public void onAnimationCancel(Animator animation) { cancelled = true; }
            @Override public void onAnimationEnd(Animator animation) {
                if (splitAnim == animation) splitAnim = null;
                if (!cancelled) resetTransforms();
            }
        });
        anim.start();
    }

    private int dp(int value) { return Math.round(value * density); }

    private int space() { return root.getWidth() - dp(DIVIDER_DP); }

    private int clamp(int width) {
        return SplitLayout.clampPhoneWidth(width, space(), density);
    }

    private int phoneWidth() {
        // The native portrait stream is twice as tall as it is wide.
        return clamp(Float.isNaN(phoneShare) ? root.getHeight() / 2 : Math.round(space() * phoneShare));
    }

    private SplitLayout.Bounds currentBounds() {
        return SplitLayout.computeBounds(root.getWidth(), phoneWidth(), density, phoneOnLeft);
    }

    private int detentZone(int rawWidth) {
        int s = space();
        int min = dp(184);
        int max = s - dp(400);
        int ideal = clamp(root.getHeight() / 2);
        if (rawWidth <= min) return -2;
        if (rawWidth >= max) return 2;
        if (Math.abs(rawWidth - ideal) <= dp(10)) return 0;
        return rawWidth < ideal ? -1 : 1;
    }

    private void resize(int width) {
        if (!active || !available()) return;
        phoneShare = (float) clamp(width) / space();
        layout();
    }

    private boolean drag(View view, MotionEvent event) {
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                cancelAnimations();
                downX = event.getRawX();
                downWidth = phoneWidth();
                lastDetentZone = detentZone(downWidth);
                detentHit = false;
                dragging = false;
                view.setPressed(true);
                view.setActivated(true);
                if (FruitMotion.enabled()) {
                    view.animate().scaleX(1.06f).scaleY(1.06f).setDuration(90)
                            .setInterpolator(FruitMotion.PRESS_DOWN).start();
                }
                HapticPlayer.feedback(view, HapticFeedbackConstants.CLOCK_TICK);
                return true;
            case MotionEvent.ACTION_MOVE:
                float delta = event.getRawX() - downX;
                if (Math.abs(delta) > slop) dragging = true;
                if (dragging) {
                    int target = downWidth + Math.round(phoneOnLeft ? delta : -delta);
                    int zone = detentZone(target);
                    if (zone != lastDetentZone && (zone == 0 || zone == -2 || zone == 2)) {
                        if (!detentHit) {
                            HapticPlayer.feedback(view, HapticFeedbackConstants.CLOCK_TICK);
                            detentHit = true;
                        }
                    } else if (zone != 0 && zone != -2 && zone != 2) {
                        detentHit = false;
                    }
                    lastDetentZone = zone;
                    resize(target);
                }
                return true;
            case MotionEvent.ACTION_UP:
                view.setPressed(false);
                view.setActivated(false);
                if (FruitMotion.enabled()) {
                    view.animate().scaleX(1f).scaleY(1f).setDuration(220)
                            .setInterpolator(FruitMotion.SPRING_POP).start();
                } else {
                    view.setScaleX(1f);
                    view.setScaleY(1f);
                }
                if (!dragging) view.performClick();
                return true;
            case MotionEvent.ACTION_CANCEL:
                view.setPressed(false);
                view.setActivated(false);
                if (FruitMotion.enabled()) {
                    view.animate().scaleX(1f).scaleY(1f).setDuration(220)
                            .setInterpolator(FruitMotion.SPRING_POP).start();
                } else {
                    view.setScaleX(1f);
                    view.setScaleY(1f);
                }
                return true;
            default:
                return true;
        }
    }

    private void layout() {
        boolean splitNow = active && available();
        if (!splitNow) {
            position(phone, ViewGroup.LayoutParams.MATCH_PARENT, 0);
            position(map, ViewGroup.LayoutParams.MATCH_PARENT, 0);
            phone.setForeground(null);
            map.setForeground(null);
            phone.invalidateOutline();
            map.invalidateOutline();
            divider.setVisibility(View.GONE);
            return;
        }
        SplitLayout.Bounds b = currentBounds();
        position(phone, b.phoneWidth, b.phoneLeft);
        position(map, b.mapWidth, b.mapLeft);
        position(divider, b.dividerWidth, b.dividerLeft);
        if (paneFrame != null) {
            if (phone.getForeground() == null) phone.setForeground(paneFrame.getConstantState() != null
                    ? paneFrame.getConstantState().newDrawable() : paneFrame);
            if (map.getForeground() == null) map.setForeground(paneFrame.getConstantState() != null
                    ? paneFrame.getConstantState().newDrawable() : paneFrame);
        }
        phone.invalidateOutline();
        map.invalidateOutline();
        divider.setVisibility(View.VISIBLE);
    }

    private static void position(View pane, int width, int left) {
        FrameLayout.LayoutParams params = (FrameLayout.LayoutParams) pane.getLayoutParams();
        if (params.width == width && params.leftMargin == left) return;
        params.width = width;
        params.gravity = Gravity.TOP | Gravity.LEFT;
        params.leftMargin = left;
        pane.setLayoutParams(params);
    }
}
