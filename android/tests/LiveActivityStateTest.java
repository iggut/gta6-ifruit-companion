package com.gta6.ifruit;

public final class LiveActivityStateTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        require(!LiveActivityState.supportsNativeLiveUpdates(35), "API 35 must not assume native ProgressStyle");
        require(LiveActivityState.supportsNativeLiveUpdates(36), "API 36 enables native Live Updates");

        LiveActivityState.DriveInput drive = new LiveActivityState.DriveInput(
                true, "Turn right onto Ocean Dr", 640, 1280, 95);
        LiveActivityState.OfferInput offer = new LiveActivityState.OfferInput(
                true, "TRAP Delivery Contract Very Long Title Here", 1000L, 41_000L);
        LiveActivityState.CallInput call = new LiveActivityState.CallInput(
                true, "Harbor Dispatch", "ringing", true, true, false);

        LiveActivityState.Snapshot s1 = LiveActivityState.reduce(call, offer, drive, 21_000L);
        require(s1.kind == LiveActivityState.Kind.CALL, "call preempts offer and drive");
        require(s1.chipText.length() <= LiveActivityState.MAX_CHIP_CHARS, "chip bounded");
        require(s1.actionIds.contains("answer") && s1.actionIds.contains("decline"), "ringing actions");

        LiveActivityState.Snapshot s2 = LiveActivityState.reduce(null, offer, drive, 21_000L);
        require(s2.kind == LiveActivityState.Kind.OFFER, "unexpired offer resumes after call");
        require(Math.abs(s2.progressFraction - 0.5f) < 0.01f, "offer progress halfway");
        require(s2.chipText.length() <= LiveActivityState.MAX_CHIP_CHARS, "offer chip truncated");

        LiveActivityState.Snapshot s3 = LiveActivityState.reduce(null, offer, drive, 50_000L);
        require(s3.kind == LiveActivityState.Kind.DRIVE, "expired offer falls back to drive");
        require("640m".equals(s3.chipText), "drive chip distance");
        require(Math.abs(s3.progressFraction - 0.5f) < 0.01f, "drive progress halfway");

        LiveActivityState.Snapshot s4 = LiveActivityState.reduce(null, null, null, 50_000L);
        require(s4.kind == LiveActivityState.Kind.NONE && s4.actionIds.isEmpty(), "empty state clears");
    }
}
