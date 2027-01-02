package com.gta6.ifruit;

import android.content.Context;
import android.util.AttributeSet;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Position the controls around the square, leaving the picture free for aiming. */
public final class CameraBar extends FrameLayout {
    private static final int[] TOOLS = {R.id.camExit, R.id.camLight, R.id.camGyro,
            R.id.camGuide, R.id.camGyroGear};
    private final PhoneViewport frame = new PhoneViewport();
    private boolean video, wide, clean, silent;
    private float dp;
    private View photoMode, videoMode;
    private CameraShutter photo, record;
    private LinearLayout zoom;
    private TextView timer, ratio;

    public CameraBar(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    @Override protected void onFinishInflate() {
        super.onFinishInflate();
        photo = findViewById(R.id.camPhoto);
        record = findViewById(R.id.camRecord);
        zoom = findViewById(R.id.camZoom);
        timer = findViewById(R.id.camTimer);
        ratio = findViewById(R.id.camRatio);
        photoMode = findViewById(R.id.camModePhoto);
        videoMode = findViewById(R.id.camModeVideo);
        photoMode.setOnClickListener(v -> useVideo(false));
        videoMode.setOnClickListener(v -> useVideo(true));
        useVideo(false);
        for (int i = 0; i < getChildCount(); i++) {
            View v = getChildAt(i);
            if (v instanceof ImageButton) v.setTooltipText(v.getContentDescription());
        }
    }

    private void useVideo(boolean enable) {
        // Keep both direct shortcuts, even while recording. Don't move a held shutter.
        if (photo.isPressed() || record.isPressed()) return;
        if (video != enable) {
            HapticPlayer.feedback(this, HapticFeedbackConstants.CLOCK_TICK);
            for (View v : new View[]{photo, record}) {
                v.setAlpha(.4f);
                v.animate().alpha(1f).setDuration(175).start();
            }
        }
        video = enable;
        photoMode.setSelected(!video);
        videoMode.setSelected(video);
        photo.setSelected(!video);
        record.setSelected(video);
        showFormat();
        requestLayout();
    }

    private void showFormat() {
        if (silent == (video || timer.length() > 0)) return;
        silent = video || timer.length() > 0;
        ratio.setCompoundDrawablesRelativeWithIntrinsicBounds(0, 0, silent ? R.drawable.cam_muted : 0, 0);
        ratio.setContentDescription(silent ? "Local photo settings, silent video" : "Local photo settings");
        ratio.setPaddingRelative(0, 0, silent ? Math.round(6 * getResources().getDisplayMetrics().density) : 0, 0);
    }

    void recording(String clock, boolean busy, boolean actionLabel) {
        if (!clock.contentEquals(timer.getText())) {
            timer.setText(clock);
            showFormat();
        }
        timer.setAlpha(clock.isEmpty() ? 0f : 1f);
        photoMode.setEnabled(!busy);
        videoMode.setEnabled(!busy);
        record.showAction(actionLabel);
    }

    void clean(boolean hide) {
        clean = hide;
        for (int i = 0; i < getChildCount(); i++) {
            View v = getChildAt(i);
            if (v.getId() != R.id.camNotices) v.setVisibility(hide ? INVISIBLE : VISIBLE);
        }
        requestLayout();
    }

    // The long axis runs from the tools to the shutter, down or to the right.
    private void place(int id, float across, float along, float width, float height) {
        placeAt(id, wide ? along : across, wide ? across : along, width, height);
    }

    private void placeAt(int id, float x, float y, float width, float height) {
        LayoutParams p = (LayoutParams) findViewById(id).getLayoutParams();
        p.width = Math.round(width * dp);
        p.height = Math.round(height * dp);
        p.leftMargin = Math.round(x - p.width / 2f);
        p.topMargin = Math.round(y - p.height / 2f);
        p.gravity = Gravity.TOP | Gravity.LEFT;
    }

    @Override protected void onMeasure(int widthSpec, int heightSpec) {
        int w = MeasureSpec.getSize(widthSpec), h = MeasureSpec.getSize(heightSpec);
        float density = getResources().getDisplayMetrics().density;
        frame.measure(w, h, 512, 1024, false, true, clean ? 0f : density);
        wide = w > h;
        int length = Math.max(w, h), span = Math.min(w, h);
        dp = Math.min(density, Math.min(length / 400f, span / 258f));
        float center = span / 2f;
        float reach = Math.min(149 * dp, center - 36 * dp);
        int lead = wide ? frame.left() : frame.top();
        int end = wide ? frame.right : frame.bottom;
        for (int i = 0; i < TOOLS.length; i++) {
            place(TOOLS[i], center + (i-2)*reach/2, lead*.5f, 48, 48);
        }
        // Readouts stay upright, including after a quarter turn.
        float x = (frame.left() + frame.right) / 2f;
        float y = frame.top() + 24*dp;
        float offset = Math.max(0f, frame.longEdge() / 2f - 12*dp);
        float ratioWidth = silent ? 61 : 42;
        placeAt(R.id.camRatio, x-offset+ratioWidth*dp/2, y, ratioWidth, 44);
        placeAt(R.id.camProfile, x+offset-55*dp, y, 110, 24);
        placeAt(R.id.camTimer, x, offset < 151*dp ? y+31*dp : y, 68, 24);

        int depth = length - end;
        float options = end + Math.max(28*dp, .16f * depth);
        float modes = end + .426f * depth;
        float shutter = end + .754f * depth;
        zoom.setOrientation(wide ? LinearLayout.VERTICAL : LinearLayout.HORIZONTAL);
        place(R.id.camZoom, center, options, wide ? 48 : 132, wide ? 132 : 48);
        place(R.id.camReview, center-reach, options, 52, 52);
        place(video ? R.id.camPhoto : R.id.camRecord, center+reach, options, 54, 54);
        place(R.id.camModeVideo, center-40*dp, modes, wide ? 56 : 79, 48);
        place(R.id.camModePhoto, center+40*dp, modes, wide ? 56 : 79, 48);
        place(R.id.camGallery, center-reach, shutter, 54, 54);
        float diameter = Math.min(88, .38f * depth / dp);
        place(video ? R.id.camRecord : R.id.camPhoto, center, shutter, diameter, diameter);
        place(R.id.camSelfie, center+reach, shutter, 54, 54);

        LayoutParams notices = (LayoutParams) findViewById(R.id.camNotices).getLayoutParams();
        notices.width = Math.max(0, Math.min(Math.round(380 * dp),
                (wide ? end : w) - Math.round(16 * dp)));
        notices.leftMargin = Math.max(0, Math.round(x - notices.width/2f));
        notices.bottomMargin = Math.round(h - frame.bottom + 8*dp);
        notices.gravity = Gravity.BOTTOM | Gravity.LEFT;
        super.onMeasure(widthSpec, heightSpec);
    }
}
