package com.gta6.ifruit;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.util.AttributeSet;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.animation.PathInterpolator;
import android.widget.FrameLayout;

/** A reversible wake gesture. A tap or accessibility click uses the same guarded wake path. */
public final class StandbySlider extends FrameLayout {
    private final Paint ink = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final int slop;
    private float startX, startY, progress;
    private boolean sliding, cancelled;
    private ValueAnimator reset;

    public StandbySlider(Context context, AttributeSet attrs) {
        super(context, attrs);
        slop = ViewConfiguration.get(context).getScaledTouchSlop();
        setLayoutDirection(LAYOUT_DIRECTION_LTR);
    }

    private void setProgress(float value) {
        progress = Math.min(1, Math.max(0, value));
        View label = getChildAt(0);
        label.setAlpha(Math.max(0, 1 - progress * 2.4f));
        label.setTranslationX(progress * getWidth() * .25f);
        invalidate();
    }

    private void rest() {
        if (reset != null) reset.cancel();
        if (progress == 0) return;
        reset = ValueAnimator.ofFloat(progress, 0);
        reset.setInterpolator(new PathInterpolator(.2f, 1, .3f, 1));
        reset.setDuration(310);
        reset.addUpdateListener(a -> setProgress((float) a.getAnimatedValue()));
        reset.start();
    }

    @Override protected void onVisibilityChanged(View changed, int visibility) {
        super.onVisibilityChanged(changed, visibility);
        if (visibility != VISIBLE && getChildCount() != 0) {
            cancelled = true;
            if (reset != null) reset.cancel();
            setProgress(0);
        }
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        float dx = e.getX()-startX, dy = e.getY()-startY;
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                if (!isEnabled()) return false;
                if (reset != null) reset.cancel();
                startX = e.getX();
                startY = e.getY();
                cancelled = sliding = false;
                setProgress(0);
                setPressed(true);
                return true;
            case MotionEvent.ACTION_POINTER_DOWN:
            case MotionEvent.ACTION_CANCEL:
                cancelled = true;
                setPressed(false);
                rest();
                return true;
            case MotionEvent.ACTION_MOVE:
                if (cancelled) return true;
                if (Math.max(Math.abs(dx), Math.abs(dy)) > slop) sliding = true;
                if (Math.abs(dy) > getHeight() || (sliding && Math.abs(dy) > Math.abs(dx) && progress == 0)) {
                    cancelled = true;
                    setPressed(false);
                    rest();
                } else if (sliding) {
                    setProgress(dx / Math.max(1, getWidth()-getHeight()));
                }
                return true;
            case MotionEvent.ACTION_UP:
                setPressed(false);
                boolean tap = !sliding && Math.hypot(dx, dy) <= slop;
                if (!cancelled && (tap || (progress >= .78f && dx > 0 && Math.abs(dy) < getHeight()))) {
                    if (sliding) setProgress(1);
                    performClick();
                }
                rest();
                return true;
            default:
                return true;
        }
    }

    @Override public boolean performClick() { return super.performClick(); }

    @Override protected void dispatchDraw(Canvas canvas) {
        super.dispatchDraw(canvas);
        float h = getHeight(), x = h/2 + (getWidth()-h)*progress, y = h/2;
        ink.setStyle(Paint.Style.FILL);
        ink.setColor(0x2732dfaa);
        canvas.drawRoundRect(0,0,x+y,h,y,y,ink);
        ink.setColor(0xfffafbff);
        canvas.drawCircle(x,y,h*(isPressed() ? .365f : .395f),ink);
        canvas.save();
        canvas.translate(x, y);
        canvas.scale(h/60f,h/60f);
        ink.setColor(0xff192039);
        ink.setStyle(Paint.Style.STROKE);
        ink.setStrokeWidth(2.3f);
        ink.setStrokeCap(Paint.Cap.ROUND);
        ink.setStrokeJoin(Paint.Join.ROUND);
        canvas.drawRoundRect(-8,-2,8,10,3,3,ink);
        path.reset();
        path.moveTo(-5,-2);
        path.lineTo(-5,-6);
        path.cubicTo(-5,-13,5,-13,5,-6);
        path.lineTo(5,-2 - 4*progress);
        canvas.drawPath(path,ink);
        canvas.drawPoint(0,4,ink);
        canvas.restore();
        for (int i = 0; i < 2; i++) {
            float end = getWidth() - h*(.46f-i*.12f);
            ink.setColor(0xffffffff);
            ink.setAlpha(Math.round((i==0 ? 112 : 216) * Math.max(0,1-1.6f*progress)));
            ink.setStrokeWidth(h*.035f);
            path.reset();
            path.moveTo(end-h*.075f,y-h*.095f);
            path.lineTo(end+h*.02f,y);
            path.lineTo(end-h*.075f,y+h*.095f);
            canvas.drawPath(path,ink);
        }
    }
}
