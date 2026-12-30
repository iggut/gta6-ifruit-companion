package com.gta6.ifruit;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.List;
import java.util.TreeMap;
import java.util.zip.GZIPInputStream;

/** Replay the timed dashboard fields from vehicle changes and live navigation. */
public class DriveTraceTest {
    private static final Path DOCS = Path.of("../../docs");

    private static double number(String field) {
        return field.isEmpty() ? Double.NaN : Double.parseDouble(field);
    }

    // Replay host polling times as synthetic receipt times. This checks the wake
    // decision even with a viewer ready throughout, independently of Wi-Fi jitter.
    private static void mapClose(TreeMap<Integer, CompanionClient.Status> trace,
                                 int pulse, int stable, int visible) {
        PhoneSession session = new PhoneSession("", "", "");
        if (!trace.get(pulse).gameHooked || !trace.get(stable).gameHooked)
            throw new AssertionError("Missing ready transition " + pulse);
        for (var sample : trace.subMap(pulse - 1000, true, visible, false).entrySet()) {
            int t = sample.getKey();
            CompanionClient.Status s = sample.getValue();
            if (!s.waitingDrive() || s.driveDeadline() <= t)
                throw new AssertionError("Missing guidance before wake " + t);
            if (session.needsWake(s, t)) {
                if (t < stable + 350 || session.wakeSent)
                    throw new AssertionError("Premature or repeated wake " + t);
                session.wakeSent = true;
            }
        }
        if (!session.wakeSent) throw new AssertionError("No wake before " + visible);
    }

    // Vodka stops publishing navigation on the map. The old reading must
    // expire. A cold launch after that has no fresh vehicle to debounce.
    private static void vodkaRestart(TreeMap<Integer, CompanionClient.Status> trace,
                                     int paused, int expired, int restart, int ready) {
        var before = trace.get(paused);
        if (before.gameHooked || before.driveDeadline() < trace.lowerKey(expired)
                || before.driveDeadline() > expired || trace.get(expired).drive != null)
            throw new AssertionError("Unexpected vehicle expiry at " + expired);
        PhoneSession cold = new PhoneSession("", "", "");
        for (var s : trace.subMap(restart, true, ready, false).values()) {
            if (s.drive != null || s.gameHooked || cold.needsWake(s, s.receivedAt))
                throw new AssertionError("Stale route or early wake at " + s.receivedAt);
        }
        var resumed = trace.get(ready);
        if (resumed.driveDeadline() <= ready || !cold.needsWake(resumed, ready))
            throw new AssertionError("Cold launch missed the first ready snapshot at " + ready);
    }

    private static TreeMap<Integer, CompanionClient.Status> readings(String run) throws IOException {
        TreeMap<Integer, CompanionClient.Status> result = new TreeMap<>();
        Path path = DOCS.resolve("drive-" + run + ".csv.gz");
        try (BufferedReader in = new BufferedReader(new InputStreamReader(
                new GZIPInputStream(Files.newInputStream(path)), StandardCharsets.UTF_8))) {
            if (!("t_ms,rtt_ms,hooked,dashboard,remaining_ms,visible,vehicle,vehicle_mps,"
                    + "ground_mps,distance,bearing,road_m,turn,turn_m").equals(in.readLine()))
                throw new AssertionError(path);
            String line;
            while ((line = in.readLine()) != null) {
                // Fixed fixture schema, numeric fields and an optional maneuver token.
                String[] f = line.split(",", -1);
                if (!f[3].equals("1") || !f[5].equals("0")) continue;
                int t = Integer.parseInt(f[0]);
                CompanionClient.Status s = new CompanionClient.Status();
                s.gameHooked = f[2].equals("1");
                s.viewer = s.batchInput = s.driveCapable = true;
                s.receivedAt = t;
                if (f[6].equals("1")) {
                    int ttl = Integer.parseInt(f[4]);
                    if (ttl <= 0 || ttl > 3000) throw new AssertionError(line);
                    s.drive = new Handset.Drive(number(f[9]), number(f[10]), number(f[8]),
                            ttl, number(f[7]), number(f[11]), f[12], number(f[13]));
                } else if (!f[6].equals("0")) throw new AssertionError(line);
                result.put(t, s);
            }
        }
        if (run.equals("wait-pg")) {
            mapClose(result, 227546, 228820, 229547);
            mapClose(result, 267923, 269198, 269743);
            mapClose(result, 308565, 309834, 310561);
            mapClose(result, 362705, 363978, 364704);
        }
        if (run.equals("wait-vod")) {
            vodkaRestart(result, 266315, 269224, 279677, 282698);
            vodkaRestart(result, 372198, 375111, 387714, 390797);
        }
        return result;
    }

    private static String label(CompanionClient.Status s, boolean miles) {
        return s.drive == null ? "" : new Handset.Drive.Display(s.drive, miles).description;
    }

    private static void replay(String run, String game, int labels, int crops) throws IOException {
        replay(run, game, labels, crops, labels, crops);
    }

    private static void replay(String run, String game, int foldLabels, int foldCrops,
                               int redLabels, int redCrops) throws IOException {
        List<String> observations = Files.readAllLines(DOCS.resolve("drive-" + run + "-screens.csv"));
        var trace = readings(run + "-" + game);
        boolean hasUnits = observations.get(0).endsWith(",units,dashboard");
        for (String device : List.of("Fold7", "REDMAGIC")) {
            HashSet<String> seen = new HashSet<>();
            int descriptions = 0, images = 0, mismatches = 0;
            for (String row : observations) {
                // Only the last field can contain commas (direct waypoint bearings).
                String[] f = row.split(",", hasUnits ? 8 : 7);
                if (!f[0].equals(game) || !f[2].equals(device)) continue;
                boolean miles = hasUnits && f[6].equals("mi");
                if (hasUnits && !miles && !f[6].equals("km")) throw new AssertionError(row);
                String field = f[f.length - 1];
                String expectedLabel = field.startsWith("\"") && field.endsWith("\"")
                        ? field.substring(1, field.length() - 1) : field;
                if (!seen.add(f[1])) throw new AssertionError("Duplicate trial " + row);
                int start = Integer.parseInt(f[4]), end = Integer.parseInt(f[5]);
                // A capture can straddle updates. Only count polls inside its own window.
                var window = trace.subMap(start, true, end, true);
                if (window.isEmpty()) throw new AssertionError("Missing host data for " + row);
                if (f[3].equals("accessibility")) descriptions++;
                else if (f[3].equals("crop")) images++;
                else throw new AssertionError(row);

                boolean matches = window.values().stream().anyMatch(s -> expectedLabel.equals(label(s, miles)));

                // Preserve the three observed discrepancies without widening other windows.
                if (run.equals("fold") && f[1].equals("pairing-map")) {
                    if (!expectedLabel.isEmpty() || !window.values().stream().allMatch(
                            s -> "0 kilometres per hour. Set a waypoint".equals(label(s, miles))))
                        throw new AssertionError("Unexpected initial pairing state " + row);
                    mismatches++;
                } else if (run.equals("fold") && f[1].equals("next") && device.equals("REDMAGIC")) {
                    if (!expectedLabel.equals("32 kilometres per hour. Set a waypoint")
                            || !expectedLabel.equals(label(trace.lowerEntry(start).getValue(), miles))
                            || matches)
                        throw new AssertionError("Expected the preceding speed only for " + row);
                    mismatches++;
                } else if (!matches) {
                    throw new AssertionError("No matching dashboard during " + row);
                }
            }
            int expected = run.equals("fold") ? (device.equals("REDMAGIC") ? 2 : 1) : 0;
            int labels = device.equals("Fold7") ? foldLabels : redLabels;
            int crops = device.equals("Fold7") ? foldCrops : redCrops;
            if (descriptions != labels || images != crops || mismatches != expected)
                throw new AssertionError("Incomplete observations for " + run + " " + game + " " + device);
        }
    }

    public static void main(String[] args) throws IOException {
        replay("switch", "pg", 10, 3);
        replay("switch", "vod", 12, 5);
        replay("fold", "pg", 24, 3);
        replay("wait", "pg", 10, 0);
        replay("wait", "vod", 52, 0);
        replay("trap", "pg", 4, 14, 3, 10);
        System.out.println("Drive replay verified 266 in-window matches and 3 documented differences");
    }
}
