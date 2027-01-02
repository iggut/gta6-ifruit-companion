package com.gta6.ifruit;

import android.animation.ValueAnimator;
import android.view.View;
import android.view.ViewTreeObserver;
import android.view.animation.PathInterpolator;

final class SettingsFoldMotion implements ViewTreeObserver.OnPreDrawListener {
    private static final PathInterpolator SETTLE = new PathInterpolator(.22f, .76f, .24f, 1f);

    private final View settings, artwork, primary, secondary;
    private boolean opening;
    private ViewTreeObserver pending;

    SettingsFoldMotion(View settings) {
        this.settings = settings;
        artwork = settings.findViewById(R.id.settingsArtwork);
        primary = settings.findViewById(R.id.settingsPrimary);
        secondary = settings.findViewById(R.id.settingsSecondary);
    }

    void play(boolean opening) {
        cancel();
        if (!settings.isShown() || settings.getWidth() == 0 || !ValueAnimator.areAnimatorsEnabled()) return;
        this.opening = opening;
        pending = settings.getViewTreeObserver();
        pending.addOnPreDrawListener(this);
    }

    @Override public boolean onPreDraw() {
        clearPending();
        if (!settings.isShown()) return true;
        boolean rtl = settings.getLayoutDirection() == View.LAYOUT_DIRECTION_RTL;
        float direction = rtl ? -1f : 1f;
        float density = settings.getResources().getDisplayMetrics().density;

        // The live views keep their focus and scroll position while the new pane settles.
        artwork.setPivotX(rtl ? artwork.getWidth() : 0);
        artwork.setScaleX(opening ? .88f : 1.08f);
        artwork.setAlpha(.9f);
        artwork.animate().scaleX(1f).alpha(1f)
                .setStartDelay(0).setDuration(opening ? 300 : 240).setInterpolator(SETTLE).start();

        if (opening) {
            secondary.setPivotX(rtl ? secondary.getWidth() : 0);
            secondary.setCameraDistance(secondary.getWidth() * 8f);
            secondary.setRotationY(direction * 32f);
            secondary.setTranslationX(-direction * 8f * density);
            secondary.setAlpha(.52f);
            secondary.animate().rotationY(0f).translationX(0f).alpha(1f)
                    .setStartDelay(24).setDuration(330).setInterpolator(SETTLE).start();
        } else {
            primary.setTranslationX(direction * 10f * density);
            primary.setAlpha(.88f);
            primary.animate().translationX(0f).alpha(1f)
                    .setStartDelay(0).setDuration(260).setInterpolator(SETTLE).start();
        }
        return true;
    }

    void cancel() {
        clearPending();
        artwork.animate().cancel();
        artwork.setScaleX(1f);
        artwork.setAlpha(1f);
        primary.animate().cancel();
        primary.setTranslationX(0f);
        primary.setAlpha(1f);
        secondary.animate().cancel();
        secondary.setRotationY(0f);
        secondary.setTranslationX(0f);
        secondary.setAlpha(1f);
    }

    private void clearPending() {
        if (pending != null && pending.isAlive()) pending.removeOnPreDrawListener(this);
        pending = null;
    }
}
