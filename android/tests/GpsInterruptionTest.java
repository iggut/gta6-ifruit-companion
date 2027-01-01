package com.gta6.ifruit;

/** A stale frame can provide context but must never authorize a command. */
public final class GpsInterruptionTest {
    private static void check(boolean ok, String reason) {
        if (!ok) throw new AssertionError(reason);
    }

    private static void missingUpdates() {
        GpsPlan fix = new GpsPlan(42, 1000, 1500);
        check(fix.visible(2499) && fix.fresh(2499), "lost a live fix");
        // Build 89 lost the sheet for about 3.54 s mid-turn on REDMAGIC.
        for (long at : new long[] {2500, 6040, 8499}) {
            check(fix.visible(at), "map disappeared during a short outage at " + at);
            check(!fix.fresh(at), "stale map still considered live");
            check(fix.select(23, 54, at) == null && fix.clear(at) == null
                    && fix.teleport(23, 54, at) == null, "stale action authorized");
        }
        check(!fix.visible(8500), "map persisted beyond six seconds of interruption");
        check(!new GpsPlan(0, 1000, 500).visible(1100), "retained an invalid initial fix");
        check(!new GpsPlan(12, 1000, 0).visible(1100), "retained a zero TTL");
        check(!fix.visible(999), "displayed a future sample");
    }

    private static void explicitInterruption() {
        GpsPlan fix = GpsPlan.receive(null, new GpsPlan(45, 1000, 1500), 1010);
        GpsPlan.Change pending = fix.teleport(100, 120, 1020);
        check(pending != null && fix.nextTransition(1020) == 1480, "invalid live sample");
        // Host reports revision zero before the last TTL elapsed. The first
        // rejection cancels authority, and repeated failures cannot refresh it.
        for (long at : new long[] {1200, 1700, 3700, 7199}) {
            fix = GpsPlan.receive(fix, new GpsPlan(0, at, 0), at);
            check(fix != null && !fix.fresh(at) && fix.visible(at), "lost invalidation at " + at);
            check(fix.nextTransition(at) == 7200 - at, "outage deadline moved");
            check(pending.json(at) == null, "interrupted pending teleport survived");
        }
        check(GpsPlan.receive(fix, null, 7200) == null, "repeated invalid updates extended the hold");
        check(GpsPlan.receive(null, new GpsPlan(45, 1000, 1000), 2050) == null,
                "stale first reply created a phantom map");
        GpsPlan resumed = GpsPlan.receive(fix, new GpsPlan(48, 7200, 600), 7200);
        check(resumed.fresh(7200) && resumed.visible(7200), "fresh fix did not recover");
        check(resumed.clear(7250).json(7260).contains("\"revision\":48"), "used pre-outage revision");
        check(!resumed.fresh(7800) && resumed.nextTransition(7800) == 6000, "recovery skipped next gap");
    }

    private static void readOnlyUpdates() {
        GpsPlan drive = new GpsPlan(54, 1000, 1500);
        GpsPlan.Change pending = drive.select(11, -15, 1110);
        GpsPlan blocked = GpsPlan.receive(drive, new GpsPlan(55, 1200, 1500, true), 1220);
        check(blocked.fresh(1220) && blocked.visible(1220), "read-only GPS lost live guidance");
        check(blocked.clear(1220) == null && blocked.select(14, 18, 1220) == null
                && blocked.teleport(14, 18, 1220) == null, "read-only GPS allowed an edit");
        check(pending.json(1220) == null, "pending edit survived a lockout");
        GpsPlan unlocked = GpsPlan.receive(blocked, new GpsPlan(56, 1800, 1500), 1820);
        check(unlocked.select(11, -15, 1820) != null, "failed to resume editing");
        check(pending.json(1850) == null, "replayed a pre-lockout edit");
    }

    public static void main(String[] args) {
        readOnlyUpdates();
        explicitInterruption();
        missingUpdates();
        // Reject impossible lifetimes instead of accepting them as a new fix.
        check(!new GpsPlan(19, 100, 1601).fresh(100), "oversized TTL accepted");
        check(!new GpsPlan(0, 100, 1500).fresh(100), "invalid revision accepted");
        check(!new GpsPlan(19, 100, 0).fresh(100), "zero TTL accepted");
        System.out.println("GPS interruption checks passed");
    }
}
