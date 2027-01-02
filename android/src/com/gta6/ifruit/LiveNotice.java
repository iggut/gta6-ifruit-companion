package com.gta6.ifruit;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.DisplayCutout;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.WindowInsets;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Never draw over a game target or change the geometry of a held touch. */
final class LiveNotice {
    private final NoticeState state;
    private final PhoneScreen screen;
    private final View card, controls, sheet;
    private final LinearLayout text;
    private final TextView name, body, compact;
    private final Runnable expire = this::clear;
    private int shown;

    LiveNotice(View root, NoticeState state) {
        this.state = state;
        screen = root.findViewById(R.id.stream);
        controls = root.findViewById(R.id.controls);
        sheet = root.findViewById(R.id.sheet);
        card = root.findViewById(R.id.liveCard);
        text = root.findViewById(R.id.liveText);
        name = root.findViewById(R.id.liveName);
        body = root.findViewById(R.id.liveBody);
        compact = root.findViewById(R.id.liveCompact);
        sheet.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> position());
        ((View) screen.getParent()).addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> position());
    }

    void clear() {
        if (shown == 0) return;
        shown = 0;
        card.removeCallbacks(expire);
        card.animate().cancel();
        card.setAlpha(1f);
        card.setScaleX(1f);
        card.setScaleY(1f);
        card.setTranslationY(0f);
        card.setVisibility(View.GONE);
        compact.setVisibility(View.GONE);
        name.setText("");
        body.setText("");
        compact.setText("");
    }

    void update(CompanionClient.Status s, boolean feedback) {
        if (s == null || !s.liveMessage()) {
            clear();
            return;
        }
        long now = SystemClock.elapsedRealtime();
        NoticeState.Change change = state.update(s, now);
        if (!state.visible(s, now)) {
            clear();
            return;
        }
        boolean wasVisible = card.getVisibility() == View.VISIBLE;
        int prevShown = shown;
        if (shown != s.notice.id) {
            shown = s.notice.id;
            name.setText(s.notice.name);
            body.setText(s.notice.body);
            compact.setText(s.notice.name + " · " + s.notice.body);
        }
        position();
        if (card.getVisibility() == View.VISIBLE && (!wasVisible || prevShown != shown) && FruitMotion.enabled()) {
            boolean expanded = controls.getVisibility() == View.VISIBLE;
            card.animate().cancel();
            card.setTranslationY(dp(expanded ? 12 : -16));
            card.setScaleX(0.94f);
            card.setScaleY(0.94f);
            card.setAlpha(0f);
            card.animate().translationY(0f).scaleX(1f).scaleY(1f).alpha(1f)
                    .setDuration(270).setInterpolator(FruitMotion.SPRING_POP).start();
        }
        if (feedback && s.notice.vibrate && change == NoticeState.Change.SHOW
                && (card.isShown() || compact.isShown()))
            HapticPlayer.feedback(screen, HapticFeedbackConstants.CLOCK_TICK);
        card.removeCallbacks(expire);
        card.postDelayed(expire, state.remaining(now));
    }

    private int dp(int value) {
        return Math.round(value * screen.getResources().getDisplayMetrics().density);
    }

    // Physical coordinates are left to right even for RTL message content.
    private void columns(int sender, int gap) {
        int direction = gap > 0 ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL;
        if (text.getOrientation() != direction) text.setOrientation(direction);
        LinearLayout.LayoutParams from = (LinearLayout.LayoutParams) name.getLayoutParams();
        if (from.width != sender) {
            from.width = sender;
            name.setLayoutParams(from);
        }
        LinearLayout.LayoutParams message = (LinearLayout.LayoutParams) body.getLayoutParams();
        if (message.leftMargin != gap) {
            message.leftMargin = gap;
            body.setLayoutParams(message);
        }
    }

    void position() {
        if (shown == 0) return;
        WindowInsets insets = screen.getRootWindowInsets();
        DisplayCutout cutout = insets == null ? null : insets.getDisplayCutout();
        int top = cutout == null ? 0 : cutout.getSafeInsetTop();
        boolean expanded = controls.getVisibility() == View.VISIBLE;
        int paneLeft = expanded ? 0 : ((View) screen.getParent()).getLeft();
        int paneRight = expanded ? controls.getWidth() : paneLeft + screen.getWidth();
        int displayWidth = ((View) screen.getParent().getParent()).getWidth();
        int left = Math.max(paneLeft, cutout == null ? 0 : cutout.getSafeInsetLeft());
        int right = Math.min(paneRight, displayWidth - (cutout == null ? 0 : cutout.getSafeInsetRight()));
        // The sheet and all video targets stay fixed. With the sheet open
        // the dimmed area above it is available for a longer preview.
        int bottom = expanded ? sheet.getTop() - dp(6) : screen.topEdge();
        int first = Math.max(dp(30), name.getLineHeight() + body.getLineHeight() + dp(3));
        Rect middle = null;
        if (!expanded && bottom - top < first && bottom >= first && cutout != null) {
            // Fit sender and message on opposite sides of a central camera.
            // For an off-centre cutout, use the wider uninterrupted gap.
            Rect hole = cutout.getBoundingRectTop();
            if (!hole.isEmpty()) {
                if (hole.right > left && hole.left < right) {
                    int edge = Math.max(dp(6), (right - left - dp(420)) / 2);
                    if (hole.left - left - edge >= dp(132) && right - edge - hole.right >= dp(132))
                        middle = hole;
                    else if (hole.left - left >= right - hole.right) right = Math.min(right, hole.left);
                    else left = Math.max(left, hole.right);
                }
                top = 0;
            }
        }
        if (!expanded && bottom - top < first) {
            // A portrait frame on a wide display has space on its left.
            right = Math.min(right, paneLeft + (int) screen.leftEdge());
            bottom = screen.getHeight() / 2;
        }
        int width = Math.min(dp(420), right - left - dp(12));
        if (bottom - top < first || width < dp(155)) {
            card.setVisibility(View.GONE);
            compact.setVisibility(expanded ? View.GONE : View.VISIBLE);
            return;
        }
        compact.setVisibility(View.GONE);
        int x = left + (right - left - width) / 2;
        int rows, room;
        if (middle != null) {
            // Card padding, icon and gap consume 47dp. Leave another 6dp
            // between either text field and the edge of the camera.
            columns(middle.left - x - dp(53), middle.width() + dp(12));
            rows = Math.min(3, (bottom - dp(3)) / body.getLineHeight());
            room = bottom - Math.max(dp(26), rows * body.getLineHeight()) - dp(3);
        } else {
            columns(LinearLayout.LayoutParams.WRAP_CONTENT, 0);
            // Opening the controls is the way to read a clipped banner.
            // Let the sheet and the safe top inset bound the expanded text.
            int extra = (bottom - top - first) / body.getLineHeight();
            rows = 1 + (expanded ? extra : Math.min(1, extra));
            room = bottom - top - first - (rows - 1) * body.getLineHeight();
        }
        int pad = Math.min(dp(7), (room + dp(2)) / 2);
        if (pad != card.getPaddingTop())
            card.setPadding(dp(12), pad, dp(12), pad);
        if (body.getMaxLines() != rows) body.setMaxLines(rows);
        int y = expanded ? 0 : top + Math.min(dp(10), Math.max(0, room / 2 - pad));
        int margin = expanded ? screen.getHeight() - bottom : 0;
        FrameLayout.LayoutParams p = (FrameLayout.LayoutParams) card.getLayoutParams();
        if (p.width != width || p.leftMargin != x || p.topMargin != y || p.bottomMargin != margin) {
            p.gravity = Gravity.LEFT | (expanded ? Gravity.BOTTOM : Gravity.TOP);
            p.width = width;
            p.leftMargin = x;
            p.topMargin = y;
            p.bottomMargin = margin;
            card.setLayoutParams(p);
        }
        card.setVisibility(View.VISIBLE);
    }
}
