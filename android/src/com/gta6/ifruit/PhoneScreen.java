package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;
import android.util.AttributeSet;
import android.view.View;

/** Draw and hit-test the same aspect-fit rectangle, including after a fold or rotation. */
public final class PhoneScreen extends View {
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Drawable ribbons;
    private final RectF bounds = new RectF();
    private Bitmap frame;

    public PhoneScreen(Context context, AttributeSet attrs) {
        super(context, attrs);
        ribbons = context.getDrawable(R.drawable.stream_ribbons);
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
        // Reuse the same vector at both ends. Never sample or stretch edge pixels.
        if (bounds.top > 0 && frame.getHeight() == frame.getWidth() * 2) {
            ribbons.setBounds(0, 0, getWidth(), (int) bounds.top);
            ribbons.draw(canvas);
            canvas.save();
            canvas.translate(getWidth(), getHeight());
            canvas.scale(-1, -1);
            ribbons.draw(canvas);
            canvas.restore();
        }
        canvas.drawBitmap(frame, null, bounds, paint);
    }
}
