package com.gta6.ifruit;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.media.SoundPool;
import android.os.SystemClock;
import android.util.Log;
import android.view.View;

import java.util.HashMap;

/** Short, local, one-shot effects. Playback never requests focus or changes the user's volume. */
final class PhoneAudio {
    private static final String TAG = "iFruitAudio";
    private final PhoneSound.Gate gate = new PhoneSound.Gate();
    private final HashMap<String, Integer> clips = new HashMap<>();
    private final View window;
    private final AudioManager audio;
    private SoundPool pool;
    private int navigation, alert;

    PhoneAudio(View window) {
        this.window = window;
        audio = window.getContext().getSystemService(AudioManager.class);
    }

    void enable(boolean enabled) {
        if (!enabled) {
            release();
        } else if (pool == null && audio != null) {
            try {
                AudioAttributes attributes = new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build();
                pool = new SoundPool.Builder().setAudioAttributes(attributes).setMaxStreams(2).build();
                Context context = window.getContext();
                clips.put("move", pool.load(context, R.raw.phone_move, 1));
                clips.put("select", pool.load(context, R.raw.phone_select, 1));
                clips.put("back", pool.load(context, R.raw.phone_back, 1));
                clips.put("message", pool.load(context, R.raw.phone_message, 1));
                clips.put("ring", pool.load(context, R.raw.phone_ring, 1));
                clips.put("end", pool.load(context, R.raw.phone_end, 1));
            } catch (RuntimeException unavailable) {
                // Keep the phone usable on devices without a working audio service.
                release();
            }
        }
    }

    void listen(WsClient owner, boolean standby) {
        gate.listen(owner, standby);
    }

    void stop(WsClient owner) {
        gate.stop(owner);
    }

    void silence() {
        if (pool != null) {
            if (alert != 0) pool.stop(alert);
            if (navigation != 0) pool.stop(navigation);
        }
        alert = navigation = 0;
    }

    void release() {
        if (pool != null) pool.release();
        pool = null;
        alert = navigation = 0;
        clips.clear();
    }

    // Called by the socket reader. Never queue a sound across a pause,
    // disconnect or a slow UI thread. SoundPool drops unloaded clips.
    void receive(WsClient owner, PhoneSound event) {
        long received = SystemClock.elapsedRealtime();
        window.post(() -> {
            boolean active = pool != null && owner.isOpen() && window.hasWindowFocus();
            if (!gate.accept(owner, event, SystemClock.elapsedRealtime() - received, active)) return;
            try {
                if (audio.getRingerMode() != AudioManager.RINGER_MODE_NORMAL
                        || audio.isStreamMute(AudioManager.STREAM_MUSIC)
                        || audio.getStreamVolume(AudioManager.STREAM_MUSIC) == 0) return;
                int clip = clips.getOrDefault(event.cue, 0);
                if (clip == 0) return;
                int previous = event.alert ? alert : navigation;
                if (previous != 0) pool.stop(previous);
                int playing = pool.play(clip, 1f, 1f, event.alert ? 2 : 1, 0, 1f);
                if (event.alert) alert = playing;
                else navigation = playing;
                if (playing != 0 && Log.isLoggable(TAG, Log.DEBUG))
                    Log.d(TAG, "played " + event.cue);
            } catch (RuntimeException unavailable) {
                release();
            }
        });
    }
}
