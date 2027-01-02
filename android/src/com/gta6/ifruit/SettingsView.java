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
    private final Runnable stopHinge = () -> motion.watchHinge(false);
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
            boolean widthClassChanged = nextWide != wide && primary != null && isShown();
            wide = nextWide;
            shortLandscape = nextShortLandscape;
            densityDpi = configuration.densityDpi;
            updateLayout();
            if (widthClassChanged && FruitMotion.enabled()) {
                float d = getResources().getDisplayMetrics().density;
                secondary.animate().cancel();
                primary.animate().cancel();
                secondary.setAlpha(0f);
                secondary.setTranslationX((nextWide ? 28f : -14f) * d);
                primary.setAlpha(0.82f);
                secondary.animate().alpha(1f).translationX(0f).setDuration(300)
                        .setInterpolator(FruitMotion.FLUID_OUT)
                        .withEndAction(() -> {
                            secondary.setAlpha(1f);
                            secondary.setTranslationX(0f);
                        }).start();
                primary.animate().alpha(1f).setDuration(220)
                        .setInterpolator(FruitMotion.FLUID_OUT)
                        .withEndAction(() -> primary.setAlpha(1f)).start();
            }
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
        removeCallbacks(stopHinge);
        motion.watchHinge(visibility == VISIBLE && getWindowVisibility() == VISIBLE);
        if (visibility != VISIBLE) motion.cancel();
    }

    @Override protected void onWindowVisibilityChanged(int visibility) {
        super.onWindowVisibilityChanged(visibility);
        if (motion == null) return;
        removeCallbacks(stopHinge);
        if (visibility == VISIBLE && isShown()) {
            motion.watchHinge(true);
        } else {
            // The old display can lose its window before Android delivers the closing angle.
            postDelayed(stopHinge, 750);
        }
    }

    @Override protected void onDetachedFromWindow() {
        removeCallbacks(stopHinge);
        motion.watchHinge(false);
        motion.cancel();
        super.onDetachedFromWindow();
    }
}
