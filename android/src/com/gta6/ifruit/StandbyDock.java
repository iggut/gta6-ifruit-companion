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
    private static final PathInterpolator RELEASE = new PathInterpolator(.22f, 1f, .32f, 1f);
    private int tileSize;
    private int columns, rows, rowHeight, gap, inset, leftCount;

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
        background.setCornerRadius(tileSize * .26f);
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
        int width = MeasureSpec.getSize(w);
        int n = 0;
        for (int i = 0; i < getChildCount(); i++) if (getChildAt(i).getVisibility() != GONE) n++;
        boolean split = width >= 540 * dp;
        boolean shortWindow = getResources().getConfiguration().screenHeightDp < 465;
        inset = Math.max(0, Math.min(Math.round(6*dp), (width - n * Math.round(48*dp)) / 2));
        rows = width + 1 < Math.round(n * 48 * dp) && !shortWindow ? 2 : 1;
        columns = Math.max(1, (n + rows - 1) / rows);
        gap = split ? Math.round(28*dp) : 0;
        leftCount = split ? n / 2 : columns;
        rowHeight = Math.round((shortWindow ? 57 : 79)*dp);
        int size = Math.min(Math.round((shortWindow ? 31 : 43)*dp),
                (width - 2*inset - gap) / columns - Math.round(5*dp));
        size = Math.max(1, size);
        if (tileSize != size) {
            tileSize = size;
            tile(R.id.standbyShare, R.drawable.dock_share, 0xff72cfff, 0xff265cff);
            tile(R.id.standbyMessages, R.drawable.dock_message, 0xff73f579, 0xff0bc05c);
            tile(R.id.standbyGallery, R.drawable.dock_gallery, 0xffffffff, 0xffeaeefa);
            tile(R.id.standbyGps, R.drawable.dock_gps, 0xffc2f9ec, 0xff6cc5ff);
            tile(R.id.standbyAlerts, R.drawable.dock_alert, 0xffffb052, 0xffff5240);
            tile(R.id.standbySetup, R.drawable.dock_setup, 0xffa4adbf, 0xff495369);
        }
        // Android draws a top compound icon at paddingTop, independently of text gravity.
        int top = Math.round((shortWindow ? 3 : 8) * dp);
        for (int i = 0; i < getChildCount(); i++) {
            View tile = getChildAt(i);
            if (tile.getPaddingTop() != top) tile.setPadding(0, top, 0, 0);
        }
        setMeasuredDimension(width, resolveSize(rowHeight * rows, h));
        rowHeight = getMeasuredHeight() / rows;
        arrange(width, false);
    }

    private void arrange(int width, boolean layout) {
        int i = 0;
        for (int k = 0; k < getChildCount(); k++) {
            View child = getChildAt(k);
            if (child.getVisibility() == GONE) continue;
            int row = i / columns, col = i % columns;
            boolean right = gap > 0 && col >= leftCount;
            int x = right ? (width + gap)/2 : inset;
            int span = gap > 0 ? (width - gap)/2 - inset : width - 2*inset;
            int count = right ? columns - leftCount : leftCount;
            int index = right ? col - leftCount : col;
            int l = x + span * index / count, r = x + span * (index + 1) / count;
            if (layout) child.layout(l, row * rowHeight, r, (row+1) * rowHeight);
            else child.measure(MeasureSpec.makeMeasureSpec(r-l, MeasureSpec.EXACTLY),
                    MeasureSpec.makeMeasureSpec(rowHeight, MeasureSpec.EXACTLY));
            i++;
        }
    }

    @Override protected void onLayout(boolean changed, int l, int t, int r, int b) {
        arrange(r-l, true);
    }
}
