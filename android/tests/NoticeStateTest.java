package com.gta6.ifruit;

public final class NoticeStateTest {
    private static void require(boolean ok, String description) {
        if (!ok) throw new AssertionError(description);
    }

    private static CompanionClient.Status snapshot(int at, CompanionClient.Notice notice) {
        CompanionClient.Status status = new CompanionClient.Status();
        status.receivedAt = at;
        status.notice = notice;
        return status;
    }

    private static void handoff(CompanionClient.Notice sms, CompanionClient.Notice call) {
        NoticeState state = new NoticeState();
        // HTTP confirms stow, then the reader queues a live-listener push
        // before the UI has transferred the socket. Both arrive in one ms.
        CompanionClient.Status closing = snapshot(10, null);
        CompanionClient.Status queued = snapshot(10, sms);
        require(state.update(closing, 50) == NoticeState.Change.HIDE, "empty stow");
        require(state.update(queued, 60) == NoticeState.Change.SHOW, "queued live notice");
        require(state.remaining(60) == 3950, "handoff must include UI latency");
        require(state.update(closing, 70) == NoticeState.Change.IGNORE, "late seed hid notice");
        require(state.update(snapshot(71, sms), 75) == NoticeState.Change.KEEP, "duplicate haptic");
        require(state.remaining(75) == 3935, "handoff did not extend notice");
        CompanionClient.Status stale = snapshot(80, null);
        require(state.update(snapshot(80, call), 90) == NoticeState.Change.SHOW, "new standby call");
        require(state.update(stale, 95) == NoticeState.Change.IGNORE, "queued clear hid call");
        require(state.update(queued, 100) == NoticeState.Change.IGNORE, "old message replaced call");
        CompanionClient.Status previous = snapshot(110, sms);
        state.waking();
        require(state.update(previous, 120) == NoticeState.Change.IGNORE, "crossed wake on same socket");
        require(state.update(snapshot(130, sms), 4130) == NoticeState.Change.HIDE, "expired en route");
    }

    public static void main(String[] args) {
        NoticeState state = new NoticeState();
        CompanionClient.Notice call = CompanionClient.Notice.from(4, 10000, "call", "Marina", "");
        CompanionClient.Notice sms = CompanionClient.Notice.from(5, 4000, "notice", "Test", "Hello");
        CompanionClient.Notice ring = CompanionClient.Notice.from(6, 8000, "ring", "Unverified", "Call");
        require(ring != null && ring.call && "iFruit".equals(ring.name)
                && "Ringing…".equals(ring.body), "ring cannot identify a caller or direction");
        handoff(sms, call);
        CompanionClient.Status first = snapshot(15, sms);
        first.standbyNotices = first.ws = true;
        require(first.waitingMessage() && !first.liveMessage(), "text before first game phone");
        first.promptPresent = true;
        require(!first.waitingMessage(), "a pending prompt takes priority");
        first.promptPresent = false;
        first.notice = call;
        require(!first.waitingMessage(), "no call controls while loading");
        first.notice = sms;
        first.phoneVisible = true;
        require(!first.waitingMessage(), "do not show on the first opening frame");
        first.phoneVisible = false;
        first.gameHooked = true;
        require(!first.waitingMessage(), "do not treat a stow as initial loading");
        NoticeState shared = new NoticeState();
        CompanionClient.Status live = snapshot(20, sms);
        live.standbyNotices = live.ws = live.phoneVisible = live.gameHooked = true;
        require(live.liveMessage(), "ordinary message during use");
        live.viewOnly = true;
        require(!live.liveMessage(), "no message over protected screen");
        live.viewOnly = false;
        live.camera = true;
        require(!live.liveMessage(), "do not cover viewfinder");
        live.camera = false;
        live.promptPresent = true;
        require(!live.liveMessage(), "reserve prompt even if malformed");
        live.promptPresent = false;
        live.notice = call;
        require(!live.liveMessage(), "no ringing preview on game screen");
        live.notice = sms;
        require(shared.update(live, 30) == NoticeState.Change.SHOW, "first live message");
        require(shared.visible(live, 35), "same snapshot after layout");
        require(shared.update(live, 40) == NoticeState.Change.IGNORE, "no haptic on redraw");
        shared.handoff();
        require(shared.update(live, 50) == NoticeState.Change.RESTORE, "same receipt at stow");
        require(shared.remaining(50) == 3970, "stow kept initial deadline");
        require(shared.update(live, 52) == NoticeState.Change.IGNORE, "only one handoff");
        shared.dismiss();
        require(!shared.visible(live, 54), "no dismissed preview on wake");
        shared.handoff();
        require(shared.update(live, 60) == NoticeState.Change.HIDE, "dismissal persists at stow");
        require(shared.update(snapshot(70, call), 70) == NoticeState.Change.SHOW, "different call");
        require(!shared.visible(live, 80), "do not redisplay old receipt");
        require(!shared.visible(snapshot(90, call), 10091), "expired before rendering");
        require(state.update(null, 0, 0) == NoticeState.Change.HIDE, "older host");
        require(state.update(call, 100, 125) == NoticeState.Change.SHOW, "new call");
        state.disconnected();
        require(state.update(call, 1500, 1600) == NoticeState.Change.RESTORE, "silent reconnect");
        require(state.remaining(1600) == 8500, "new snapshot cannot extend the call");
        require(state.update(call, 1600, 1700) == NoticeState.Change.KEEP, "same connected call");
        state.dismiss();
        require(state.update(null, 1750, 1750) == NoticeState.Change.HIDE, "actionable preview withheld");
        state.disconnected();
        require(state.update(call, 1800, 1900) == NoticeState.Change.HIDE, "dismissed call");
        require(state.update(sms, 2000, 2100) == NoticeState.Change.SHOW, "next message");
        state.disconnected();
        require(state.update(sms, 6000, 6000) == NoticeState.Change.HIDE, "expired while offline");
        require(state.update(call, 6100, 6150) == NoticeState.Change.SHOW, "another call");
        state.disconnected();
        CompanionClient.Notice ending = CompanionClient.Notice.from(4, 250, "call", "Marina", "");
        require(state.update(ending, 6600, 6650) == NoticeState.Change.RESTORE, "shorten deadline");
        require(state.remaining(6650) == 200, "include main thread latency");
        require(state.update(call, 6850, 6850) == NoticeState.Change.HIDE, "no extension");
        require(state.update(sms, 7000, 11001) == NoticeState.Change.HIDE, "stale on arrival");
        System.out.println("Standby notice reconnect, dismissal and expiry passed");
    }
}
