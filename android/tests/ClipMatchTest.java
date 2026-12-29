package com.gta6.ifruit;

public final class ClipMatchTest {
    private static void check(boolean ok) {
        if (!ok) throw new AssertionError();
    }

    // The opening preview has no publication time. The clock was corrected
    // between frames 1 and 2. Gap endpoints are source 2.4 and 3.0 seconds.
    private static ClipMatch phone() {
        ClipMatch match = new ClipMatch();
        long[] pts = {0, 200_000, 360_000, 960_000, 1_560_000};
        long[] source = {-1, 2_200_000, 2_400_000, 3_000_000, 3_600_000};
        ClipPolicy.Timeline timeline = new ClipPolicy.Timeline();
        for (int i = 0; i < pts.length; i++) match.submitted(pts[i], source[i]);
        for (long stamp : pts) {
            check(timeline.add(stamp, 10, stamp == 0));
            match.saved(stamp);
        }
        check(timeline.gapMs() == 360);
        match.beginCopy(timeline);
        return match;
    }

    private static void verify(long expected, long... source) {
        ClipMatch m = phone();
        for (long s : source) m.submitted(s - source[0], s);
        for (long s : source) m.saved(s - source[0]);
        check(m.positionMs() == expected);
    }

    private static ClipMatch compare(long[] times, long... copy) {
        ClipPolicy.Timeline timeline = new ClipPolicy.Timeline();
        ClipMatch match = new ClipMatch();
        for (long t : times) match.submitted(t, t == 0 ? -1 : t);
        for (long t : times) {
            check(timeline.add(t, 1, t == 0));
            match.saved(t);
        }
        match.beginCopy(timeline);
        for (long t : copy) match.submitted(t - copy[0], t);
        for (long t : copy) match.saved(t - copy[0]);
        return match;
    }

    public static void main(String[] args) {
        // A stall shared with the PC used to hide a shorter, useful match.
        long[] two = {0, 100_000, 450_000, 500_000, 810_000, 900_000};
        ClipMatch later = compare(two, 50_000, 100_000, 450_000, 500_000, 610_000, 750_000, 810_000);
        check(later.positionMs() == 450 && later.phoneMs() == 500 && later.inside() == 2);
        // The biggest eligible interval wins, keeping the first in a tie.
        check(compare(two, 50_000, 120_000, 520_000, 710_000, 900_000).positionMs() == 50);
        check(compare(new long[]{0, 100_000, 400_000, 700_000},
                90_000, 200_000, 500_000, 700_000).positionMs() == 10);
        // Review both tracks in phone order, starting on the longest covered
        // interval. The middle pause is shared. A tie keeps the earlier one.
        ClipMatch pair = compare(new long[]{0, 100_000, 400_000, 900_000, 1_301_002, 1_702_004},
                50_000, 200_000, 400_000, 900_000, 950_000, 1_200_000, 1_301_002,
                1_501_002, 1_702_004);
        var gaps = ClipMatch.read(pair.encode());
        check(gaps.size() == 3 && ClipMatch.longest(gaps) == 1);
        check(gaps.get(0).phoneMs == 100 && gaps.get(0).copyMs == 50 && gaps.get(0).frames == 1);
        check(gaps.get(1).durationUs == 401_002 && gaps.get(1).frames == 2);
        check(gaps.get(2).phoneMs == 1301 && gaps.get(2).copyMs == 1251);
        check(pair.positionMs() == 850 && pair.phoneMs() == 900 && pair.inside() == 2);
        check(ClipMatch.read(later.encode()).size() == 1);
        check(ClipMatch.read(null).isEmpty());
        for (String bad : new String[]{"", "bad", "1,2,3", "0,0,0,400000", "0,0,1,250000",
                "0,0,1,300000;1,1,2,999999999999", "2,2,3,400000;1,1,1,500000",
                "0,0,1,400000;600,0,2,300000", "-1,1,1,500000", "1,2,9999,500000"})
            check(ClipMatch.read(bad).isEmpty());
        // Skip unknown opening timestamps and trimmed intervals.
        check(compare(new long[]{0, 500_000, 800_000}, 0, 600_000, 900_000).positionMs() == 500);
        check(compare(two, 450_000, 700_000, 820_000).positionMs() == 50);
        check(compare(two, 450_000, 700_000, 809_999).positionMs() == -1);
        check(compare(new long[]{0, 100_000, 350_000}, 0, 250_000, 400_000).positionMs() == -1);
        verify(200, 2_200_000, 2_400_000, 2_500_000, 2_990_000, 3_000_000, 3_500_000);
        verify(0, 2_400_000, 2_900_000, 3_100_000);
        verify(-1, 2_400_000, 3_000_000); // Neither endpoint counts.
        verify(-1, 2_500_000, 2_900_000, 3_100_000); // Trimmed start.
        verify(-1, 2_200_000, 2_500_000, 2_900_000); // Trimmed end.
        verify(-1, 2_200_000, 2_500_000, 2_300_000, 3_100_000);

        ClipMatch m = phone();
        m.submitted(0, 2_100_000);
        m.submitted(450_000, 2_550_000);
        m.submitted(950_000, 3_050_000);
        m.saved(0);
        m.saved(450_004);
        check(m.positionMs() == -1);
        m.saved(949_997);
        check(m.positionMs() == 300 && m.inside() == 1);
        m.saved(1_200_000);
        check(m.encode() == null);
        check(m.positionMs() == -1);
        m = phone();
        m.submitted(0, 2_100_000);
        m.submitted(450_000, 2_550_000);
        m.submitted(950_000, 3_050_000);
        m.saved(0);
        m.saved(440_000);
        m.saved(950_000);
        check(m.positionMs() == -1);

        ClipPolicy.Timeline opening = new ClipPolicy.Timeline();
        check(opening.add(0, 1, true) && opening.add(600_000, 1, false));
        m = new ClipMatch();
        m.submitted(0, -1);
        m.submitted(600_000, 600_000);
        m.saved(0);
        m.saved(600_000);
        m.beginCopy(opening);
        for (long t = 0; t <= 600_000; t += 100_000) m.submitted(t, t);
        for (long t = 0; t <= 600_000; t += 100_000) m.saved(t);
        check(m.positionMs() == -1);
        // If the game's PC clock and the copy timeline disagree, keep both
        // clips available without a comparison shortcut.
        m = phone();
        m.submitted(0, 2_200_000);
        m.submitted(390_000, 2_600_000);
        m.submitted(800_000, 3_000_000);
        m.saved(0);
        m.saved(390_000);
        m.saved(800_000);
        check(m.positionMs() == -1 && m.inside() == 0);

        // Long recordings exhaust the optional index, never the recorder.
        m = new ClipMatch();
        ClipPolicy.Timeline longTake = new ClipPolicy.Timeline();
        for (int i = 0; i < 100_000; i++) {
            long time = i * 40_000L + (i > 2 ? 500_000 : 0);
            m.submitted(time, i == 0 ? -1 : time);
            check(longTake.add(time, 10, i == 0));
        }
        for (int i = 0; i < 100_000; i++) m.saved(i * 40_000L + (i > 2 ? 500_000 : 0));
        m.beginCopy(longTake);
        for (long t = 0; t <= 1_000_000; t += 100_000) m.submitted(t, t);
        for (long t = 0; t <= 1_000_000; t += 100_000) m.saved(t);
        check(m.positionMs() == -1);
        System.out.println("Phone gap comparison tests passed");
    }
}
