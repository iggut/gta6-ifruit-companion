package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.util.AttributeSet;
import android.widget.Button;

/** A real Button retains keyboard activation, accessibility semantics and route guards. */
public final class CameraShutter extends Button {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Drawable shortcut;
    private boolean actionLabel;

    public CameraShutter(Context context, AttributeSet attrs) {
        super(context, attrs);
        shortcut = context.getDrawable(getId() == R.id.camRecord
                ? R.drawable.cam_quick_video : R.drawable.cam_quick_photo);
        paint.setTextAlign(Paint.Align.CENTER);
        paint.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
    }

    void showAction(boolean action) {
        if (actionLabel == action) return;
        actionLabel = action;
        invalidate();
    }

    @Override protected void onDraw(Canvas canvas) {
        float x = getWidth() / 2f, y = getHeight() / 2f;
        float radius = Math.min(x, y);
        boolean video = getId() == R.id.camRecord;
        float stroke = radius * .08f;
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(stroke);
        paint.setColor(isFocused() ? 0xffffd64d : isEnabled() ? 0xffffffff : 0xffaaaaaa);
        float outer = radius * (isSelected() ? .94f : .86f);
        if (actionLabel) {
            // During copy/recovery the button is no longer a recording trigger.
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(isEnabled() ? 0xffffd64d : 0xffbbbbbb);
            paint.setTextSize(Math.min(radius * .44f, getTextSize() + stroke));
            String label = getText().toString();
            float width = paint.measureText(label);
            if (width > 1.96f * radius) paint.setTextSize(paint.getTextSize() * 1.96f * radius / width);
            canvas.drawText(label, x, y - (paint.ascent() + paint.descent()) / 2, paint);
            return;
        }
        if (!isSelected() && !isActivated()) {
            int w = shortcut.getIntrinsicWidth(), h = shortcut.getIntrinsicHeight();
            int l = (getWidth() - w) / 2, t = (getHeight() - h) / 2;
            shortcut.setBounds(l, t, l+w, t+h);
            shortcut.draw(canvas);
            return;
        }
        canvas.drawCircle(x, y, outer - stroke / 2, paint);
        paint.setStyle(Paint.Style.FILL);
        if (isActivated()) {
            paint.setColor(0xffff3126);
            canvas.drawCircle(x, y, outer - stroke * 1.05f, paint);
            paint.setColor(0xffffffff);
            float d = outer * .32f;
            canvas.drawRoundRect(x-d, y-d, x+d, y+d, d*.28f, d*.28f, paint);
        } else {
            if (video) paint.setColor(0xffff5149);
            canvas.drawCircle(x, y, outer - stroke * 2f, paint);
        }
    }
}
