package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Shader;
import android.util.AttributeSet;
import android.view.View;

/** Local wallpaper for pairing and sleep only. The live view always uses the game's pixels. */
public final class Wallpaper extends View {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);

    public Wallpaper(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    @Override protected void onDraw(Canvas canvas) {
        float w = getWidth(), h = getHeight();
        boolean banner = w > h;
        int base = 0xff12111e;
        paint.setShader(new LinearGradient(0, 0, w, h * .58f,
                new int[]{0xff251c56, 0xff4430a0, 0xff286ab2, 0xff54c1ca},
                null, Shader.TileMode.CLAMP));
        canvas.drawPaint(paint);
        canvas.save();
        canvas.scale(w/420f, h/860f);
        int[] ribbons = {0xffffa55d, 0xffff627e, 0xffd34891, 0xff773abe, 0xff442387, 0xff211839};
        for (int i = 0; i < ribbons.length; i++) {
            Path path = new Path();
            path.moveTo(-1, 170+i*42);
            path.cubicTo(115, 582+i*38, 318, 210+i*54, 421, 490+i*55);
            path.lineTo(421, 861);
            path.lineTo(-1, 861);
            path.close();
            paint.setShader(new LinearGradient(60, 100, 170, 760,
                    ribbons[i], i == 5 ? base : ribbons[Math.min(5,i+1)], Shader.TileMode.CLAMP));
            canvas.drawPath(path, paint);
        }
        canvas.restore();
        paint.setShader(new LinearGradient(0, 0, 0, h,
                new int[]{0x30000019, 0x00000000, base},
                new float[]{0, banner ? .28f : .56f, 1}, Shader.TileMode.CLAMP));
        canvas.drawPaint(paint);
    }
}
