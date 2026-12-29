package com.gta6.ifruit;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.zip.GZIPInputStream;

/** Replay the saved timelines, not game clocks or video, from eight RC1 pairs. */
public class ClipMatchTraceTest {
    private static final Path DOCS = Path.of("../../docs");

    private static void check(boolean result) {
        if (!result) throw new AssertionError();
    }

    private static int[] samples(String row, String prefix, int count) {
        check(row.startsWith(prefix));
        int[] pts = Arrays.stream(row.substring(prefix.length()).split(" ")).mapToInt(Integer::parseInt).toArray();
        check(pts.length == count && pts[0] == 0);
        for (int i = 1; i < count; i++) check(pts[i] > pts[i - 1]);
        return pts;
    }

    private static int replay(int[] phone, int[] copy, int offset, int total, int recommended) {
        ClipMatch m = new ClipMatch();
        ClipPolicy.Timeline timeline = new ClipPolicy.Timeline();
        for (int t : phone) {
            // MP4 times have been rounded independently. Snap corresponding
            // endpoints within 25 us before reconstructing a common clock.
            int source = t;
            for (int c : copy) {
                if (Math.abs(c + offset - t) <= 25) source = c + offset;
            }
            m.submitted(t, t == 0 ? -1 : source);
        }
        for (int t : phone) {
            check(timeline.add(t, 1, t == 0));
            m.saved(t);
        }
        m.beginCopy(timeline);
        for (int t : copy) m.submitted(t, t + offset);
        for (int t : copy) m.saved(t);

        // Independently count frames on the unsnapped timelines, allowing
        // 1 ms at either end as in the original measurement.
        var gaps = ClipMatch.read(m.encode());
        int found = 0, pictures = 0;
        for (int i = 1; i < phone.length; i++) {
            int start = phone[i - 1], end = phone[i];
            if (end - start <= 250_000) continue;
            int frames = 0;
            for (int c : copy) {
                if (c + offset > start + 1000 && c + offset < end - 1000) frames++;
            }
            if (frames == 0) continue;
            ClipMatch.Gap gap = gaps.get(found++);
            check(gap.frames == frames && gap.durationUs == end - start);
            check(gap.phoneMs == start / 1000 && Math.abs(gap.copyMs * 1000 + offset - start) <= 1025);
            pictures += frames;
        }
        check(gaps.size() == found && pictures == total && m.inside() == recommended);
        return found;
    }

    public static void main(String[] args) throws Exception {
        var runs = Files.readAllLines(DOCS.resolve("camera-rc1.csv"));
        check(runs.size() == 9);
        int all = 0;
        try (BufferedReader in = new BufferedReader(new InputStreamReader(
                new GZIPInputStream(Files.newInputStream(DOCS.resolve("camera-rc1-pts.csv.gz"))),
                StandardCharsets.US_ASCII))) {
            check(in.readLine().equals("runner,order,track,pc_offset_us,timestamps_us"));
            for (String run : runs.subList(1, runs.size())) {
                String[] fields = run.split(",");
                String key = fields[0] + "," + fields[1] + ",";
                String row = in.readLine();
                int offset = Integer.parseInt(row.split(",", 5)[3]);
                int[] phone = samples(row, key + "phone," + offset + ",", Integer.parseInt(fields[6]));
                int[] copy = samples(in.readLine(), key + "pc," + offset + ",", Integer.parseInt(fields[9]));
                all += replay(phone, copy, offset, Integer.parseInt(fields[12]), Integer.parseInt(fields[13]));
            }
            check(in.readLine() == null && all == 43);
        }
        System.out.println("Eight RC1 clip pairs passed matched playback timing checks");
    }
}
