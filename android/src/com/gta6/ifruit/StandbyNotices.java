package com.gta6.ifruit;

import android.os.SystemClock;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ImageView;
import android.widget.TextView;

/** Foreground-only status subscription. No video session, command queue or game actions. */
final class StandbyNotices implements WsClient.Listener {
    private final View card, date, brand;
    private final TextView name, body, clock;
    private final ImageView icon;
    private final PhoneAudio audio;
    private final Runnable expire = this::clear;
    private WsClient socket;
    private boolean haptics;
    private int lastId;
    private long until;

    StandbyNotices(View standby, PhoneAudio audio) {
        this.audio = audio;
        card = standby.findViewById(R.id.noticeCard);
        name = standby.findViewById(R.id.noticeName);
        body = standby.findViewById(R.id.noticeBody);
        icon = standby.findViewById(R.id.noticeIcon);
        date = standby.findViewById(R.id.standbyDate);
        clock = standby.findViewById(R.id.standbyClock);
        brand = standby.findViewById(R.id.standbyBrand);
        card.setOnClickListener(v -> clear());
    }

    void resize() {
        android.content.res.Configuration config = card.getResources().getConfiguration();
        boolean compact = config.screenHeightDp < 475 * Math.max(1, config.fontScale);
        date.setVisibility(compact ? View.GONE : View.VISIBLE);
        brand.setVisibility(compact ? View.GONE : View.VISIBLE);
        clock.setTextSize(compact ? 44 : 82);
        body.setMaxLines(compact ? 1 : 2);
        float density = card.getResources().getDisplayMetrics().density;
        ViewGroup.LayoutParams params = card.getLayoutParams();
        params.width = config.screenWidthDp > 472 ? Math.round(420 * density)
                : ViewGroup.LayoutParams.MATCH_PARENT;
        card.setLayoutParams(params);
    }

    void start(CompanionClient connection, boolean feedback) {
        if (socket != null || connection.authHeader == null) return;
        haptics = feedback;
        socket = new WsClient(connection.base, connection.token, connection.pin, this);
        audio.listen(socket, true);
        new Thread(socket, "ifruit-standby").start();
    }

    void stop() {
        audio.stop(socket);
        if (socket != null) socket.stop();
        socket = null;
        clear();
    }

    @Override public void onSound(WsClient owner, PhoneSound sound) {
        audio.receive(owner, sound);
    }

    private void clear() {
        card.removeCallbacks(expire);
        card.setVisibility(View.GONE);
        name.setText("");
        body.setText("");
    }

    @Override public void onState(WsClient owner, boolean open) {
        if (!open) card.post(() -> {
            if (owner == socket) clear();
        });
    }

    @Override public void onStatus(WsClient owner, CompanionClient.Status status) {
        long received = SystemClock.elapsedRealtime();
        card.post(() -> {
            if (owner != socket) return;
            CompanionClient.Notice notice = status.notice;
            if (notice == null) {
                lastId = 0;
                clear();
                return;
            }
            long now = SystemClock.elapsedRealtime();
            boolean fresh = notice.id != lastId;
            // Repeated status snapshots must not replay feedback, revive a
            // dismissed alert or extend its life through a reconnect.
            if (!fresh && card.getVisibility() != View.VISIBLE) return;
            lastId = notice.id;
            long deadline = received + notice.remainingMs;
            until = fresh ? deadline : Math.min(deadline, until);
            if (until <= now) {
                clear();
                return;
            }
            if (fresh) {
                name.setText(notice.name);
                body.setText(notice.body);
                icon.setImageResource(notice.call ? R.drawable.notice_call : R.drawable.notice_message);
                card.setVisibility(View.VISIBLE);
                if (haptics && card.isShown())
                    card.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
            }
            card.removeCallbacks(expire);
            card.postDelayed(expire, until - now);
        });
    }
}
