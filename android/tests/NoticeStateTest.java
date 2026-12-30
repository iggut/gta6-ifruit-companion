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

    private static void nativeRing() {
        NoticeState state = new NoticeState();
        CompanionClient.Notice ring = CompanionClient.Notice.from(6, 8000, "ring", "Fake", "Fake");
        CompanionClient.Status first = snapshot(100, ring);
        first.gameCall = CompanionClient.Notice.from(40, 3000, "call", "iFruit", "");
        require(state.update(first, 110) == NoticeState.Change.SHOW, "initial ring");
        require("iFruit".equals(state.previewName(first, 110)), "ring cannot name a caller");
        CompanionClient.Status resolved = snapshot(1000, ring);
        resolved.gameCall = CompanionClient.Notice.from(40, 3000, "call", "Companion QA", "");
        require(state.update(resolved, 1050) == NoticeState.Change.KEEP, "no second alert");
        require("Companion QA".equals(state.previewName(resolved, 1050)), "late game contact");
        require(state.remaining(1050) == 7050, "contact extended banner");
        resolved.deliveryDelay = 400;
        require("iFruit".equals(state.previewName(resolved, 3600)), "stale game contact");
        CompanionClient.Status unrelated = snapshot(3700, ring);
        unrelated.gameCall = CompanionClient.Notice.from(41, 3000, "call", "Next", "");
        require(state.update(unrelated, 3710) == NoticeState.Change.KEEP, "unrelated snapshot");
        require("iFruit".equals(state.previewName(unrelated, 3710)), "changed call ID");
        state.dismiss();
        CompanionClient.Status same = snapshot(3800, ring);
        same.gameCall = resolved.gameCall;
        require(state.update(same, 3800) == NoticeState.Change.HIDE, "contact revived dismissal");
        CompanionClient.Status mod = snapshot(3900, CompanionClient.Notice.from(7, 3000, "call", "Shop", ""));
        mod.gameCall = resolved.gameCall;
        require(state.update(mod, 3900) == NoticeState.Change.SHOW, "mod call");
        require("Shop".equals(state.previewName(mod, 3900)), "mod caller overwritten");
        CompanionClient.Status next = snapshot(4000, CompanionClient.Notice.from(8, 8000, "ring", "", ""));
        next.gameCall = unrelated.gameCall;
        require(state.update(next, 4000) == NoticeState.Change.SHOW, "new title ring");
        require("Next".equals(state.previewName(next, 4000)), "new call did not rearm");

        state = new NoticeState();
        first.deliveryDelay = 501;
        require(state.update(first, 110) == NoticeState.Change.SHOW, "delayed ring");
        CompanionClient.Status late = snapshot(300, ring);
        late.gameCall = unrelated.gameCall;
        require(state.update(late, 300) == NoticeState.Change.KEEP, "contact arrived after ring");
        require("Next".equals(state.previewName(late, 300)), "old snapshot claimed the call");
        require(state.update(first, 350) == NoticeState.Change.IGNORE, "late snapshot replaced contact");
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

    private static void waitingDashboard() {
        CompanionClient.Status s = snapshot(50, null);
        s.drive = new Handset.Drive(620, 340, 0, 3000);
        require(!s.waitingDrive(), "require authenticated dashboard capability");
        s.driveCapable = true;
        require(s.waitingDrive(), "vehicle updates with controls and viewer unavailable");
        s.viewer = true;
        require(s.waitingDrive(), "viewer present while game map is open");
        s.promptPresent = true;
        require(!s.waitingDrive(), "prompt takes priority");
        s.promptPresent = false;
        s.callHandoff = true;
        require(!s.waitingDrive(), "call handoff takes priority");
        s.callHandoff = false;
        s.stowing = true;
        require(!s.waitingDrive(), "stowing belongs to standby");
        s.stowing = false;
        s.phoneVisible = true;
        require(!s.waitingDrive(), "opening game phone takes priority");
        s.phoneVisible = false;
        s.gameHooked = true;
        require(s.waitingDrive(), "keep guidance until the game phone actually appears");
    }

    public static void main(String[] args) {
        nativeRing();
        waitingDashboard();
        NoticeState state = new NoticeState();
        CompanionClient.Notice call = CompanionClient.Notice.from(4, 10000, "call", "Marina", "");
        CompanionClient.Notice sms = CompanionClient.Notice.from(5, 4000, "notice", "Test", "Hello");
        CompanionClient.Notice ring = CompanionClient.Notice.from(6, 8000, "ring", "Unverified", "Call");
        require(ring != null && ring.call && "iFruit".equals(ring.name)
                && "Ringing…".equals(ring.body), "ring cannot identify a caller or direction");
        CompanionClient.Notice quiet = CompanionClient.Notice.from(7, 4000, "sms", "Test", "Hello", false);
        require(!quiet.vibrate && sms.vibrate, "per-message opt-out");
        require(CompanionClient.Notice.from(8, 4000, "notice", "Test", "Hello", "false").vibrate,
                "invalid preference keeps legacy behavior");
        require(CompanionClient.Notice.from(9, 4000, "call", "Test", "", false).vibrate,
                "message options cannot mute a call");
        require(state.update(quiet, 1, 1) == NoticeState.Change.SHOW, "quiet message remains visible");
        require(state.update(quiet, 2, 2) == NoticeState.Change.KEEP, "quiet redraw");
        require(state.update(sms, 3, 3) == NoticeState.Change.SHOW, "next message rearmed");
        state = new NoticeState();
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
