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
    private boolean haptics, waking;
    private final NoticeState state = new NoticeState();

    StandbyNotices(View standby, PhoneAudio audio) {
        this.audio = audio;
        card = standby.findViewById(R.id.noticeCard);
        name = standby.findViewById(R.id.noticeName);
        body = standby.findViewById(R.id.noticeBody);
        icon = standby.findViewById(R.id.noticeIcon);
        date = standby.findViewById(R.id.standbyDate);
        clock = standby.findViewById(R.id.standbyClock);
        brand = standby.findViewById(R.id.standbyBrand);
        card.setOnClickListener(v -> {
            state.dismiss();
            clear();
        });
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

    void start(CompanionClient connection, boolean feedback, WsClient live) {
        if (socket != null || connection.authHeader == null) return;
        haptics = feedback;
        waking = false;
        if (live != null && live.handoff(connection, this)) {
            socket = live;
            audio.listen(socket, true);
            return;
        }
        socket = new WsClient(connection.base, connection.token, connection.pin, this);
        audio.listen(socket, true);
        new Thread(socket, "ifruit-standby").start();
    }

    // Keep receiving alerts during the stow queue and initial status
    // request. Never show a card over the connecting or live phone.
    void waking() {
        waking = true;
        state.dismiss();
        clear();
    }

    boolean owns(WsClient owner) { return socket == owner; }

    WsClient take(CompanionClient connection, WsClient.Listener target) {
        WsClient live = socket;
        if (live == null) return null;
        if (!live.handoff(connection, target)) {
            stop();
            return null;
        }
        socket = null;
        return live;
    }

    void stop() {
        audio.stop(socket);
        if (socket != null) socket.stop();
        socket = null;
        state.dismiss();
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
            if (owner != socket) return;
            state.disconnected();
            clear();
        });
    }

    @Override public void onStatus(WsClient owner, CompanionClient.Status status) {
        status(owner, status, SystemClock.elapsedRealtime());
    }

    void status(WsClient owner, CompanionClient.Status status, long received) {
        card.post(() -> {
            if (owner != socket || waking || !owner.isOpen()) return;
            CompanionClient.Notice notice = status.notice;
            long now = SystemClock.elapsedRealtime();
            NoticeState.Change change = state.update(notice, received, now);
            if (change == NoticeState.Change.HIDE) {
                clear();
                return;
            }
            if (change != NoticeState.Change.KEEP) {
                name.setText(notice.name);
                body.setText(notice.body);
                icon.setImageResource(notice.call ? R.drawable.notice_call : R.drawable.notice_message);
                card.setVisibility(View.VISIBLE);
                if (change == NoticeState.Change.SHOW && haptics && card.isShown())
                    card.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
            }
            card.removeCallbacks(expire);
            card.postDelayed(expire, state.remaining(now));
        });
    }
}
