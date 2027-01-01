package com.gta6.ifruit;

import android.os.SystemClock;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ImageView;
import android.widget.TextView;
import java.util.concurrent.Executor;
import java.util.function.Consumer;
import java.util.function.Predicate;

/** Foreground-only alerts and scoped prompts. No video session or gameplay keys. */
final class StandbyNotices implements WsClient.Listener {
    private final DriveDashboard dashboard;
    private final GpsOverlay gps;
    final PhoneAlerts alerts;
    private final View card, date, brand, spacer, column;
    private final TextView name, body, clock;
    private final View actions, slider, route, pill;
    private int safeX, safeTop, safeBottom;
    private final ImageView icon;
    private final PhoneAudio audio;
    private final PromptControls prompts;
    private final Runnable expire = this::clear;
    private WsClient socket;
    private boolean haptics, waking, preview, previewIsCall;
    private final NoticeState state;
    private final ActivityIsland island;
    private final PhonePrompt.ReturnToVideo returnToVideo = new PhonePrompt.ReturnToVideo();
    private final PhoneSession.Follow follow = new PhoneSession.Follow();
    private boolean followEnabled, dashboardEnabled;
    private Runnable onPromptChanged;
    private final Runnable expireDrive = () -> dashboard(null);
    private PhoneSession.Origin returnOrigin;
    private final Consumer<PhoneSession.Origin> resumeVideo;

    StandbyNotices(View standby, PhoneAudio audio, Executor sender, NoticeState state,
                   GpsOverlay gps, Consumer<PhoneSession.Origin> resumeVideo) {
        this.resumeVideo = resumeVideo;
        this.state = state;
        island = new ActivityIsland(standby, state.inbox);
        this.audio = audio;
        this.gps = gps;
        prompts = new PromptControls(standby, this, sender, () -> {
            resize();
            showPreview();
            if (onPromptChanged != null) onPromptChanged.run();
        });
        dashboard = standby.findViewById(R.id.driveInfo);
        alerts = new PhoneAlerts(standby.findViewById(R.id.standbyAlerts), this, sender);
        column = standby.findViewById(R.id.standbyColumn);
        actions = standby.findViewById(R.id.standbyActions);
        route = standby.findViewById(R.id.standbyRoute);
        slider = standby.findViewById(R.id.standbyUnlock);
        pill = standby.findViewById(R.id.standbyNavPill);
        StandbyDock.tactile(pill);
        // Keep the wallpaper full bleed. Inset just the interactive content.
        column.setOnApplyWindowInsetsListener((v, insets) -> {
            android.view.DisplayCutout cutout = insets.getDisplayCutout();
            int x = cutout == null ? 0 : Math.max(cutout.getSafeInsetLeft(), cutout.getSafeInsetRight());
            int top = cutout == null ? 0 : cutout.getSafeInsetTop();
            int bottom = Math.max(cutout == null ? 0 : cutout.getSafeInsetBottom(),
                    insets.getMandatorySystemGestureInsets().bottom);
            if (safeX != x || safeTop != top || safeBottom != bottom) {
                safeX = x;
                safeTop = top;
                safeBottom = bottom;
                resize();
            }
            return insets;
        });
        spacer = standby.findViewById(R.id.standbySpacer);
        card = standby.findViewById(R.id.noticeCard);
        name = standby.findViewById(R.id.noticeName);
        body = standby.findViewById(R.id.noticeBody);
        icon = standby.findViewById(R.id.noticeIcon);
        date = standby.findViewById(R.id.standbyDate);
        clock = standby.findViewById(R.id.standbyClock);
        brand = standby.findViewById(R.id.standbyTop);
        // The foreground window can be shorter than screenHeightDp after a
        // resize. Re-evaluate against its actual bounds once layout settles.
        column.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            if (r - l != or - ol || b - t != ob - ot) resize();
        });
        card.setOnClickListener(v -> {
            state.dismiss();
            clear();
        });
    }

    // A legacy host may only have a background subscription. Never let
    // its periodic refresh replace an authoritative foreground reading or exit.
    void serviceDashboard(Handset.Drive reading) {
        if (socket == null) dashboard(reading);
    }

    private void clearDrive() {
        dashboard.removeCallbacks(expireDrive);
        dashboard(null);
    }

    private void refreshDrive(CompanionClient.Status status, long now) {
        long remaining = status.driveDeadline() - now;
        if (!dashboardEnabled || remaining <= 0) {
            clearDrive();
            return;
        }
        dashboard.removeCallbacks(expireDrive);
        dashboard(status.drive);
        dashboard.postDelayed(expireDrive, remaining);
    }

    private void dashboard(Handset.Drive reading) {
        if (dashboard.update(reading)) resize();
        island.update(dashboard.present(), preview && previewIsCall);
    }

    void resize() {
        android.content.res.Configuration config = card.getResources().getConfiguration();
        boolean driving = dashboard.present() && !prompts.visible();
        dashboard.setVisibility(driving ? View.VISIBLE : View.GONE);
        boolean compact = config.screenHeightDp < (driving ? 645 : 475) * Math.max(1, config.fontScale);
        boolean shortPrompt = compact && prompts.visible();
        boolean shortWindow = config.screenHeightDp < 390;
        date.setVisibility(compact ? View.GONE : View.VISIBLE);
        brand.setVisibility(compact ? View.GONE : View.VISIBLE);
        clock.setVisibility(shortWindow || shortPrompt || (driving && compact) ? View.GONE : View.VISIBLE);
        spacer.setVisibility(shortPrompt ? View.GONE : View.INVISIBLE);
        float font = Math.max(1, config.fontScale);
        clock.setTextSize(Math.min(compact ? 44 : 92, (config.screenWidthDp - 40) / 2.65f / font));
        float density = card.getResources().getDisplayMetrics().density;
        int vertical = Math.round((shortWindow || shortPrompt ? 8 : 24) * density);
        int horizontal = Math.round((config.screenWidthDp < 350 || config.fontScale > 1.3f ? 12 : 18) * density);
        horizontal = Math.max(safeX, horizontal);
        column.setPadding(horizontal, Math.max(safeTop, vertical), horizontal, Math.max(safeBottom, vertical));
        int width = column.getWidth() > 0 ? column.getWidth() : Math.round(config.screenWidthDp * density);
        int height = column.getHeight() > 0 ? column.getHeight() : Math.round(config.screenHeightDp * density);
        int available = width - 2 * horizontal;
        float room = (height - column.getPaddingTop() - column.getPaddingBottom()) / density;
        boolean largeText = config.fontScale > 1.3f;
        int barHeight = shortWindow ? 64 : 97;
        int promptHeight = (prompts.hasCall() ? 150 : 190) + (largeText ? 45 : 0);
        boolean focusPrompt = prompts.visible() && room < promptHeight + barHeight + 12;
        actions.setVisibility(focusPrompt ? View.GONE : View.VISIBLE);
        // A full prompt owns the controls. Keep the wallpaper tap as a fallback on short screens.
        slider.setVisibility(prompts.visible() || (driving && room < 290) ? View.GONE : View.VISIBLE);
        limit(actions, available, density, 720);
        limit(slider, available, density, 324);
        limit(route, available, density, 720);
        boolean grouped = route.getBackground() != null;
        if (driving != grouped) {
            route.setBackgroundResource(driving ? R.drawable.standby_route : 0);
            pill.setBackgroundResource(driving ? 0 : R.drawable.standby_glass);
        }
        ViewGroup.LayoutParams pp = pill.getLayoutParams();
        pp.width = driving ? ViewGroup.LayoutParams.MATCH_PARENT : ViewGroup.LayoutParams.WRAP_CONTENT;
        pp.height = Math.round((driving ? 48 : 50) * density);
        pill.setLayoutParams(pp);
        ViewGroup.MarginLayoutParams dock = (ViewGroup.MarginLayoutParams) actions.getLayoutParams();
        dock.topMargin = Math.round((shortWindow || driving && compact ? 7 : 17) * density);
        actions.setLayoutParams(dock);
        ViewGroup.LayoutParams params = card.getLayoutParams();
        params.width = available > 420 * density ? Math.round(420 * density)
                : ViewGroup.LayoutParams.MATCH_PARENT;
        card.setLayoutParams(params);
        prompts.resize(params.width, focusPrompt);
    }

    private static void limit(View view, int available, float density, int maxDp) {
        ViewGroup.LayoutParams lp = view.getLayoutParams();
        int width = Math.min(available, Math.round(maxDp * density));
        if (width > 0 && lp.width != width) {
            lp.width = width;
            view.setLayoutParams(lp);
        }
    }

    void start(CompanionClient connection, boolean feedback, WsClient live, boolean followEnabled,
               boolean dashboardEnabled) {
        if (socket != null || connection.authHeader == null) return;
        gps.pair(connection);
        this.followEnabled = followEnabled;
        this.dashboardEnabled = dashboardEnabled;
        clearDrive();
        follow.clear();
        haptics = feedback;
        waking = false;
        if (live != null && live.handoff(connection, this)) {
            socket = live;
            audio.listen(socket, true);
            return;
        }
        socket = new WsClient(connection.base, connection.token, connection.pin, this);
        audio.listen(socket, true);
        StoryCallController.get().watch(socket, connection, false);
        new Thread(socket, "ifruit-standby").start();
    }

    // Keep receiving alerts during the stow queue and initial status
    // request. The standby card must stay hidden during the transition.
    void waking(boolean alreadyOpen, boolean dashboardEnabled) {
        island.close();
        this.dashboardEnabled = dashboardEnabled;
        returnToVideo.clear();
        waking = true;
        alerts.stop();
        clearDrive();
        // Unlike tapping the wallpaper, an automatic video return shouldn't
        // dismiss a text that arrived while the call was connected.
        if (alreadyOpen) state.handoff();
        else state.waking();
        clear();
        prompts.clear();
    }

    boolean owns(WsClient owner) { return socket == owner; }

    boolean hasCall() { return prompts.hasCall(); }
    boolean linked() { return socket != null && socket.isOpen(); }
    boolean prompting() { return prompts.visible(); }
    void setFeedback(boolean enabled) { haptics = enabled; }
    void setOnPromptChanged(Runnable callback) { onPromptChanged = callback; }
    PhonePrompt activePrompt() { return prompts.activePrompt(); }
    boolean triggerPromptAction(PhonePrompt.Action action) { return prompts.triggerAction(action); }
    Predicate<VoiceCommand.Kind> captureVoiceCall() { return prompts.captureVoiceCall(); }

    void yieldedVideo(PhoneSession.Origin previous) {
        returnOrigin = previous == PhoneSession.Origin.GAME ? previous : PhoneSession.Origin.CALL_RETURN;
        returnToVideo.start(SystemClock.elapsedRealtime());
    }

    void background() { island.reset(); }

    void interruptPromptTap() {
        returnToVideo.clear();
        prompts.interrupt();
    }

    WsClient take(CompanionClient connection, WsClient.Listener target) {
        WsClient live = socket;
        if (live == null) return null;
        if (live == null) {
            stop();
            return null;
        }
        if (!live.handoff(connection, target)) {
            stop();
            return null;
        }
        gps.handoffSocket(live);
        socket = null;
        return live;
    }

    void stop() { stop(false); }

    void stop(boolean toStandby) {
        island.close();
        if (!toStandby) island.reset();
        alerts.stop();
        if (!toStandby) gps.stop();
        waking = false;
        clearDrive();
        returnToVideo.clear();
        prompts.clear();
        audio.stop(socket);
        if (socket != null) socket.stop();
        socket = null;
        if (toStandby) state.handoff();
        else state.dismiss();
        clear();
    }

    @Override public void onSound(WsClient owner, PhoneSound sound) {
        audio.receive(owner, sound);
    }

    private void clear() {
        preview = false;
        island.update(dashboard.present(), false);
        card.removeCallbacks(expire);
        card.setVisibility(View.GONE);
        name.setText("");
        body.setText("");
    }

    private void showPreview() {
        boolean current = preview && state.remaining(SystemClock.elapsedRealtime()) > 0;
        if (!current || (prompts.visible() && (!prompts.hasCall() || previewIsCall))) {
            card.setVisibility(View.GONE);
        } else if (prompts.hasCall()) {
            // Wait for StandbyCards to measure the space below the call.
            card.setVisibility(View.INVISIBLE);
            card.requestLayout();
        } else {
            card.setVisibility(View.VISIBLE);
        }
    }

    @Override public void onState(WsClient owner, boolean open) {
        if (!open) card.post(() -> {
            if (owner != socket) return;
            alerts.stop();
            gps.stop();
            clearDrive();
            returnToVideo.clear();
            audio.silence();
            follow.clear();
            state.disconnected();
            island.reset();
            clear();
            prompts.clear();
        });
    }

    @Override public void onGps(WsClient owner, org.json.JSONObject map, long startedMs) {
        card.post(() -> gps.receive(owner, map, startedMs));
    }

    @Override public void onError(WsClient owner, String reason) {
        if ("stale_map".equals(reason)) card.post(() -> gps.stale(owner));
    }

    @Override public void onStatus(WsClient owner, CompanionClient.Status status) {
        card.post(() -> status(owner, status));
    }

    // UI thread, including the closing snapshot and queued live pushes.
    void status(WsClient owner, CompanionClient.Status status) {
        if (owner != socket || waking || !owner.currentStatus(status)) return;
        long now = SystemClock.elapsedRealtime();
        NoticeState.Change change = state.update(status, now);
        if (change == NoticeState.Change.IGNORE) return;
        alerts.status(owner);
        refreshDrive(status, now);
        gps.status(owner, status);
        prompts.update(owner, status.phonePrompt, now);
        if (onPromptChanged != null) onPromptChanged.run();
        if (prompts.visible() || change == NoticeState.Change.SHOW) island.close();
        island.update(dashboard.present(), status.notice != null && status.notice.call);
        render(status, now, change, haptics);
        boolean afterCall = returnToVideo.update(status, now);
        boolean available = !prompts.visible() && card.hasWindowFocus();
        boolean opened = followEnabled && follow.update(status, now, available);
        if (afterCall && available) resumeVideo.accept(returnOrigin);
        else if (opened) resumeVideo.accept(PhoneSession.Origin.GAME);
    }

    // The opening session owns the connection. Borrow the standby views
    // without handing off the socket or changing the pending wake.
    void waiting(CompanionClient.Status status, boolean feedback) {
        if (socket != null) return;
        long now = SystemClock.elapsedRealtime();
        if (waking) {
            if (status != null && status.waitingDrive()) refreshDrive(status, now);
            else clearDrive();
        }
        if (status == null || !status.waitingMessage()) {
            if (preview) clear();
            return;
        }
        NoticeState.Change change = state.update(status, now);
        if (!state.visible(status, now)) {
            if (preview) clear();
            return;
        }
        render(status, now, change, feedback);
    }

    private void render(CompanionClient.Status status, long now, NoticeState.Change change,
                        boolean feedback) {
        if (change == NoticeState.Change.HIDE) {
            if (preview) clear();
            return;
        }
        // A contact update changes only the label, not the haptic or deadline.
        String label = state.previewName(status, now);
        if (!label.contentEquals(name.getText())) name.setText(label);
        if (!preview || change != NoticeState.Change.KEEP) {
            CompanionClient.Notice notice = status.notice;
            body.setText(notice.body);
            icon.setImageResource(notice.call ? R.drawable.notice_call : R.drawable.notice_message);
            previewIsCall = notice.call;
            preview = true;
            showPreview();
            if (change == NoticeState.Change.SHOW && feedback && notice.vibrate && card.isShown()) {
                if (notice.call) HapticPlayer.get(card.getContext()).play(HapticPattern.Cue.CALL_PULSE);
                else HapticPlayer.feedback(card, HapticFeedbackConstants.CLOCK_TICK);
            }
        }
        card.removeCallbacks(expire);
        card.postDelayed(expire, state.remaining(now));
    }
}
