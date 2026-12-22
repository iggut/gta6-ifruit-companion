package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.os.SystemClock;
import android.util.AttributeSet;
import android.view.View;

/**
 * Lightweight hardware-accelerated visual feedback overlay over the iFruit stream:
 * tap ripples, target icon ring glow, swipe chevron pulses, and action/back badges.
 */
public final class TouchOverlayView extends View {
    private static final long RIPPLE_MS = 240L;
    private static final long SWIPE_MS = 220L;
    private static final long BADGE_MS = 340L;

    private final Paint ripplePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint ringPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint chevronPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint badgeBgPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint badgeTextPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path chevronPath = new Path();

    private float density = 1f;
    private boolean enabled = true;

    private float rippleX, rippleY;
    private long rippleStartMs = -1L;

    private float targetX, targetY, targetR;
    private long targetStartMs = -1L;

    private float swipeX, swipeY;
    private String swipeDir = "";
    private long swipeStartMs = -1L;

    private String badgeText = "";
    private long badgeStartMs = -1L;

    public TouchOverlayView(Context context) {
        super(context);
        init(context);
    }

    public TouchOverlayView(Context context, AttributeSet attrs) {
        super(context, attrs);
        init(context);
    }

    private void init(Context context) {
        density = context.getResources().getDisplayMetrics().density;
        setClickable(false);
        setFocusable(false);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);

        ripplePaint.setStyle(Paint.Style.STROKE);
        ripplePaint.setStrokeWidth(2.5f * density);
        ripplePaint.setColor(0xFF6FE86F);

        ringPaint.setStyle(Paint.Style.STROKE);
        ringPaint.setStrokeWidth(3f * density);
        ringPaint.setColor(0xFF6FE86F);

        chevronPaint.setStyle(Paint.Style.STROKE);
        chevronPaint.setStrokeWidth(3.5f * density);
        chevronPaint.setStrokeCap(Paint.Cap.ROUND);
        chevronPaint.setStrokeJoin(Paint.Join.ROUND);
        chevronPaint.setColor(0xFFE8FFE8);

        badgeBgPaint.setStyle(Paint.Style.FILL);
        badgeBgPaint.setColor(0xCC121A14);

        badgeTextPaint.setColor(0xFF6FE86F);
        badgeTextPaint.setTextSize(15f * density);
        badgeTextPaint.setTextAlign(Paint.Align.CENTER);
        badgeTextPaint.setFakeBoldText(true);
    }

    public void setOverlayEnabled(boolean on) {
        enabled = on;
        if (!on) invalidate();
    }

    public void showTap(float x, float y) {
        if (!enabled) return;
        rippleX = x;
        rippleY = y;
        rippleStartMs = SystemClock.uptimeMillis();
        postInvalidateOnAnimation();
    }

    public void showTargetRing(float streamX, float streamY, float radius) {
        if (!enabled) return;
        float w = getWidth(), h = getHeight();
        if (w <= 0 || h <= 0) return;
        float sc = Math.min(w / GridDetector.STREAM_W, h / GridDetector.STREAM_H);
        float ox = (w - GridDetector.STREAM_W * sc) * 0.5f;
        float oy = (h - GridDetector.STREAM_H * sc) * 0.5f;
        targetX = ox + streamX * sc;
        targetY = oy + streamY * sc;
        targetR = radius * sc;
        targetStartMs = SystemClock.uptimeMillis();
        postInvalidateOnAnimation();
    }

    public void showSwipe(String dir, float x, float y) {
        if (!enabled) return;
        swipeDir = dir;
        swipeX = x;
        swipeY = y;
        swipeStartMs = SystemClock.uptimeMillis();
        postInvalidateOnAnimation();
    }

    public void showBadge(String text) {
        if (!enabled) return;
        badgeText = text;
        badgeStartMs = SystemClock.uptimeMillis();
        postInvalidateOnAnimation();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (!enabled) return;
        long now = SystemClock.uptimeMillis();
        boolean animate = false;

        if (rippleStartMs >= 0) {
            float t = (now - rippleStartMs) / (float) RIPPLE_MS;
            if (t < 1f) {
                float r = (12f + 34f * t) * density;
                ripplePaint.setAlpha((int) ((1f - t) * 220f));
                canvas.drawCircle(rippleX, rippleY, r, ripplePaint);
                animate = true;
            } else {
                rippleStartMs = -1L;
            }
        }

        if (targetStartMs >= 0) {
            float t = (now - targetStartMs) / (float) RIPPLE_MS;
            if (t < 1f) {
                ringPaint.setAlpha((int) ((1f - t) * 235f));
                canvas.drawCircle(targetX, targetY, targetR * (0.94f + 0.14f * t), ringPaint);
                animate = true;
            } else {
                targetStartMs = -1L;
            }
        }

        if (swipeStartMs >= 0 && !swipeDir.isEmpty()) {
            float t = (now - swipeStartMs) / (float) SWIPE_MS;
            if (t < 1f) {
                chevronPaint.setAlpha((int) ((1f - t) * 230f));
                float drift = 18f * density * t;
                float size = 12f * density;
                float cx = swipeX, cy = swipeY;
                chevronPath.reset();
                if ("RIGHT".equals(swipeDir)) {
                    cx += drift;
                    chevronPath.moveTo(cx - size * 0.6f, cy - size);
                    chevronPath.lineTo(cx + size * 0.6f, cy);
                    chevronPath.lineTo(cx - size * 0.6f, cy + size);
                } else if ("LEFT".equals(swipeDir)) {
                    cx -= drift;
                    chevronPath.moveTo(cx + size * 0.6f, cy - size);
                    chevronPath.lineTo(cx - size * 0.6f, cy);
                    chevronPath.lineTo(cx + size * 0.6f, cy + size);
                } else if ("UP".equals(swipeDir)) {
                    cy -= drift;
                    chevronPath.moveTo(cx - size, cy + size * 0.6f);
                    chevronPath.lineTo(cx, cy - size * 0.6f);
                    chevronPath.lineTo(cx + size, cy + size * 0.6f);
                } else if ("DOWN".equals(swipeDir)) {
                    cy += drift;
                    chevronPath.moveTo(cx - size, cy - size * 0.6f);
                    chevronPath.lineTo(cx, cy + size * 0.6f);
                    chevronPath.lineTo(cx + size, cy - size * 0.6f);
                }
                canvas.drawPath(chevronPath, chevronPaint);
                animate = true;
            } else {
                swipeStartMs = -1L;
            }
        }

        if (badgeStartMs >= 0 && !badgeText.isEmpty()) {
            float t = (now - badgeStartMs) / (float) BADGE_MS;
            if (t < 1f) {
                int alpha = (int) ((1f - t) * 240f);
                float cx = getWidth() * 0.5f;
                float cy = getHeight() * 0.14f;
                float tw = badgeTextPaint.measureText(badgeText);
                float padX = 16f * density;
                float padY = 10f * density;
                badgeBgPaint.setAlpha((int) (alpha * 0.8f));
                badgeTextPaint.setAlpha(alpha);
                canvas.drawRoundRect(
                        cx - tw * 0.5f - padX, cy - padY - 6f * density,
                        cx + tw * 0.5f + padX, cy + padY,
                        14f * density, 14f * density, badgeBgPaint);
                canvas.drawText(badgeText, cx, cy + 4f * density, badgeTextPaint);
                animate = true;
            } else {
                badgeStartMs = -1L;
            }
        }

        if (animate) {
            postInvalidateOnAnimation();
        }
    }
}
