package com.gta6.ifruit;

import android.content.Context;
import android.util.AttributeSet;
import android.view.MotionEvent;
import android.view.ViewConfiguration;
import android.widget.FrameLayout;

/** Only an intentional single-finger drag from the edge belongs to the sheet.
 * A pan or pinch starting inside the canvas stays with the map. */
public final class NavigationSheet extends FrameLayout {
    interface ReturnGesture {
        void drag(float fraction);
        void finish(boolean commit);
    }

    private ReturnGesture gesture;
    private final int slop;
    private final float edge;
    private float startX, startY;
    private boolean tracking, dragging, blocked, edgeReturn = true;

    public NavigationSheet(Context context, AttributeSet attrs) {
        super(context, attrs);
        slop = ViewConfiguration.get(context).getScaledTouchSlop();
        edge = 24 * getResources().getDisplayMetrics().density;
    }

    void onReturn(ReturnGesture gesture) { this.gesture = gesture; }

    void setEdgeReturn(boolean enabled) {
        edgeReturn = enabled;
        tracking = dragging = false;
    }

    void blockInput(boolean block) {
        blocked = block;
        if (block) tracking = dragging = false;
    }

    @Override public boolean dispatchTouchEvent(MotionEvent e) {
        if (blocked) return true;
        return super.dispatchTouchEvent(e);
    }

    @Override public boolean onInterceptTouchEvent(MotionEvent e) {
        int action = e.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            startX = e.getX();
            startY = e.getY();
            tracking = edgeReturn && gesture != null && startX <= edge;
            dragging = false;
        } else if (action == MotionEvent.ACTION_POINTER_DOWN || action == MotionEvent.ACTION_CANCEL) {
            tracking = false;
        } else if (tracking && action == MotionEvent.ACTION_MOVE) {
            float x = e.getX() - startX, y = Math.abs(e.getY() - startY);
            if (y > slop && y > x || x < -slop) tracking = false;
            else if (x > slop && x > y * 1.3f) {
                dragging = true;
                return true;
            }
        }
        return false;
    }

    @Override public void requestDisallowInterceptTouchEvent(boolean disallow) {
        // The map normally consumes drags. Reserve the first 24dp until the
        // movement direction is known, then respect its ordinary touch rules.
        if (!tracking || !disallow) super.requestDisallowInterceptTouchEvent(disallow);
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        if (!dragging) return true;
        float distance = Math.max(0, (e.getX()-startX) / Math.max(1, getWidth()));
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_MOVE:
                gesture.drag(Math.min(.92f, distance));
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
            case MotionEvent.ACTION_POINTER_DOWN:
                tracking = dragging = false;
                gesture.finish(e.getActionMasked() == MotionEvent.ACTION_UP && distance >= .28f);
                break;
        }
        return true;
    }
}
