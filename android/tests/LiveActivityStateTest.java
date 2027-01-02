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

        require(LiveActivityState.progressMilli(-0.2f) == 0, "clamp low");
        require(LiveActivityState.progressMilli(0.5f) == 500, "half milli");
        require(LiveActivityState.progressMilli(1.7f) == 1000, "clamp high");
        require(LiveActivityState.progressMilli(Float.NaN) == 0, "nan milli");

        // Handset.Drive adapter.
        Handset.Drive rawDrive = new Handset.Drive(500, 90, 20, 3000, 20, 800, "right", 120);
        LiveActivityState.DriveInput mapped = LiveActivityState.fromHandsetDrive(rawDrive, false, 1600);
        require(mapped != null && mapped.etaMeters == 800 && mapped.totalMeters == 1600, "mapped drive meters");
        require("Turn right".equals(mapped.maneuver), "mapped maneuver: " + mapped.maneuver);
        require(mapped.etaSeconds == 40, "mapped eta seconds: " + mapped.etaSeconds);
        require(LiveActivityState.fromHandsetDrive(null, false, 0) == null, "null drive");
        require(LiveActivityState.fromHandsetDrive(new Handset.Drive(-1, 0, -1, 1000), false, 0) == null, "no waypoint");

        // Throttle rules.
        LiveActivityState.Throttle throttle = new LiveActivityState.Throttle();
        require(!throttle.shouldPublish(s4, 100L), "initial NONE suppressed");

        LiveActivityState.Snapshot d0 = LiveActivityState.reduce(null, null,
                new LiveActivityState.DriveInput(true, "Turn right", 640, 1000, 95), 1000L);
        require(throttle.shouldPublish(d0, 1000L), "first DRIVE publishes");
        LiveActivityState.Snapshot dSmallFast = LiveActivityState.reduce(null, null,
                new LiveActivityState.DriveInput(true, "Turn right", 635, 1000, 94), 1200L);
        require(!throttle.shouldPublish(dSmallFast, 1200L), "sub-second small tick throttled");
        LiveActivityState.Snapshot dBigFast = LiveActivityState.reduce(null, null,
                new LiveActivityState.DriveInput(true, "Turn right", 500, 1000, 70), 1500L);
        require(!throttle.shouldPublish(dBigFast, 1500L), "sub-second big tick still waits 1s");
        LiveActivityState.Snapshot dBigLater = LiveActivityState.reduce(null, null,
                new LiveActivityState.DriveInput(true, "Turn right", 600, 1000, 90), 2100L);
        require(throttle.shouldPublish(dBigLater, 2100L), "1s + >=25m delta publishes");
        LiveActivityState.Snapshot dNewTurn = LiveActivityState.reduce(null, null,
                new LiveActivityState.DriveInput(true, "Turn left", 595, 1000, 89), 2200L);
        require(throttle.shouldPublish(dNewTurn, 2200L), "new maneuver publishes immediately");

        // Preempt with OFFER, tick cadence, preempt with CALL, resume OFFER, clear NONE once.
        LiveActivityState.Snapshot o0 = LiveActivityState.reduce(null, offer, drive, 21_000L);
        require(throttle.shouldPublish(o0, 21_000L), "OFFER preempts DRIVE immediately");
        require(!throttle.shouldPublish(
                LiveActivityState.reduce(null, offer, drive, 21_500L), 21_500L), "OFFER sub-second throttled");
        require(throttle.shouldPublish(
                LiveActivityState.reduce(null, offer, drive, 22_100L), 22_100L), "OFFER 1s tick publishes");
        require(throttle.shouldPublish(s1, 22_200L), "CALL preempts OFFER immediately");
        require(!throttle.shouldPublish(s1, 22_500L), "duplicate CALL suppressed");
        require(throttle.shouldPublish(o0, 22_600L), "OFFER resumes after CALL");
        require(throttle.shouldPublish(s4, 23_000L), "first NONE clears");
        require(!throttle.shouldPublish(s4, 24_000L), "repeat NONE suppressed");

        // Revision-guarded clear_pin command builder.
        require("{\"t\":\"gps\",\"action\":\"clear\",\"revision\":42}".equals(
                LiveActivityState.clearPinCommand(42, true)), "valid clear_pin command");
        require(LiveActivityState.clearPinCommand(0, true) == null, "reject unverified revision 0");
        require(LiveActivityState.clearPinCommand(-1, true) == null, "reject negative revision");
        require(LiveActivityState.clearPinCommand(42, false) == null, "reject when no pin active");
    }
}
