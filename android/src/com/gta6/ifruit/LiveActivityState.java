package com.gta6.ifruit;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

/** Pure priority reducer for Android 16 Live Updates, iOS Live Activities & Wear OS chips (P3). */
final class LiveActivityState {
    enum Kind { NONE, CALL, OFFER, DRIVE }

    static final int MAX_CHIP_CHARS = 24;
    static final int MAX_TITLE_CHARS = 40;
    static final int MAX_SUBTITLE_CHARS = 80;

    static final class CallInput {
        final boolean active;
        final String caller;
        final String phase;
        final boolean canAnswer;
        final boolean canDecline;
        final boolean canHangup;

        CallInput(boolean active, String caller, String phase,
                boolean canAnswer, boolean canDecline, boolean canHangup) {
            this.active = active;
            this.caller = caller;
            this.phase = phase;
            this.canAnswer = canAnswer;
            this.canDecline = canDecline;
            this.canHangup = canHangup;
        }
    }

    static final class OfferInput {
        final boolean active;
        final String title;
        final long startedAtMs;
        final long expiresAtMs;

        OfferInput(boolean active, String title, long startedAtMs, long expiresAtMs) {
            this.active = active;
            this.title = title;
            this.startedAtMs = startedAtMs;
            this.expiresAtMs = expiresAtMs;
        }
    }

    static final class DriveInput {
        final boolean active;
        final String maneuver;
        final int etaMeters;
        final int totalMeters;
        final int etaSeconds;

        DriveInput(boolean active, String maneuver, int etaMeters, int totalMeters, int etaSeconds) {
            this.active = active;
            this.maneuver = maneuver;
            this.etaMeters = etaMeters;
            this.totalMeters = totalMeters;
            this.etaSeconds = etaSeconds;
        }
    }

    static final class Snapshot {
        final Kind kind;
        final String title;
        final String subtitle;
        final String chipText;
        final float progressFraction;
        final long countdownEndMs;
        final int etaMeters;
        final int etaSeconds;
        final List<String> actionIds;

        Snapshot(Kind kind, String title, String subtitle, String chipText,
                float progressFraction, long countdownEndMs, int etaMeters, int etaSeconds,
                List<String> actionIds) {
            this.kind = kind;
            this.title = title;
            this.subtitle = subtitle;
            this.chipText = chipText;
            this.progressFraction = progressFraction;
            this.countdownEndMs = countdownEndMs;
            this.etaMeters = etaMeters;
            this.etaSeconds = etaSeconds;
            this.actionIds = Collections.unmodifiableList(actionIds);
        }
    }

    private LiveActivityState() {}

    static boolean supportsNativeLiveUpdates(int sdkInt) {
        return sdkInt >= 36;
    }

    /** Formats a revision-guarded GPS clear command, or null when no verified pin is active. */
    static String clearPinCommand(int revision, boolean pin) {
        if (revision <= 0 || !pin) return null;
        return "{\"t\":\"gps\",\"action\":\"clear\",\"revision\":" + revision + "}";
    }

    private static float clamp01(float v) {
        if (Float.isNaN(v) || v < 0f) return 0f;
        return Math.min(1f, v);
    }

    private static String truncate(String s, int max) {
        if (s == null) return "";
        String clean = s.replaceAll("[\\p{Cntrl}]+", " ").trim();
        if (clean.length() <= max) return clean;
        return clean.substring(0, Math.max(0, max - 1)).trim() + "…";
    }

    private static String formatMeters(int m) {
        if (m < 1000) return m + "m";
        int km = m / 1000;
        int tenths = (m % 1000) / 100;
        return tenths == 0 ? km + "km" : km + "." + tenths + "km";
    }

    static int progressMilli(float fraction) {
        return Math.round(clamp01(fraction) * 1000f);
    }

    static DriveInput fromHandsetDrive(Handset.Drive reading, boolean miles, int peakMeters) {
        if (reading == null || reading.direct < 0) return null;
        Handset.Drive.Display display = new Handset.Drive.Display(reading, miles);
        int etaMeters = (int) Math.round(reading.road > 0 ? reading.road : reading.direct);
        int totalMeters = Math.max(peakMeters, etaMeters);
        int etaSeconds = reading.speed > 1.0 ? (int) Math.round(etaMeters / reading.speed) : -1;
        return new DriveInput(true, display.heading, etaMeters, totalMeters, etaSeconds);
    }

    /** Coalesces rapid telemetry ticks so Live Updates and Wear OS never churn or re-buzz. */
    static final class Throttle {
        private Snapshot last;
        private long lastPublishMs;
        private int lastDriveMeters = -1;

        void reset() {
            last = null;
            lastPublishMs = 0L;
            lastDriveMeters = -1;
        }

        boolean shouldPublish(Snapshot next, long nowMs) {
            if (next == null) return false;
            if (last == null) {
                if (next.kind == Kind.NONE) {
                    last = next;
                    lastPublishMs = nowMs;
                    return false;
                }
                return record(next, nowMs);
            }
            if (next.kind != last.kind) {
                return record(next, nowMs);
            }
            if (next.kind == Kind.NONE) {
                return false;
            }
            if (next.kind == Kind.CALL) {
                if (!next.title.equals(last.title)
                        || !next.subtitle.equals(last.subtitle)
                        || !next.actionIds.equals(last.actionIds)) {
                    return record(next, nowMs);
                }
                return false;
            }
            if (next.kind == Kind.OFFER) {
                if (!next.title.equals(last.title) || !next.actionIds.equals(last.actionIds)) {
                    return record(next, nowMs);
                }
                if (nowMs - lastPublishMs >= 1000L
                        && (!next.subtitle.equals(last.subtitle)
                                || Math.abs(next.progressFraction - last.progressFraction) >= 0.02f)) {
                    return record(next, nowMs);
                }
                return false;
            }
            // DRIVE: new maneuver publishes immediately; distance ticks rate-limited to 1 Hz / 25 m.
            if (!next.title.equals(last.title)) {
                return record(next, nowMs);
            }
            if (nowMs - lastPublishMs >= 1000L
                    && (Math.abs(next.etaMeters - lastDriveMeters) >= 25
                            || !next.subtitle.equals(last.subtitle))) {
                return record(next, nowMs);
            }
            return false;
        }

        private boolean record(Snapshot next, long nowMs) {
            last = next;
            lastPublishMs = nowMs;
            lastDriveMeters = next.kind == Kind.DRIVE ? next.etaMeters : -1;
            return true;
        }
    }

    static Snapshot reduce(CallInput call, OfferInput offer, DriveInput drive, long nowMs) {
        if (call != null && call.active) {
            String title = truncate(call.caller == null || call.caller.isEmpty() ? "iFruit call" : call.caller,
                    MAX_TITLE_CHARS);
            String phase = "connected".equals(call.phase) ? "Connected" : "Incoming call";
            List<String> actions = "connected".equals(call.phase)
                    ? (call.canHangup ? Arrays.asList("hangup") : Collections.emptyList())
                    : (call.canAnswer && call.canDecline
                            ? Arrays.asList("answer", "decline")
                            : Collections.emptyList());
            String chip = truncate("connected".equals(call.phase) ? "In call" : "Call: " + title, MAX_CHIP_CHARS);
            return new Snapshot(Kind.CALL, title, phase, chip, 0f, 0L, -1, -1, actions);
        }
        if (offer != null && offer.active && offer.expiresAtMs > nowMs) {
            long total = Math.max(1L, offer.expiresAtMs - offer.startedAtMs);
            float progress = clamp01((float) (nowMs - offer.startedAtMs) / (float) total);
            long leftSec = Math.max(1L, (offer.expiresAtMs - nowMs + 999L) / 1000L);
            String title = truncate(offer.title == null || offer.title.isEmpty() ? "Timed offer" : offer.title,
                    MAX_TITLE_CHARS);
            String subtitle = truncate(leftSec + "s left", MAX_SUBTITLE_CHARS);
            String chip = truncate(leftSec + "s · " + title, MAX_CHIP_CHARS);
            return new Snapshot(Kind.OFFER, title, subtitle, chip, progress, offer.expiresAtMs, -1, -1,
                    Arrays.asList("accept", "later"));
        }
        if (drive != null && drive.active && drive.etaMeters >= 0) {
            float progress = drive.totalMeters > 0
                    ? clamp01(1f - (float) drive.etaMeters / (float) drive.totalMeters)
                    : 0f;
            String title = truncate(drive.maneuver == null || drive.maneuver.isEmpty() ? "Follow route" : drive.maneuver,
                    MAX_TITLE_CHARS);
            String dist = formatMeters(drive.etaMeters);
            String subtitle = truncate(dist + (drive.etaSeconds > 0 ? " · " + Math.max(1, drive.etaSeconds / 60) + " min" : ""),
                    MAX_SUBTITLE_CHARS);
            return new Snapshot(Kind.DRIVE, title, subtitle, truncate(dist, MAX_CHIP_CHARS),
                    progress, 0L, drive.etaMeters, drive.etaSeconds, Arrays.asList("open_gps", "clear_pin"));
        }
        return new Snapshot(Kind.NONE, "", "", "", 0f, 0L, -1, -1, Collections.emptyList());
    }
}
