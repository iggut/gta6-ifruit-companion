package com.gta6.ifruit;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioTrack;
import android.os.Build;
import android.os.SystemClock;
import java.lang.reflect.Method;
import java.io.IOException;
import java.util.List;

/** One live story call audio output, owned by one playback worker. No capture or volume changes. */
final class StoryCallOutput implements AutoCloseable {
    private final AudioManager manager;
    private final int rate;
    private AudioTrack track;
    private Method routedDevices;
    private int outputId;
    private int routedDeviceType;

    StoryCallOutput(Context context, int rate) {
        manager = context.getSystemService(AudioManager.class);
        if (rate != 24000 && rate != 48000) throw new IllegalArgumentException("Unsupported rate");
        this.rate = rate;
    }

    int routedDeviceType() { return routedDeviceType; }

    void select(boolean speaker) throws IOException {
        close();
        if (manager == null) throw new IOException("No audio service");
        if (manager.getMode() != AudioManager.MODE_NORMAL) throw new IOException("Phone busy");
        int type = speaker ? AudioDeviceInfo.TYPE_BUILTIN_SPEAKER : AudioDeviceInfo.TYPE_BUILTIN_EARPIECE;
        for (AudioDeviceInfo device : manager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) {
            if (device.getType() != type) continue;
            outputId = device.getId();
            int min = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT);
            if (min <= 0) throw new IOException("PCM unsupported");
            track = new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                    .setAudioFormat(new AudioFormat.Builder().setSampleRate(rate)
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                    .setBufferSizeInBytes(Math.max(min, rate / 10))
                    .setTransferMode(AudioTrack.MODE_STREAM).build();
            boolean ready = false;
            try {
                // The project builds against SDK 35. Android 16 can report
                // simultaneous destinations. Refuse duplicated voice output.
                if (Build.VERSION.SDK_INT >= 36) {
                    try { routedDevices = AudioTrack.class.getMethod("getRoutedDevices"); }
                    catch (NoSuchMethodException e) { throw new IOException("Cannot verify output", e); }
                }
                if (!track.setPreferredDevice(device)) throw new IOException("Route refused");
                track.play();
                // Prime silently. A preference alone does not establish the actual route.
                short[] silence = new short[rate / 100];
                long deadline = SystemClock.elapsedRealtime() + 1200;
                while (!Thread.currentThread().isInterrupted() && SystemClock.elapsedRealtime() < deadline) {
                    int n = track.write(silence, 0, silence.length, AudioTrack.WRITE_NON_BLOCKING);
                    if (n < 0) throw new IOException("Cannot prime output");
                    if (track.getPlaybackHeadPosition() > 0 && routed()) {
                        routedDeviceType = type;
                        ready = true;
                        return;
                    }
                    SystemClock.sleep(4);
                }
                throw new IOException("Selected route did not become active");
            } finally {
                if (!ready) close();
            }
        }
        throw new IOException("No built-in " + (speaker ? "speaker" : "earpiece"));
    }

    private boolean routed() {
        if (track == null || manager == null || manager.getMode() != AudioManager.MODE_NORMAL) return false;
        if (routedDevices != null) {
            try {
                List<?> devices = (List<?>) routedDevices.invoke(track);
                return devices != null && devices.size() == 1
                        && ((AudioDeviceInfo) devices.get(0)).getId() == outputId;
            } catch (ReflectiveOperationException e) {
                return false;
            }
        }
        AudioDeviceInfo device = track.getRoutedDevice();
        return device != null && device.getId() == outputId;
    }

    void write(short[] pcm) throws IOException {
        if (pcm.length == 0 || pcm.length > rate / 50) throw new IllegalArgumentException("Expected up to 20 ms");
        if (!routed() || track.write(pcm, 0, pcm.length, AudioTrack.WRITE_BLOCKING) != pcm.length || !routed()) {
            close();
            throw new IOException("Call audio route lost");
        }
    }

    @Override public void close() {
        routedDeviceType = 0;
        if (track == null) return;
        AudioTrack old = track;
        track = null;
        try { old.pause(); old.flush(); }
        finally { old.release(); }
    }
}
