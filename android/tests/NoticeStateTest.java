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
