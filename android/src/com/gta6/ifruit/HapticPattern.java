package com.gta6.ifruit;

/** Semantic tactile recipes and optional PCM16 audio-to-haptics envelope (P7). */
final class HapticPattern {
    // Matches Android API 30 VibrationEffect.Composition primitive IDs.
    static final int PRIMITIVE_CLICK = 1;
    static final int PRIMITIVE_THUD = 2;
    static final int PRIMITIVE_QUICK_RISE = 4;
    static final int PRIMITIVE_TICK = 7;
    static final int PRIMITIVE_LOW_TICK = 8;

    enum Cue {
        UNLOCK_DETENT,
        SHUTTER_CLICK,
        TURN_LEFT,
        TURN_RIGHT,
        ARRIVAL,
        OFFER_URGENT,
        CALL_PULSE
    }

    static final class Segment {
        final int delayMs;
        final int primitiveId;
        final float scale;

        Segment(int delayMs, int primitiveId, float scale) {
            this.delayMs = delayMs;
            this.primitiveId = primitiveId;
            this.scale = scale;
        }
    }

    static final class Recipe {
        final Segment[] segments;
        final long[] waveformTimings;
        final int[] waveformAmplitudes;

        Recipe(Segment[] segments, long[] waveformTimings, int[] waveformAmplitudes) {
            this.segments = segments;
            this.waveformTimings = waveformTimings;
            this.waveformAmplitudes = waveformAmplitudes;
        }
    }

    /** 1-pole low-pass + RMS + hysteresis envelope over 20 ms 24 kHz PCM16 frames. */
    static final class AudioHapticEnvelope {
        private float lpState;
        private float envelope;
        private boolean gateOpen;
        private long lastFrame = -1;
        private long lastPulse = -1;

        void reset() {
            lpState = envelope = 0;
            gateOpen = false;
            lastFrame = lastPulse = -1;
        }

        float pulse(short[] samples, long timeMs) {
            if (lastFrame >= 0 && (timeMs < lastFrame || timeMs - lastFrame > 120)) reset();
            lastFrame = timeMs;
            float level = processPcm16(samples);
            if (!gateOpen || level < .025f || (lastPulse >= 0 && timeMs - lastPulse < 80)) return 0;
            lastPulse = timeMs;
            return level;
        }

        float processPcm16(short[] samples) {
            if (samples == null || samples.length == 0) {
                gateOpen = false;
                lpState = 0;
                envelope *= 0.6f;
                return envelope < 0.01f ? 0f : envelope;
            }
            double sumSq = 0.0;
            int signal = 0;
            for (short s : samples) {
                signal |= s;
                float x = s / 32768f;
                lpState += 0.12f * (x - lpState);
                sumSq += lpState * lpState;
            }
            if (signal == 0) lpState = 0;
            float rms = signal == 0 ? 0f : (float) Math.sqrt(sumSq / samples.length);
            if (!gateOpen && rms >= 0.045f) gateOpen = true;
            else if (gateOpen && rms < 0.025f) gateOpen = false;
            float target = gateOpen ? Math.min(1f, (rms - 0.02f) * 3.5f) : 0f;
            float coeff = target > envelope ? 0.55f : 0.25f;
            envelope += coeff * (target - envelope);
            if (envelope < 0.005f) envelope = 0f;
            return Math.min(1f, Math.max(0f, envelope));
        }
    }

    private HapticPattern() {}

    static boolean canPlay(boolean hapticsEnabled, boolean hasVibrator, boolean ringerAllows) {
        return hapticsEnabled && hasVibrator && ringerAllows;
    }

    static Cue forNavigation(GpsPlan.Cue cue) {
        if (cue == null) return null;
        switch (cue) {
            case LEFT:
            case LEFT_SOON:
            case KEEP_LEFT:
            case KEEP_LEFT_SOON: return Cue.TURN_LEFT;
            case RIGHT:
            case RIGHT_SOON:
            case KEEP_RIGHT:
            case KEEP_RIGHT_SOON: return Cue.TURN_RIGHT;
            case ARRIVED: return Cue.ARRIVAL;
            default: return null;
        }
    }

    static Recipe recipe(Cue cue) {
        switch (cue) {
            case UNLOCK_DETENT:
                return new Recipe(
                        new Segment[] {
                            new Segment(0, PRIMITIVE_TICK, 0.7f),
                            new Segment(35, PRIMITIVE_CLICK, 1.0f)
                        },
                        new long[] {0, 12, 35, 22},
                        new int[] {0, 170, 0, 255});
            case SHUTTER_CLICK:
                return new Recipe(
                        new Segment[] {
                            new Segment(0, PRIMITIVE_CLICK, 0.9f),
                            new Segment(28, PRIMITIVE_THUD, 0.45f)
                        },
                        new long[] {0, 18, 28, 12},
                        new int[] {0, 230, 0, 120});
            case TURN_LEFT:
                return new Recipe(
                        new Segment[] {
                            new Segment(0, PRIMITIVE_TICK, 0.65f),
                            new Segment(65, PRIMITIVE_TICK, 0.65f)
                        },
                        new long[] {0, 14, 65, 14},
                        new int[] {0, 165, 0, 165});
            case TURN_RIGHT:
                return new Recipe(
                        new Segment[] {
                            new Segment(0, PRIMITIVE_TICK, 0.45f),
                            new Segment(80, PRIMITIVE_CLICK, 0.85f)
                        },
                        new long[] {0, 10, 80, 26},
                        new int[] {0, 115, 0, 220});
            case ARRIVAL:
                return new Recipe(
                        new Segment[] {
                            new Segment(0, PRIMITIVE_CLICK, 0.85f),
                            new Segment(60, PRIMITIVE_CLICK, 0.85f),
                            new Segment(60, PRIMITIVE_LOW_TICK, 0.65f)
                        },
                        new long[] {0, 20, 60, 20, 60, 15},
                        new int[] {0, 215, 0, 215, 0, 160});
            case OFFER_URGENT:
                return new Recipe(
                        new Segment[] {
                            new Segment(0, PRIMITIVE_QUICK_RISE, 0.8f),
                            new Segment(55, PRIMITIVE_CLICK, 0.95f)
                        },
                        new long[] {0, 35, 55, 35},
                        new int[] {0, 200, 0, 240});
            case CALL_PULSE:
            default:
                return new Recipe(
                        new Segment[] {
                            new Segment(0, PRIMITIVE_LOW_TICK, 0.6f),
                            new Segment(140, PRIMITIVE_LOW_TICK, 0.6f)
                        },
                        new long[] {0, 40, 140, 40},
                        new int[] {0, 150, 0, 150});
        }
    }
}
