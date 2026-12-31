package com.gta6.ifruit;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;

/** Draw only on the display canvas. A recording or saved frame still uses the original bitmap. */
final class CameraGuides {
    static final String[] LABELS = {"None", "Rule of thirds", "Center cross", "Golden ratio"};
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float width;
    private int index;

    CameraGuides(float density) {
        width = Math.max(1f, density * .6f);
    }

    boolean change(int value) {
        if (value == index) return false;
        index = value;
        return true;
    }

    void draw(Canvas canvas, RectF bounds) {
        if (index <= 0 || index >= LABELS.length) return;
        for (int pass = 0; pass < 2; pass++) {
            // A darker keyline keeps the guides visible across both sky and shadows.
            paint.setColor(pass == 0 ? 0x65000000 : 0xbfffffff);
            paint.setStrokeWidth(pass == 0 ? width * 2.4f : width);
            if (index == 2) {
                float radius = Math.min(bounds.width(), bounds.height()) / 20f;
                float x = bounds.centerX(), y = bounds.centerY();
                canvas.drawLine(x-radius, y, x+radius, y, paint);
                canvas.drawLine(x, y-radius, x, y+radius, paint);
            } else {
                float inset = index == 1 ? 1f / 3f : .381966f;
                float dx = bounds.width() * inset, dy = bounds.height() * inset;
                canvas.drawLine(bounds.left + dx, bounds.top, bounds.left + dx, bounds.bottom, paint);
                canvas.drawLine(bounds.right - dx, bounds.top, bounds.right - dx, bounds.bottom, paint);
                canvas.drawLine(bounds.left, bounds.top + dy, bounds.right, bounds.top + dy, paint);
                canvas.drawLine(bounds.left, bounds.bottom - dy, bounds.right, bounds.bottom - dy, paint);
            }
        }
    }
}
