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
    }
}
