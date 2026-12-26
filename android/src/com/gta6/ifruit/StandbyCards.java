package com.gta6.ifruit;

import android.content.Context;
import android.util.AttributeSet;
import android.view.View;
import android.widget.FrameLayout;

/** Keep the call buttons stationary when a text arrives, changes or expires. */
public final class StandbyCards extends FrameLayout {
    public StandbyCards(Context context, AttributeSet attrs) {
        super(context, attrs);
    }

    @Override protected void onLayout(boolean changed, int left, int top, int right, int bottom) {
        super.onLayout(changed, left, top, right, bottom);
        View notice = findViewById(R.id.noticeCard);
        View call = findViewById(R.id.callCard);
        if (notice.getVisibility() == GONE || call.getVisibility() != VISIBLE) return;

        int gap = Math.round(12 * getResources().getDisplayMetrics().density);
        int y = call.getBottom() + gap;
        // An invisible card still measures on rotation and font changes.
        // Only its original owner can dismiss or expire it (GONE).
        if (y + notice.getHeight() + gap > getHeight()) {
            notice.setVisibility(INVISIBLE);
        } else {
            notice.offsetTopAndBottom(y - notice.getTop());
            notice.setVisibility(VISIBLE);
        }
    }
}
