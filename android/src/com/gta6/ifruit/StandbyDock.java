package com.gta6.ifruit;

import android.content.Context;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.util.AttributeSet;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.PathInterpolator;
import android.widget.Button;

/** Equal touch targets. An offer that becomes invisible keeps its original slot. */
public final class StandbyDock extends ViewGroup {
    private static final float CORNER = .26f;
    private static final PathInterpolator RELEASE = new PathInterpolator(.22f, 1f, .32f, 1f);
    private int tileSize;
    private int columns, rowHeight, inset, visibleCount;

    public StandbyDock(Context context, AttributeSet attrs) {
        super(context, attrs);
        setLayoutDirection(LAYOUT_DIRECTION_LTR);
    }

    static void tactile(View view) {
        view.setOnTouchListener((v, e) -> {
            switch (e.getActionMasked()) {
                case android.view.MotionEvent.ACTION_DOWN:
                    v.animate().scaleX(.91f).scaleY(.91f).alpha(.78f).setDuration(90).start();
                    break;
                case android.view.MotionEvent.ACTION_UP:
                case android.view.MotionEvent.ACTION_CANCEL:
                    v.animate().scaleX(1).scaleY(1).alpha(1).setDuration(240).setInterpolator(RELEASE).start();
                    break;
            }
            return false;
        });
    }

    @Override protected void onFinishInflate() {
        super.onFinishInflate();
        for (int i = 0; i < getChildCount(); i++) tactile(getChildAt(i));
    }

    private void tile(int id, int glyph, int top, int bottom) {
        GradientDrawable background = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
                new int[]{top, bottom});
        background.setCornerRadius(tileSize * CORNER);
        background.setStroke(1, 0x44ffffff);
        Drawable image = getContext().getDrawable(glyph);
        LayerDrawable layers = new LayerDrawable(new Drawable[]{background, image});
        int pad = Math.round(tileSize * (id == R.id.standbyGallery ? .07f : .17f));
        layers.setLayerInset(1, pad, pad, pad, pad);
        layers.setBounds(0, 0, tileSize, tileSize);
        ((Button) findViewById(id)).setCompoundDrawables(null, layers, null, null);
    }

    @Override protected void onMeasure(int w, int h) {
        float dp = getResources().getDisplayMetrics().density;
        visibleCount = 0;
        for (int i = 0; i < getChildCount(); i++) {
            if (getChildAt(i).getVisibility() != GONE) visibleCount++;
        }
        int desiredWidth = Math.round((visibleCount * 60 + 16) * dp);
        int width = resolveSize(desiredWidth, w);
        inset = Math.round(8 * dp);
        int fit = Math.max(1, (width - 2 * inset) / Math.round(48 * dp));
        int rows = Math.max(1, (visibleCount + fit - 1) / fit);
        columns = Math.max(1, (visibleCount + rows - 1) / rows);
        int size = Math.min(Math.round(43 * dp),
                Math.max(1, (width - 2 * inset) / columns - Math.round(5 * dp)));
        if (tileSize != size) {
            tileSize = size;
            if (getBackground() instanceof GradientDrawable)
                ((GradientDrawable) getBackground().mutate()).setCornerRadius(tileSize * CORNER);
            tile(R.id.standbyShare, R.drawable.dock_share, 0xff72cfff, 0xff265cff);
            tile(R.id.standbyMessages, R.drawable.dock_message, 0xff73f579, 0xff0bc05c);
            tile(R.id.standbyGallery, R.drawable.dock_gallery, 0xffffffff, 0xffeaeefa);
            tile(R.id.standbyGps, R.drawable.dock_gps, 0xffc2f9ec, 0xff6cc5ff);
            tile(R.id.standbyAlerts, R.drawable.dock_alert, 0xffffb052, 0xffff5240);
            tile(R.id.standbySetup, R.drawable.dock_setup, 0xffa4adbf, 0xff495369);
        }
        setMeasuredDimension(width, resolveSize(Math.round(79 * dp) * rows, h));
        rowHeight = getMeasuredHeight() / rows;
        arrange(width, false);
    }

    private void arrange(int width, boolean layout) {
        int i = 0;
        int span = Math.max(0, width - 2 * inset);
        for (int k = 0; k < getChildCount(); k++) {
            View child = getChildAt(k);
            if (child.getVisibility() == GONE) continue;
            int row = i / columns;
            int col = i % columns;
            int count = Math.min(columns, visibleCount - row * columns);
            int start = inset + span * (columns - count) / (2 * columns);
            int l = start + span * col / columns;
            int r = start + span * (col + 1) / columns;
            if (layout) {
                child.layout(l, row * rowHeight, r, (row + 1) * rowHeight);
            } else {
                if (child.getPaddingTop() != inset) child.setPadding(0, inset, 0, 0);
                child.measure(MeasureSpec.makeMeasureSpec(r - l, MeasureSpec.EXACTLY),
                        MeasureSpec.makeMeasureSpec(rowHeight, MeasureSpec.EXACTLY));
            }
            i++;
        }
    }

    @Override protected void onLayout(boolean changed, int l, int t, int r, int b) {
        arrange(r-l, true);
    }
}
