package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.RectF;
import android.os.SystemClock;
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
    final PhotoControls photo = new PhotoControls(this);
    void meter(float x, float y) { if (camera && viewport.cameraCrop) photo.meter(frame, bounds, x, y); }
    void editPhoto() { if (camera && viewport.cameraCrop) photo.edit(frame, square); }
    private final CameraGuides guides = new CameraGuides(getResources().getDisplayMetrics().density);
    private final Rect square = new Rect(0, 0, 512, 512);
    private final RectF bounds = new RectF(), finder = new RectF();
    private boolean camera, cleanCamera;
    private final PhoneViewport viewport = new PhoneViewport();
    private boolean landscape;
    private long fittedAt = Long.MAX_VALUE;
    private Bitmap frame;
    private Runnable afterDraw, onFrameRectChanged;

    public PhoneScreen(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    void setOnFrameRectChanged(Runnable listener) {
        onFrameRectChanged = listener;
    }

    void frameRect(RectF out) {
        if (frame == null || bounds.isEmpty()) {
            out.setEmpty();
            return;
        }
        if (viewport.turned) {
            // Rotate bounds from the unrotated viewport into PhoneScreen coords.
            float h = getHeight();
            out.set(bounds.top, h - bounds.right, bounds.bottom, h - bounds.left);
        } else {
            out.set(bounds);
        }
    }

    void setFrame(Bitmap bitmap, Runnable onDrawn) {
        frame = bitmap;
        if (bitmap == null) landscape = false;
        afterDraw = onDrawn;
        measureFrame();
        invalidate();
    }

    void cameraView(boolean active, int grid, boolean clean) {
        boolean update = guides.change(grid);
        if (camera == active && cleanCamera == clean && !update) return;
        if (!active) photo.reset();
        camera = active;
        cleanCamera = clean;
        measureFrame();
        invalidate();
    }

    void setLandscape(boolean widePage) {
        if (landscape == widePage) return;
        landscape = widePage;
        measureFrame();
        invalidate();
    }

    @Override protected void onSizeChanged(int w, int h, int oldW, int oldH) {
        measureFrame();
    }

    private void measureFrame() {
        if (frame == null) {
            bounds.setEmpty();
            fittedAt = Long.MAX_VALUE;
            return;
        }
        boolean wasTurned = viewport.turned;
        viewport.measure(getWidth(), getHeight(), frame.getWidth(), frame.getHeight(), landscape, camera,
                cleanCamera ? 0f : getResources().getDisplayMetrics().density);
        int x = viewport.insetX, y = viewport.insetY;
        if (wasTurned != viewport.turned || bounds.left != x || bounds.top != y
                || bounds.right != viewport.right || bounds.bottom != viewport.bottom) {
            // A late status can rotate a static image that has already been
            // presented. Ignore contacts started before the new layout draws.
            fittedAt = Long.MAX_VALUE;
            bounds.set(x, y, viewport.right, viewport.bottom);
            if (onFrameRectChanged != null) onFrameRectChanged.run();
        }
    }

    boolean turned() { return frame != null && viewport.turned; }
    boolean acceptsContact(long downTime) { return downTime > fittedAt; }
    boolean contains(float x, float y) { return frame != null && viewport.contains(x, y); }
    float screenX(float x, float y) { return viewport.screenX(x, y); }
    float screenY(float x, float y) { return viewport.screenY(x, y); }
    float leftEdge() { return viewport.left(); }
    int topEdge() { return viewport.top(); }
    float gestureSpan() { return viewport.longEdge(); }

    @Override protected void onDraw(Canvas canvas) {
        if (frame == null) return;
        if (viewport.cameraCrop) canvas.drawColor(0xff050505);
        if (viewport.turned) {
            canvas.save();
            canvas.translate(0, getHeight());
            canvas.rotate(-90);
        }
        if (!viewport.cameraCrop && bounds.top > 0 && frame.getWidth() == row.length && frame.getHeight() == 1024) {
            margin.set(0, 0, viewport.width, bounds.top);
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
        if (viewport.cameraCrop) photo.frame(canvas, frame, square, bounds, paint);
        else canvas.drawBitmap(frame, null, bounds, paint);
        finder.set(bounds);
        if (!viewport.cameraCrop && frame.getWidth() == 512 && frame.getHeight() == 1024)
            finder.bottom = bounds.centerY();
        guides.draw(canvas, finder);
        if (viewport.cameraCrop && !cleanCamera) photo.overlay(canvas, finder);
        if (viewport.turned) canvas.restore();
        if (fittedAt == Long.MAX_VALUE) fittedAt = SystemClock.uptimeMillis();
        if (afterDraw != null) {
            post(afterDraw);
            afterDraw = null;
        }
    }
}
