package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.RectF;
import android.util.AttributeSet;
import android.view.View;

/** Draw and hit-test the same aspect-fit rectangle, including after a fold or rotation. */
public final class PhoneScreen extends View {
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Rect src = new Rect();
    private final RectF extension = new RectF();
    private final RectF bounds = new RectF();
    private Bitmap frame;

    public PhoneScreen(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    void setFrame(Bitmap bitmap) {
        frame = bitmap;
        measureFrame();
        invalidate();
    }

    @Override protected void onSizeChanged(int w, int h, int oldW, int oldH) {
        measureFrame();
    }

    private void measureFrame() {
        if (frame == null) {
            bounds.setEmpty();
            return;
        }
        float scale = Math.min((float) getWidth()/frame.getWidth(), (float) getHeight()/frame.getHeight());
        float x = Math.round((getWidth() - frame.getWidth()*scale)/2);
        float y = Math.round((getHeight() - frame.getHeight()*scale)/2);
        bounds.set(x, y, getWidth()-x, getHeight()-y);
    }

    boolean contains(float x, float y) { return bounds.contains(x, y); }
    float screenX(float x) { return (x - bounds.left) * frame.getWidth()/bounds.width(); }
    float screenY(float y) { return (y - bounds.top) * frame.getHeight()/bounds.height(); }
    float leftEdge() { return bounds.left; }

    @Override protected void onDraw(Canvas canvas) {
        if (frame == null) return;
        // Continue the wallpaper above/below tall portrait screens without stretching
        // icons or clipping the clock. Side margins on tablets remain non-interactive.
        int w = frame.getWidth(), h = frame.getHeight();
        if (bounds.top > 0 && h == w * 2) {
            src.set(0, 0, w, 1);
            extension.set(0, 0, getWidth(), bounds.top);
            canvas.drawBitmap(frame, src, extension, paint);
            src.set(0, h-1, w, h);
            extension.set(0, bounds.bottom, getWidth(), getHeight());
            canvas.drawBitmap(frame, src, extension, paint);
        }
        canvas.drawBitmap(frame, null, bounds, paint);
    }
}
