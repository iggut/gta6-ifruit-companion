package com.gta6.ifruit;

public final class HapticPatternTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        require(!HapticPattern.canPlay(false, true, true), "disabled toggle silences haptics");
        require(!HapticPattern.canPlay(true, false, true), "missing vibrator silences haptics");
        require(!HapticPattern.canPlay(true, true, false), "silent ringer blocks alert haptics");
        require(HapticPattern.canPlay(true, true, true), "enabled + capable plays");

        for (HapticPattern.Cue cue : HapticPattern.Cue.values()) {
            HapticPattern.Recipe r = HapticPattern.recipe(cue);
            require(r.segments.length > 0, "segments required for " + cue);
            require(r.waveformTimings.length == r.waveformAmplitudes.length && r.waveformTimings.length >= 2,
                    "valid fallback waveform for " + cue);
            for (HapticPattern.Segment s : r.segments) {
                require(s.scale > 0f && s.scale <= 1f && s.delayMs >= 0, "bounded segment for " + cue);
            }
        }

        HapticPattern.AudioHapticEnvelope env = new HapticPattern.AudioHapticEnvelope();
        short[] silence = new short[480];
        require(env.processPcm16(silence) == 0f, "silence emits zero haptic");

        short[] pulse = new short[480];
        for (int i = 0; i < pulse.length; i++) {
            pulse[i] = (short) (Math.sin(i * 0.08) * 18000);
        }
        float peak = 0f;
        for (int f = 0; f < 4; f++) {
            peak = Math.max(peak, env.processPcm16(pulse));
        }
        require(peak > 0.1f && peak <= 1.0f, "bass pulse triggers bounded haptic: " + peak);
        float afterSilence = env.processPcm16(silence);
        require(afterSilence < peak, "release decays after silence");

        HapticPattern.AudioHapticEnvelope stream = new HapticPattern.AudioHapticEnvelope();
        require(stream.pulse(pulse, 0) > 0, "first voiced frame triggers a pulse");
        for (int ms = 20; ms < 80; ms += 20)
            require(stream.pulse(pulse, ms) == 0f, "pulse cadence has an 80 ms minimum gap");
        require(stream.pulse(pulse, 80) > 0, "next voiced pulse resumes after the cadence limit");
        for (int ms = 100; ms <= 500; ms += 20)
            require(stream.pulse(silence, ms) == 0f, "silence cannot turn envelope release into more pulses");
        require(stream.pulse(pulse, 600) > 0, "speech after silence reopens the gate");
        require(stream.pulse(silence, 1000) == 0f, "a playback stall discards old energy");
        short[] fullScale = new short[480];
        java.util.Arrays.fill(fullScale, Short.MAX_VALUE);
        require(stream.pulse(fullScale, 1020) > 0, "strong low-frequency energy is bounded");
        require(stream.pulse(silence, 1100) == 0f, "filter ringing cannot fire at the silence boundary");

        GpsPlan.Voice guidance = new GpsPlan.Voice(true);
        Handset.Drive approach = new Handset.Drive(450, 30, 12, 3500, 12, 250, "left", 120);
        Handset.Drive urgent = new Handset.Drive(370, 30, 12, 3500, 12, 160, "left", 30);
        require(HapticPattern.forNavigation(guidance.next(approach, 1000)) == HapticPattern.Cue.TURN_LEFT,
                "approaching left turn plays the left cue");
        require(guidance.next(urgent, 4000) == null, "the urgent stage does not repeat the same tactile cue");
        guidance.clear();
        Handset.Drive close = new Handset.Drive(370, 30, 12, 3500, 12, 160, "right", 30);
        require(HapticPattern.forNavigation(guidance.next(close, 5000)) == HapticPattern.Cue.TURN_RIGHT,
                "a route first seen near the turn still plays a cue");
        Handset.Drive arrival = new Handset.Drive(20, 30, 2, 3500, 2, 20, "", -1);
        require(HapticPattern.forNavigation(guidance.next(arrival, 6000)) == HapticPattern.Cue.ARRIVAL,
                "confirmed arrival has its own cue");
        require(guidance.next(arrival, 7000) == null, "arrival is emitted once for a stable pin");
        System.out.println("Haptic recipes, directional deduplication and PCM pulse limits passed");
    }
}
