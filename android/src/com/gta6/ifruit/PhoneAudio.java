package com.gta6.ifruit;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.media.SoundPool;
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
    // Allow one navigation, outgoing call, incoming call and text effect at once.
    private final int[] streams = new int[PhoneSound.Channel.values().length];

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
                pool = new SoundPool.Builder().setAudioAttributes(attributes).setMaxStreams(streams.length).build();
                Context context = window.getContext();
                clips.put("move", pool.load(context, R.raw.phone_move, 1));
                clips.put("select", pool.load(context, R.raw.phone_select, 1));
                clips.put("back", pool.load(context, R.raw.phone_back, 1));
                clips.put("message", pool.load(context, R.raw.phone_message, 1));
                clips.put("ring", pool.load(context, R.raw.phone_ring, 1));
                clips.put("end", pool.load(context, R.raw.phone_end, 1));
                clips.put("ringback", pool.load(context, R.raw.phone_ringback, 1));
                clips.put("pickup", pool.load(context, R.raw.phone_pickup, 1));
                clips.put("hangup", clips.get("end"));
            } catch (RuntimeException unavailable) {
                // Keep the phone usable on devices without a working audio service.
                release();
            }
        }
    }

    void listen(WsClient owner, boolean standby) {
        gate.listen(owner, standby);
        if (standby) {
            stopStream(PhoneSound.Channel.NAVIGATION.ordinal());
            stopStream(PhoneSound.Channel.OUTGOING.ordinal());
        }
    }

    void stop(WsClient owner) {
        if (gate.stop(owner)) silence();
    }

    private void stopStream(int index) {
        if (pool != null && streams[index] != 0) pool.stop(streams[index]);
        streams[index] = 0;
    }

    void silence() {
        for (int i = 0; i < streams.length; i++) stopStream(i);
    }

    void release() {
        silence();
        if (pool != null) pool.release();
        pool = null;
        clips.clear();
    }

    // Called by the socket reader. Never queue a sound across a pause,
    // disconnect or a slow UI thread. SoundPool drops unloaded clips.
    void receive(WsClient owner, PhoneSound event) {
        window.post(() -> {
            boolean active = pool != null && owner.isOpen() && window.hasWindowFocus();
            if (!gate.accept(owner, event, PhoneSound.nowMs(), active)) return;
            try {
                if (event.stopsRing()) {
                    stopStream(PhoneSound.Channel.INCOMING.ordinal());
                    return;
                }
                if (audio.getRingerMode() != AudioManager.RINGER_MODE_NORMAL
                        || audio.isStreamMute(AudioManager.STREAM_MUSIC)
                        || audio.getStreamVolume(AudioManager.STREAM_MUSIC) == 0) {
                    silence();
                    return;
                }
                int clip = clips.getOrDefault(event.cue, 0);
                if (clip == 0) return;
                int channel = event.channel.ordinal();
                stopStream(channel);
                int priority = event.channel.alert() ? 2 : 1;
                int playing = pool.play(clip, 1f, 1f, priority, 0, 1f);
                streams[channel] = playing;
                if (playing != 0 && Log.isLoggable(TAG, Log.DEBUG))
                    Log.d(TAG, "played " + event.cue);
            } catch (RuntimeException unavailable) {
                release();
            }
        });
    }
}
