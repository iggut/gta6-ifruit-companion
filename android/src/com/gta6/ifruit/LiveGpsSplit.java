package com.gta6.ifruit;

import android.os.Bundle;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.FrameLayout;

/** Positions the phone's aspect-fit surface beside the live GPS sheet. */
final class LiveGpsSplit {
    private final View root, phone, map, divider;
    private final float density;
    private final int slop;
    private boolean active, phoneOnLeft = true, dragging;
    private float phoneShare = Float.NaN, downX;
    private int downWidth;

    LiveGpsSplit(View root, View map) {
        this.root = root;
        this.map = map;
        phone = root.findViewById(R.id.livePhonePane);
        divider = root.findViewById(R.id.liveGpsDivider);
        density = root.getResources().getDisplayMetrics().density;
        slop = ViewConfiguration.get(root.getContext()).getScaledTouchSlop();
        divider.setOnClickListener(view -> {
            phoneOnLeft = !phoneOnLeft;
            layout();
        });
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
        int width = root.getWidth(), height = root.getHeight();
        return width >= dp(640) && height >= dp(300)
                && (width > height || width >= dp(700) && height < width * 1.6f);
    }

    boolean isActive() { return active; }

    void setActive(boolean active) {
        this.active = active;
        layout();
    }

    private int dp(int value) { return Math.round(value * density); }

    private int space() { return root.getWidth() - dp(40); }

    private int clamp(int width) {
        return Math.max(dp(184), Math.min(width, space() - dp(400)));
    }

    private int phoneWidth() {
        // The native portrait stream is twice as tall as it is wide.
        return clamp(Float.isNaN(phoneShare) ? root.getHeight() / 2 : Math.round(space() * phoneShare));
    }

    private void resize(int width) {
        if (!active || !available()) return;
        phoneShare = (float) clamp(width) / space();
        layout();
    }

    private boolean drag(View view, MotionEvent event) {
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                downX = event.getRawX();
                downWidth = phoneWidth();
                dragging = false;
                view.setPressed(true);
                return true;
            case MotionEvent.ACTION_MOVE:
                float delta = event.getRawX() - downX;
                if (Math.abs(delta) > slop) dragging = true;
                if (dragging) resize(downWidth + Math.round(phoneOnLeft ? delta : -delta));
                return true;
            case MotionEvent.ACTION_UP:
                view.setPressed(false);
                if (!dragging) view.performClick();
                return true;
            case MotionEvent.ACTION_CANCEL:
                view.setPressed(false);
                return true;
            default:
                return true;
        }
    }

    private void layout() {
        if (!active || !available()) {
            position(phone, ViewGroup.LayoutParams.MATCH_PARENT, 0);
            position(map, ViewGroup.LayoutParams.MATCH_PARENT, 0);
            divider.setVisibility(View.GONE);
            return;
        }
        int phoneWidth = phoneWidth();
        int mapWidth = space() - phoneWidth;
        int split = phoneOnLeft ? phoneWidth : mapWidth;
        position(phone, phoneWidth, phoneOnLeft ? 0 : split + dp(40));
        position(map, mapWidth, phoneOnLeft ? split + dp(40) : 0);
        position(divider, dp(40), split);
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
