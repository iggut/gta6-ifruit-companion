package com.gta6.ifruit;

import android.content.Context;
import android.content.res.Configuration;
import android.util.AttributeSet;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.ScrollView;

public final class SettingsView extends ScrollView {
    private View form, primary, secondary;
    private Wallpaper artwork;
    private LinearLayout columns;
    private SettingsFoldMotion motion;
    private boolean wide, shortLandscape;
    private int densityDpi;

    public SettingsView(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    @Override protected void onFinishInflate() {
        super.onFinishInflate();
        form = findViewById(R.id.form);
        artwork = findViewById(R.id.settingsArtwork);
        columns = findViewById(R.id.settingsColumns);
        primary = findViewById(R.id.settingsPrimary);
        secondary = findViewById(R.id.settingsSecondary);
        motion = new SettingsFoldMotion(this);
    }

    @Override protected void onMeasure(int widthMeasureSpec, int heightMeasureSpec) {
        Configuration configuration = getResources().getConfiguration();
        // Use the actual app viewport, including rotation and split-screen resizing.
        boolean nextWide = MeasureSpec.getSize(widthMeasureSpec)
                >= 600 * getResources().getDisplayMetrics().density;
        boolean nextShortLandscape = configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
                && configuration.screenHeightDp < 480;
        if (nextWide != wide || nextShortLandscape != shortLandscape
                || configuration.densityDpi != densityDpi) {
            wide = nextWide;
            shortLandscape = nextShortLandscape;
            densityDpi = configuration.densityDpi;
            updateLayout();
        }
        super.onMeasure(widthMeasureSpec, heightMeasureSpec);
    }

    private void updateLayout() {
        columns.setOrientation(wide ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        int width = wide ? 0 : ViewGroup.LayoutParams.MATCH_PARENT;
        float weight = wide ? 1f : 0f;
        primary.setLayoutParams(new LinearLayout.LayoutParams(width, ViewGroup.LayoutParams.WRAP_CONTENT, weight));
        LinearLayout.LayoutParams secondaryParams = new LinearLayout.LayoutParams(
                width, ViewGroup.LayoutParams.WRAP_CONTENT, weight);
        secondaryParams.setMarginStart(wide ? pixels(R.dimen.settingsColumnGap) : 0);
        secondary.setLayoutParams(secondaryParams);

        int headerHeight = shortLandscape ? R.dimen.settingsArtworkLandscapeHeight
                : wide ? R.dimen.settingsArtworkTabletHeight : R.dimen.settingsArtworkPhoneHeight;
        ViewGroup.LayoutParams artworkParams = artwork.getLayoutParams();
        artworkParams.height = pixels(headerHeight);
        artwork.setLayoutParams(artworkParams);
        float wideAnchor = shortLandscape ? .63f : .655f;
        artwork.setDefaultVerticalAnchor(wide ? wideAnchor : Wallpaper.DEFAULT_VERTICAL_ANCHOR);

        int paddingTop = shortLandscape ? R.dimen.settingsLandscapeTopPadding : R.dimen.settingsTopPadding;
        form.setPaddingRelative(form.getPaddingStart(), pixels(paddingTop),
                form.getPaddingEnd(), form.getPaddingBottom());
    }

    private int pixels(int dimension) {
        return getResources().getDimensionPixelSize(dimension);
    }

    @Override protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        super.onSizeChanged(w, h, oldw, oldh);
        motion.onViewportChanged();
    }

    @Override protected void onVisibilityChanged(View changedView, int visibility) {
        super.onVisibilityChanged(changedView, visibility);
        if (changedView != this || motion == null) return;
        motion.watchHinge(visibility == VISIBLE && hasWindowFocus());
        if (visibility != VISIBLE) motion.cancel();
    }

    @Override public void onWindowFocusChanged(boolean hasWindowFocus) {
        super.onWindowFocusChanged(hasWindowFocus);
        motion.watchHinge(hasWindowFocus && isShown());
    }

    @Override protected void onDetachedFromWindow() {
        motion.watchHinge(false);
        motion.cancel();
        super.onDetachedFromWindow();
    }
}
