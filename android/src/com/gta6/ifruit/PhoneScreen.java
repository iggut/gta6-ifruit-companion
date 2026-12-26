package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.util.AttributeSet;
import android.view.View;

import java.util.Arrays;

/** Draw and hit-test the same aspect-fit rectangle, including after a fold or rotation. */
public final class PhoneScreen extends View {
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    // Ignore the thin highlight along the bezel in the game's texture.
    private static final int EDGE_INSET = 3;
    private final EdgeFill fill = new EdgeFill();
    private final int[] row = new int[512];
    private final Edge top = new Edge(), bottom = new Edge();
    private final RectF margin = new RectF();

    private final class Edge {
        private final int[] previous = new int[512];
        private final Bitmap image = Bitmap.createBitmap(EdgeFill.WIDTH, EdgeFill.HEIGHT, Bitmap.Config.ARGB_8888);

        void draw(Canvas canvas, int y) {
            frame.getPixels(row, 0, row.length, 0, y, row.length, 1);
            if (!Arrays.equals(row, previous)) {
                image.setPixels(fill.render(row), 0, EdgeFill.WIDTH, 0, 0, EdgeFill.WIDTH, EdgeFill.HEIGHT);
                System.arraycopy(row, 0, previous, 0, row.length);
            }
            canvas.drawBitmap(image, null, margin, paint);
        }
    }
    private final RectF bounds = new RectF();
    private Bitmap frame;
    private Runnable afterDraw;

    public PhoneScreen(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    void setFrame(Bitmap bitmap, Runnable onDrawn) {
        frame = bitmap;
        afterDraw = onDrawn;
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
    float frameHeight() { return bounds.height(); }

    @Override protected void onDraw(Canvas canvas) {
        if (frame == null) return;
        if (bounds.top > 0 && frame.getWidth() == row.length && frame.getHeight() == 1024) {
            margin.set(0, 0, getWidth(), bounds.top);
            canvas.save();
            canvas.translate(0, bounds.top);
            canvas.scale(1, -1);
            top.draw(canvas, EDGE_INSET);
            canvas.restore();
            canvas.save();
            canvas.translate(0, bounds.bottom);
            bottom.draw(canvas, frame.getHeight() - 1 - EDGE_INSET);
            canvas.restore();
        }
        canvas.drawBitmap(frame, null, bounds, paint);
        if (afterDraw != null) {
            post(afterDraw);
            afterDraw = null;
        }
    }
}
