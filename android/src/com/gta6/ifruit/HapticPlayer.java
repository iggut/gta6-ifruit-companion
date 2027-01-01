package com.gta6.ifruit;

import android.app.NotificationManager;
import android.content.Context;
import android.content.SharedPreferences;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.os.VibrationAttributes;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.os.VibratorManager;
import android.view.View;

import java.util.EnumMap;
import java.util.concurrent.atomic.AtomicBoolean;

/** One vibrator owner for the app. Effects and preference changes run on the main thread. */
final class HapticPlayer {
    private static HapticPlayer instance;

    private enum Usage {
        TOUCH(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION, VibrationAttributes.USAGE_TOUCH),
        MESSAGE(AudioAttributes.USAGE_NOTIFICATION, VibrationAttributes.USAGE_NOTIFICATION),
        RING(AudioAttributes.USAGE_NOTIFICATION_RINGTONE, VibrationAttributes.USAGE_RINGTONE),
        AUDIO(AudioAttributes.USAGE_MEDIA, VibrationAttributes.USAGE_MEDIA);

        final AudioAttributes legacy;
        final int vibrationUsage;

        Usage(int audioUsage, int vibrationUsage) {
            legacy = new AudioAttributes.Builder().setUsage(audioUsage)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build();
            this.vibrationUsage = vibrationUsage;
        }
    }

    private static final class Effect {
        final VibrationEffect effect;
        final VibrationEffect fallback;
        final long durationMs;

        Effect(VibrationEffect effect, VibrationEffect fallback, long durationMs) {
            this.effect = effect;
            this.fallback = fallback;
            this.durationMs = durationMs;
        }
    }

    private final Context context;
    private final AudioManager audio;
    private final NotificationManager notifications;
    private final Vibrator vibrator;
    private final boolean amplitudeControl;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final EnumMap<HapticPattern.Cue, Effect> effects = new EnumMap<>(HapticPattern.Cue.class);
    private final SharedPreferences.OnSharedPreferenceChangeListener preferenceListener =
            (prefs, key) -> preferencesChanged();
    private volatile boolean audioEnabled;
    private CallAudio audioOwner;
    private long semanticUntil, audioUntil;

    static synchronized HapticPlayer get(Context context) {
        if (instance == null) instance = new HapticPlayer(context.getApplicationContext());
        return instance;
    }

    private HapticPlayer(Context context) {
        this.context = context;
        audio = context.getSystemService(AudioManager.class);
        notifications = context.getSystemService(NotificationManager.class);

        Vibrator found = null;
        boolean adjustable = false;
        try {
            if (Build.VERSION.SDK_INT >= 31) {
                VibratorManager manager = context.getSystemService(VibratorManager.class);
                if (manager != null) found = manager.getDefaultVibrator();
            } else found = context.getSystemService(Vibrator.class);
            if (found != null && found.hasVibrator()) adjustable = found.hasAmplitudeControl();
            else found = null;
        } catch (RuntimeException ignored) {
            found = null;
        }
        vibrator = found;
        amplitudeControl = adjustable;
        if (vibrator != null) {
            for (HapticPattern.Cue cue : HapticPattern.Cue.values()) {
                effects.put(cue, build(HapticPattern.recipe(cue)));
            }
        }
        preferencesChanged();
        context.getSharedPreferences("ifruit", Context.MODE_PRIVATE)
                .registerOnSharedPreferenceChangeListener(preferenceListener);
    }

    private Effect build(HapticPattern.Recipe recipe) {
        VibrationEffect fallback = amplitudeControl
                ? VibrationEffect.createWaveform(recipe.waveformTimings, recipe.waveformAmplitudes, -1)
                : VibrationEffect.createWaveform(recipe.waveformTimings, -1);
        long waveformDuration = 0;
        for (long time : recipe.waveformTimings) waveformDuration += time;
        // API 30 reports composition support for all primitives, even when
        // only some are playable. API 31 provides a real per-primitive query.
        if (Build.VERSION.SDK_INT >= 31) {
            try {
                int[] ids = new int[recipe.segments.length];
                for (int i = 0; i < ids.length; i++) ids[i] = recipe.segments[i].primitiveId;
                if (vibrator.areAllPrimitivesSupported(ids)) {
                    int[] durations = vibrator.getPrimitiveDurations(ids);
                    long duration = 0;
                    VibrationEffect.Composition composition = VibrationEffect.startComposition();
                    for (int i = 0; i < ids.length; i++) {
                        HapticPattern.Segment segment = recipe.segments[i];
                        composition.addPrimitive(segment.primitiveId, segment.scale, segment.delayMs);
                        duration += segment.delayMs + durations[i];
                    }
                    return new Effect(composition.compose(), fallback, Math.max(duration, waveformDuration));
                }
            } catch (RuntimeException ignored) {
                // Use the waveform if the service rejects capability queries or composition.
            }
        }
        return new Effect(fallback, fallback, waveformDuration);
    }

    private boolean allowed() {
        try {
            boolean ringerAllows = audio != null && notifications != null
                    && audio.getRingerMode() != AudioManager.RINGER_MODE_SILENT
                    && notifications.getCurrentInterruptionFilter() == NotificationManager.INTERRUPTION_FILTER_ALL;
            return HapticPattern.canPlay(Config.hapticsEnabled(context), vibrator != null, ringerAllows);
        } catch (RuntimeException ignored) {
            return false;
        }
    }

    private void preferencesChanged() {
        boolean enabled = Config.hapticsEnabled(context);
        audioEnabled = vibrator != null && enabled && Config.audioHapticsEnabled(context);
        long now = SystemClock.elapsedRealtime();
        if ((!enabled && now < semanticUntil) || (!audioEnabled && audioOwner != null && now < audioUntil)) {
            cancel();
        }
    }

    static boolean feedback(View view, int effect) {
        return get(view.getContext()).allowed() && view.performHapticFeedback(effect);
    }

    void play(HapticPattern.Cue cue) {
        if (!allowed()) return;
        Effect effect = effects.get(cue);
        Usage usage = cue == HapticPattern.Cue.CALL_PULSE ? Usage.RING
                : cue == HapticPattern.Cue.OFFER_URGENT ? Usage.MESSAGE : Usage.TOUCH;
        audioOwner = null;
        semanticUntil = SystemClock.elapsedRealtime() + effect.durationMs;
        if (!vibrate(effect.effect, usage) && effect.effect != effect.fallback)
            vibrate(effect.fallback, usage);
    }

    void message() {
        tap(75, Usage.MESSAGE);
    }

    void scan() {
        tap(45, Usage.TOUCH);
    }

    private void tap(int duration, Usage usage) {
        if (!allowed()) return;
        audioOwner = null;
        semanticUntil = SystemClock.elapsedRealtime() + duration;
        vibrate(VibrationEffect.createOneShot(duration, VibrationEffect.DEFAULT_AMPLITUDE), usage);
    }

    private boolean vibrate(VibrationEffect effect, Usage usage) {
        try {
            if (Build.VERSION.SDK_INT >= 33) {
                vibrator.vibrate(effect, VibrationAttributes.createForUsage(usage.vibrationUsage));
            } else vibrator.vibrate(effect, usage.legacy);
            return true;
        } catch (RuntimeException ignored) {
            return false;
        }
    }

    private void cancel() {
        audioOwner = null;
        semanticUntil = audioUntil = 0;
        try {
            if (vibrator != null) vibrator.cancel();
        } catch (RuntimeException ignored) { }
    }

    /** One stream per playback attempt. The audio thread only filters samples and queues pulses. */
    final class CallAudio {
        private final HapticPattern.AudioHapticEnvelope envelope = new HapticPattern.AudioHapticEnvelope();
        private final AtomicBoolean queued = new AtomicBoolean();
        private volatile boolean closed;
        private volatile int generation;

        void accept(short[] pcm, long playedAt) {
            if (!audioEnabled || closed) return;
            float amplitude = envelope.pulse(pcm, playedAt);
            if (amplitude == 0 || !queued.compareAndSet(false, true)) return;
            int playbackGeneration = generation;
            main.post(() -> {
                queued.set(false);
                long now = SystemClock.elapsedRealtime();
                if (closed || generation != playbackGeneration || !audioEnabled || now - playedAt > 60
                        || now < semanticUntil || !allowed()) return;
                int level = amplitudeControl ? Math.max(1, Math.round(amplitude * 140))
                        : VibrationEffect.DEFAULT_AMPLITUDE;
                if (vibrate(VibrationEffect.createOneShot(24, level), Usage.AUDIO)) {
                    audioOwner = this;
                    audioUntil = now + 24;
                }
            });
        }

        void rerouting() {
            generation++;
            envelope.reset();
            main.post(this::cancelOwned);
        }

        void close() {
            closed = true;
            if (Looper.myLooper() == main.getLooper()) cancelOwned();
            else main.post(this::cancelOwned);
        }

        private void cancelOwned() {
            if (audioOwner != this) return;
            if (SystemClock.elapsedRealtime() < audioUntil) cancel();
            else audioOwner = null;
        }
    }
}
