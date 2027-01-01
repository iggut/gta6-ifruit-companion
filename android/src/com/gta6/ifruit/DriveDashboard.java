package com.gta6.ifruit;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Typeface;
import android.util.AttributeSet;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

import com.gta6.ifruit.Handset.Drive.Display;
import com.gta6.ifruit.Handset.Drive.Display.Symbol;

/** One accessible standby control. A wide window keeps the centre clear of instruments. */
public final class DriveDashboard extends LinearLayout {
    private static final int MINT = 0xff7bf4cf;
    private final LinearLayout left, right;
    private final TextView speed, units, heading, distance, detail;
    private final android.content.SharedPreferences prefs;
    private final Pointer pointer;
    private final View gutter;
    private boolean miles;
    private int lastMode = -1, lastDensity;
    private float lastFontScale;
    private Handset.Drive current;

    public DriveDashboard(Context context, AttributeSet attrs) {
        super(context, attrs);
        prefs = context.getSharedPreferences("ifruit", Context.MODE_PRIVATE);
        miles = prefs.getBoolean("drive_miles", false);
        setOnClickListener(v -> {
            miles = !miles;
            prefs.edit().putBoolean("drive_miles", miles).apply();
            render(current);
        });
        setFocusable(true);
        setGravity(Gravity.CENTER);
        setOrientation(HORIZONTAL);
        setLayoutDirection(LAYOUT_DIRECTION_LTR);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_YES);
        left = column();
        speed = label(left, 3, MINT);
        units = label(left, 1, 0xffdbd4f3);
        gutter = new View(context);
        gutter.setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        addView(gutter, new LayoutParams(0, 1));
        pointer = new Pointer(context);
        addView(pointer, new LayoutParams(0, LayoutParams.MATCH_PARENT));
        right = column();
        heading = label(right, 1, MINT);
        distance = label(right, 1.9f, 0xfffcfaff);
        detail = label(right, 1, 0xffdbd4f3);
    }

    private LinearLayout column() {
        LinearLayout box = new LinearLayout(getContext());
        box.setOrientation(VERTICAL);
        box.setGravity(Gravity.CENTER);
        box.setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        addView(box, new LayoutParams(0, LayoutParams.MATCH_PARENT));
        return box;
    }

    private TextView label(LinearLayout box, float weight, int color) {
        TextView text = new TextView(getContext());
        text.setGravity(Gravity.CENTER);
        text.setMaxLines(1);
        text.setIncludeFontPadding(false);
        text.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        text.setTextColor(color);
        box.addView(text, new LayoutParams(LayoutParams.MATCH_PARENT, 0, weight));
        return text;
    }

    private static void size(TextView text, int max) {
        android.util.DisplayMetrics metrics = text.getResources().getDisplayMetrics();
        int upper = Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, max, metrics));
        text.setAutoSizeTextTypeUniformWithConfiguration(Math.round(10 * metrics.density), upper,
                Math.max(1, Math.round(metrics.density)), TypedValue.COMPLEX_UNIT_PX);
    }

    @Override protected void onMeasure(int w, int h) {
        float density = getResources().getDisplayMetrics().density;
        android.content.res.Configuration cfg = getResources().getConfiguration();
        int width = Math.min(MeasureSpec.getSize(w), Math.round(760 * density));
        boolean split = width >= 540 * density;
        boolean shortWindow = cfg.screenHeightDp < 500;
        boolean tallLabels = !split && cfg.fontScale > 1.3f && cfg.screenHeightDp >= 390;
        int mode = (split ? 1 : 0) | (shortWindow ? 2 : 0) | (tallLabels ? 4 : 0);
        // Android can retain this activity while changing density and usable width.
        if (mode != lastMode || lastDensity != cfg.densityDpi || lastFontScale != cfg.fontScale) {
            lastMode = mode;
            lastDensity = cfg.densityDpi;
            lastFontScale = cfg.fontScale;
            ((LayoutParams) left.getLayoutParams()).weight = split ? 45 : 29;
            ((LayoutParams) gutter.getLayoutParams()).weight = split ? 9 : 1;
            ((LayoutParams) pointer.getLayoutParams()).weight = split ? 14 : 21;
            ((LayoutParams) right.getLayoutParams()).weight = split ? 32 : 49;
            // A single line can lose "remaining" at large font scales.
            detail.setMaxLines(tallLabels ? 2 : 1);
            ((LayoutParams) detail.getLayoutParams()).weight = tallLabels ? 1.8f : 1;
            size(speed, split ? 78 : 52);
            size(units, split ? 22 : 17);
            size(heading, split ? 24 : 19);
            size(distance, split ? 42 : 34);
            size(detail, split ? 18 : 15);
        }
        int height = resolveSize(Math.round((tallLabels ? 174 : shortWindow ? 98 : split ? 168 : 126) * density), h);
        int x = Math.round((split ? 17 : 9) * density);
        int y = Math.round((shortWindow ? 7 : split ? 18 : 12) * density);
        setPadding(x, y, x, y);
        super.onMeasure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY));
    }

    void refreshUnits() {
        miles = prefs.getBoolean("drive_miles", false);
        render(current);
    }

    boolean present() { return current != null; }

    boolean update(Handset.Drive reading) {
        boolean changed = present() != (reading != null);
        if (current == reading) return false;
        current = reading;
        if (reading != null) render(reading);
        else {
            setContentDescription(null);
            speed.setText("");
            units.setText("");
            heading.setText("");
            distance.setText("");
            detail.setText("");
            pointer.point(null, Double.NaN);
        }
        return changed;
    }

    private void render(Handset.Drive reading) {
        if (reading == null) return;
        Display d = new Display(reading, miles);
        if (!d.speed.contentEquals(speed.getText())) speed.setText(d.speed);
        if (!d.units.contentEquals(units.getText())) units.setText(d.units);
        if (!d.heading.contentEquals(heading.getText())) heading.setText(d.heading);
        if (!d.distance.contentEquals(distance.getText())) distance.setText(d.distance);
        if (!d.detail.contentEquals(detail.getText())) detail.setText(d.detail);
        pointer.point(d.symbol, d.bearing);
        String description = d.description + (miles ? ". Tap for kilometres" : ". Tap for miles");
        if (!description.equals(getContentDescription())) setContentDescription(description);
    }

    private static final class Pointer extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path = new Path();
        private Symbol symbol;
        private double angle = Double.NaN;

        Pointer(Context context) {
            super(context);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
            paint.setStrokeWidth(8);
            paint.setStrokeCap(Paint.Cap.ROUND);
            paint.setStrokeJoin(Paint.Join.ROUND);
        }

        void point(Symbol next, double degrees) {
            if (symbol == next && Double.compare(angle, degrees) == 0) return;
            symbol = next;
            angle = degrees;
            invalidate();
        }

        @Override protected void onDraw(Canvas canvas) {
            if (symbol == null) return;
            float scale = Math.min(getWidth(), getHeight()) / 100f;
            canvas.save();
            canvas.translate(getWidth() / 2f, getHeight() / 2f);
            canvas.scale(scale, scale);
            paint.setColor(0xff322e51);
            paint.setStyle(Paint.Style.FILL);
            canvas.drawCircle(0, 0, 46, paint);
            paint.setColor(MINT);
            paint.setStyle(Paint.Style.STROKE);
            path.rewind();
            switch (symbol) {
                case TURN:
                    if (angle < 0) canvas.scale(-1, 1);
                    path.moveTo(-15, 23);
                    path.lineTo(-15, 3);
                    path.quadTo(-15, -10, -2, -10);
                    path.lineTo(23, -10);
                    path.moveTo(10, -23);
                    path.lineTo(23, -10);
                    path.lineTo(10, 3);
                    break;
                case KEEP:
                    if (angle < 0) canvas.scale(-1, 1);
                    path.moveTo(-14, 23);
                    path.lineTo(-14, 11);
                    path.lineTo(18, -21);
                    path.moveTo(-1, -21);
                    path.lineTo(18, -21);
                    path.lineTo(18, -2);
                    break;
                case U_TURN:
                    path.moveTo(18, 22);
                    path.lineTo(18, -6);
                    path.cubicTo(18, -29, -15, -29, -15, -6);
                    path.lineTo(-15, 15);
                    path.moveTo(-27, 3);
                    path.lineTo(-15, 15);
                    path.lineTo(-3, 3);
                    break;
                case BEARING:
                    canvas.rotate((float) angle);
                    paint.setStyle(Paint.Style.FILL);
                    path.moveTo(0, -32);
                    path.lineTo(21, 23);
                    path.lineTo(0, 14);
                    path.lineTo(-21, 23);
                    path.close();
                    break;
                case ARRIVED:
                    path.moveTo(-21, 0);
                    path.lineTo(-6, 15);
                    path.lineTo(23, -15);
                    break;
                case ROUTE:
                    path.moveTo(-21, 22);
                    path.lineTo(-11, -23);
                    path.moveTo(21, 22);
                    path.lineTo(11, -23);
                    path.moveTo(0, -15);
                    path.lineTo(0, -10);
                    path.moveTo(0, 6);
                    path.lineTo(0, 16);
                    break;
                case PIN:
                    canvas.drawCircle(0, -9, 15, paint);
                    path.moveTo(0, 6);
                    path.lineTo(0, 23);
                    break;
            }
            canvas.drawPath(path, paint);
            canvas.restore();
        }
    }
}
