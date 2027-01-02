package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.BitmapDrawable;
import android.util.AttributeSet;
import android.view.View;

/** Local wallpaper for pairing and sleep only. The live view always uses the game's pixels. */
public final class Wallpaper extends View {
    private final Paint scrim = new Paint();
    private final Paint bitmapPaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final RectF bounds = new RectF();
    private final Bitmap coastal;
    static final float DEFAULT_VERTICAL_ANCHOR = .7f;

    private Bitmap photo;
    private float defaultVerticalAnchor = DEFAULT_VERTICAL_ANCHOR;

    public Wallpaper(Context context, AttributeSet attrs) {
        super(context, attrs);
        coastal = ((BitmapDrawable)context.getDrawable(R.drawable.vice_twilight)).getBitmap();
    }

    public void setPhoto(Bitmap bitmap) {
        photo = bitmap;
        resize();
        invalidate();
    }

    void setDefaultVerticalAnchor(float anchor) {
        if (defaultVerticalAnchor == anchor) return;
        defaultVerticalAnchor = anchor;
        resize();
        invalidate();
    }

    @Override protected void onSizeChanged(int w, int h, int oldW, int oldH) {
        resize();
    }

    private void resize() {
        int w = getWidth(), h = getHeight();
        if (w == 0 || h == 0) return;
        if (photo != null && photo.isRecycled()) photo = null;
        Bitmap image = photo == null ? coastal : photo;
        float scale = Math.max(w/(float)image.getWidth(), h/(float)image.getHeight());
        float dw = image.getWidth()*scale, dh = image.getHeight()*scale;
        // Keep the skyline in view on a wide display and preserve the user's own crop.
        float left = (w-dw)*.5f, top = (h-dh)*(photo == null ? defaultVerticalAnchor : .5f);
        bounds.set(left,top,left+dw,top+dh);
        int[] tones = photo == null
                ? new int[]{0x22050925, 0x0004091a, 0x0004091a, 0x9a050919}
                : new int[]{0x82070914, 0x55070711, 0x33070711, 0xbe070711};
        scrim.setShader(new LinearGradient(0,0,0,h,tones,new float[]{0,.35f,.64f,1},Shader.TileMode.CLAMP));
    }

    @Override protected void onDraw(Canvas canvas) {
        if (photo != null && photo.isRecycled()) resize();
        canvas.drawBitmap(photo == null ? coastal : photo, null, bounds, bitmapPaint);
        canvas.drawPaint(scrim);
    }
}
