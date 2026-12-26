package com.gta6.ifruit;

public final class NoticeStateTest {
    private static void require(boolean ok, String description) {
        if (!ok) throw new AssertionError(description);
    }

    public static void main(String[] args) {
        NoticeState state = new NoticeState();
        CompanionClient.Notice call = CompanionClient.Notice.from(4, 10000, "call", "Marina", "");
        CompanionClient.Notice sms = CompanionClient.Notice.from(5, 4000, "notice", "Test", "Hello");
        require(state.update(null, 0, 0) == NoticeState.Change.HIDE, "older host");
        require(state.update(call, 100, 125) == NoticeState.Change.SHOW, "new call");
        state.disconnected();
        require(state.update(call, 1500, 1600) == NoticeState.Change.RESTORE, "silent reconnect");
        require(state.remaining(1600) == 8500, "new snapshot cannot extend the call");
        require(state.update(call, 1600, 1700) == NoticeState.Change.KEEP, "same connected call");
        state.dismiss();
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
