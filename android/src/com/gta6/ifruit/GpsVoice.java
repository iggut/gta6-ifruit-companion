package com.gta6.ifruit;

import android.content.Context;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.os.Handler;
import android.os.Looper;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
import android.speech.tts.Voice;
import android.util.Log;

import java.util.Locale;

import com.gta6.ifruit.GpsPlan.Cue;

/** One foreground GPS session. All decisions and player ownership stay on the UI thread. */
final class GpsVoice {
    private static final String TAG = "iFruitGPS";
    private static final AudioAttributes NAVIGATION = new AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_ASSISTANCE_NAVIGATION_GUIDANCE)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build();
    private final Handler main = new Handler(Looper.getMainLooper());
    private final GpsPlan.Voice guidance = new GpsPlan.Voice();
    private final Context context;
    private final AudioManager audio;
    private final boolean miles;
    private AudioFocusRequest focus;
    private TextToSpeech tts;
    private boolean ready, closed;
    private MediaPlayer player;
    private Cue live;
    private Handset.Drive reading;
    private String path;
    private long serial;
    private final Runnable startTimeout = this::fallback;
    private final Runnable endTimeout = () -> stop("timeout");

    GpsVoice(Context context, boolean miles) {
        this.context = context;
        this.miles = miles;
        audio = context.getSystemService(AudioManager.class);
        // Let users check output immediately, even before a route or an engine exists.
        play(Cue.ON, null);
        try {
            Intent intent = new Intent(TextToSpeech.Engine.INTENT_ACTION_TTS_SERVICE);
            if (!context.getPackageManager().queryIntentServices(intent, 0).isEmpty())
                tts = new TextToSpeech(context, result -> main.post(() -> configure(result)));
        } catch (RuntimeException ignored) {
            // The bundled player is independent of the system TTS service.
        }
    }

    private void configure(int result) {
        if (closed || tts == null || result != TextToSpeech.SUCCESS) return;
        try {
            // Never select a voice requiring a network connection or additional downloads.
            Voice chosen = null;
            for (Voice v : tts.getVoices()) {
                if (!"en".equals(v.getLocale().getLanguage()) || v.isNetworkConnectionRequired()
                        || v.getFeatures().contains(TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED)) continue;
                chosen = v;
                if (Locale.US.equals(v.getLocale())) break;
            }
            if (chosen == null || tts.setVoice(chosen) != TextToSpeech.SUCCESS
                    || tts.setAudioAttributes(NAVIGATION) != TextToSpeech.SUCCESS) return;
            ready = tts.setOnUtteranceProgressListener(new UtteranceProgressListener() {
                private void event(String id, Runnable action) {
                    main.post(() -> {
                        if (live != null && "system".equals(path) && Long.toString(serial).equals(id))
                            action.run();
                    });
                }
                @Override public void onStart(String id) { event(id, GpsVoice.this::started); }
                @Override public void onDone(String id) { event(id, () -> stop("done")); }
                @Override public void onError(String id) { event(id, GpsVoice.this::fallback); }
            }) == TextToSpeech.SUCCESS;
        } catch (RuntimeException ignored) {
            ready = false;
        }
    }

    void update(Handset.Drive current, boolean pinReset) {
        if (closed) return;
        if (pinReset) guidance.clear();
        if (live == Cue.ON) return;
        long at = PhoneSound.nowMs();
        if (live != null && (pinReset || current == null || current.direct < 0
                || (live == Cue.ARRIVED ? !guidance.stillArrived(current)
                : current.ahead > 250
                        || ("system".equals(path) && live.followingChanged(reading, current))
                        || (!guidance.sameTurn(current)
                        && !guidance.samePreview(current, at))))) stop("stale");
        Cue cue = guidance.next(current, at);
        if (cue != null) play(cue, current);
    }

    private void play(Cue cue, Handset.Drive sample) {
        stop("superseded");
        live = cue;
        reading = sample;
        path = ready ? "system" : "bundled";
        long id = ++serial;
        if (audio == null || audio.getMode() != AudioManager.MODE_NORMAL) {
            stop("call");
            return;
        }
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
                .setAudioAttributes(NAVIGATION)
                .setOnAudioFocusChangeListener(change -> {
                    if (change < 0 && serial == id) stop("focus-lost");
                }, main).build();
        if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            stop("focus-denied");
            return;
        }
        if (ready) {
            try {
                if (tts.speak(cue.speech(sample, miles), TextToSpeech.QUEUE_FLUSH, null, Long.toString(id))
                        == TextToSpeech.SUCCESS) {
                    main.postDelayed(startTimeout, 900);
                    return;
                }
            } catch (RuntimeException ignored) { }
            fallback();
        } else bundled();
    }

    private void fallback() {
        if (live == null || !"system".equals(path)) return;
        trace("fallback");
        ready = false;
        main.removeCallbacks(startTimeout);
        main.removeCallbacks(endTimeout);
        path = "bundled";
        tts.stop();
        bundled();
    }

    private void bundled() {
        try {
            MediaPlayer clip = MediaPlayer.create(context, resource(live), NAVIGATION, 0);
            if (clip != null) {
                player = clip;
                clip.setOnCompletionListener(p -> { if (player == p) stop("done"); });
                clip.setOnErrorListener((p, what, extra) -> {
                    if (player == p) stop("error");
                    return true;
                });
                clip.start();
                started();
                return;
            }
        } catch (RuntimeException ignored) { }
        stop("error");
    }

    private void started() {
        main.removeCallbacks(startTimeout);
        main.postDelayed(endTimeout, "system".equals(path) ? 7500 : 4000);
        trace("start");
    }

    private void stop(String reason) {
        if (live == null) return;
        trace(reason);
        live = null;
        reading = null;
        main.removeCallbacks(startTimeout);
        main.removeCallbacks(endTimeout);
        if (player != null) {
            player.release();
            player = null;
        }
        if ("system".equals(path) && !"done".equals(reason)) tts.stop();
        if (focus != null) {
            audio.abandonAudioFocusRequest(focus);
            focus = null;
        }
    }

    // Retain the spoken-turn history so a brief outage does not replay an instruction.
    void interrupt() { stop("stale"); }

    void close() {
        closed = true;
        stop("disabled");
        if (tts != null) {
            tts.shutdown();
            tts = null;
        }
    }

    private void trace(String event) {
        if (!Log.isLoggable(TAG, Log.DEBUG)) return;
        // Local phrase, relative distances and game speed only. No coordinates or identity.
        double metres = reading == null ? -1 : live == Cue.ARRIVED ? reading.direct : reading.ahead;
        String phrase = "system".equals(path) ? live.speech(reading, miles) : live.text;
        Log.d(TAG, String.format(Locale.ROOT, "%s path=%s cue=\"%s\" distance_m=%d speed_mps=%.1f route_m=%d",
                event, path, phrase, Math.round(metres), reading == null ? -1 : reading.speed,
                reading == null ? -1 : Math.round(reading.road)));
    }

    private static int resource(Cue cue) {
        switch (cue) {
            case ON: return R.raw.gps_on;
            case ARRIVED: return R.raw.gps_arrived;
            case LEFT: return R.raw.gps_left;
            case LEFT_SOON: return R.raw.gps_left_soon;
            case RIGHT: return R.raw.gps_right;
            case RIGHT_SOON: return R.raw.gps_right_soon;
            case KEEP_LEFT: return R.raw.gps_keep_left;
            case KEEP_LEFT_SOON: return R.raw.gps_keep_left_soon;
            case KEEP_RIGHT: return R.raw.gps_keep_right;
            case KEEP_RIGHT_SOON: return R.raw.gps_keep_right_soon;
            case U_TURN: return R.raw.gps_u_turn;
            case U_TURN_SOON: return R.raw.gps_u_turn_soon;
            default: throw new AssertionError(cue);
        }
    }
}
