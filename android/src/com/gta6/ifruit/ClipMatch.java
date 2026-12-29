package com.gta6.ifruit;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** Find saved phone gaps with extra pictures in the paired PC copy. */
final class ClipMatch {
    // The two tracks share a 32 KiB budget. Keep absolute game times at full
    // precision. Relative microseconds fit in an int for over 35 minutes.
    private final long[] source = new long[2048];
    private final int[] phone = new int[2048], copy = new int[2048];
    private int inputs, samples, phoneCount;
    private long base = -1;
    private final List<Gap> gaps = new ArrayList<>();
    private Gap best;

    static final class Gap {
        final long phoneMs, copyMs;
        final int frames, durationUs;

        Gap(long phoneMs, long copyMs, int frames, int durationUs) {
            this.phoneMs = phoneMs;
            this.copyMs = copyMs;
            this.frames = frames;
            this.durationUs = durationUs;
        }
    }
    private boolean valid = true;

    void submitted(long ptsUs, long sourceUs) {
        if (!valid) return;
        boolean pc = phoneCount > 0;
        int[] pts = pc ? copy : phone;
        boolean first = inputs == 0;
        // Only the opening preview on the phone can lack a game timestamp.
        boolean missing = sourceUs < 0 && !(first && !pc);
        boolean unordered = first ? ptsUs != 0
                : ptsUs <= pts[inputs - 1] || (!pc && sourceUs <= source[inputs - 1]);
        // SourceCopy uses the first returned publication as time zero. This
        // relation also ensures its publication times strictly increase.
        if (pc && first) base = sourceUs;
        if (inputs == pts.length || ptsUs > Integer.MAX_VALUE || missing || unordered
                || (pc && ptsUs != sourceUs - base)) {
            valid = false;
            return;
        }
        if (!pc) source[inputs] = sourceUs;
        pts[inputs++] = (int) ptsUs;
    }

    // MediaExtractor runs after all submissions for each track. Rank gaps by
    // actual phone MP4 times, but compare pictures on the shared game clock.
    void saved(long timeUs) {
        if (!valid) return;
        int[] pts = phoneCount == 0 ? phone : copy;
        if (samples >= inputs || timeUs < 0 || timeUs > Integer.MAX_VALUE
                || Math.abs(pts[samples] - timeUs) > 1000) {
            valid = false;
            return;
        }
        if (phoneCount == 0) phone[samples] = (int) timeUs;
        samples++;
        if (phoneCount > 0 && samples == inputs) select();
    }

    void beginCopy(ClipPolicy.Timeline original) {
        if (!valid || samples != inputs || original.gapMs() < 0) {
            valid = false;
            return;
        }
        phoneCount = samples;
        inputs = samples = 0;
    }

    private void select() {
        int next = 0;
        for (int i = 1; i < phoneCount; i++) {
            int duration = phone[i] - phone[i - 1];
            if (duration <= ClipPolicy.PAUSE_US || source[i - 1] < base) continue;
            long start = source[i - 1] - base, end = source[i] - base;
            if (end > copy[samples - 1]) break;
            // Phone intervals are ordered and disjoint. Exclude both endpoints.
            while (next < samples && copy[next] <= start) next++;
            int first = next;
            while (next < samples && copy[next] < end) next++;
            if (next == first) continue;
            gaps.add(new Gap(phone[i - 1] / 1000, start / 1000, next - first, duration));
        }
        if (!gaps.isEmpty()) best = gaps.get(longest(gaps));
    }

    static int longest(List<Gap> gaps) {
        int best = 0;
        for (int i = 1; i < gaps.size(); i++)
            if (gaps.get(i).durationUs > gaps.get(best).durationUs) best = i;
        return best;
    }

    // Keep the single recommendation readable by older builds. New builds
    // only need the relative times and counts, never the original game clock.
    long positionMs() { return valid && samples == inputs && best != null ? best.copyMs : -1; }
    long phoneMs() { return positionMs() >= 0 ? best.phoneMs : -1; }
    int inside() { return positionMs() >= 0 ? best.frames : 0; }

    String encode() {
        if (positionMs() < 0) return null;
        StringBuilder result = new StringBuilder();
        for (Gap g : gaps) {
            if (result.length() > 0) result.append(';');
            result.append(g.phoneMs).append(',').append(g.copyMs).append(',')
                    .append(g.frames).append(',').append(g.durationUs);
        }
        return result.toString();
    }

    // A missing or incomplete list leaves the original shortcut available.
    static List<Gap> read(String saved) {
        if (saved == null || saved.length() > 2048 * 32) return Collections.emptyList();
        List<Gap> result = new ArrayList<>();
        long phone = -1, copy = -1;
        try {
            for (String row : saved.split(";", -1)) {
                String[] fields = row.split(",", -1);
                if (fields.length != 4 || result.size() >= 2048) return Collections.emptyList();
                Gap g = new Gap(Integer.parseInt(fields[0]), Integer.parseInt(fields[1]),
                        Integer.parseInt(fields[2]), Integer.parseInt(fields[3]));
                if (g.phoneMs <= phone || g.copyMs <= copy || g.frames <= 0 || g.frames > 2048
                        || g.durationUs <= ClipPolicy.PAUSE_US
                        || g.phoneMs * 1000 + g.durationUs > Integer.MAX_VALUE
                        || g.copyMs > Integer.MAX_VALUE / 1000) return Collections.emptyList();
                result.add(g);
                phone = g.phoneMs;
                copy = g.copyMs;
            }
        } catch (NumberFormatException bad) {
            return Collections.emptyList();
        }
        return result;
    }
}
