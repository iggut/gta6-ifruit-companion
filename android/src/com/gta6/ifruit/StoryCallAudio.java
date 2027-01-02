package com.gta6.ifruit;

import android.content.Context;
import android.os.Process;
import android.os.SystemClock;
import java.io.IOException;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Real-time 24 kHz mono PCM16 playback engine for IFCA story phone call audio packets.
 * Uses a bounded jitter buffer (2 frames prebuffer, 6 frames cap = 120 ms max latency),
 * supports live Earpiece <-> Speaker switching, and fails open immediately on route loss.
 */
final class StoryCallAudio {
    static final int SAMPLE_RATE = 24_000;
    static final int HEADER_LEN = 12;
    static final int MAX_SAMPLES = SAMPLE_RATE / 50;
    static final int FLAG_HAS_SPEECH = 1;
    private static final int PREBUFFER_FRAMES = 2;
    private static final int MAX_QUEUE_FRAMES = 6;

    interface Listener {
        void selected(StoryCallAudio source);
        void failed(StoryCallAudio source, String reason);
    }

    static final class Packet {
        final int callId;
        final int seq;
        final int flags;
        final short[] pcm;

        private Packet(int callId, int seq, int flags, short[] pcm) {
            this.callId = callId;
            this.seq = seq;
            this.flags = flags;
            this.pcm = pcm;
        }

        static Packet parse(byte[] raw) {
            if (!isIfca(raw)) return null;
            int pcmBytes = raw.length - HEADER_LEN;
            if ((pcmBytes & 1) != 0) return null;
            int count = pcmBytes / 2;
            if (count <= 0 || count > MAX_SAMPLES) return null;
            int callId = (raw[4] & 0xff) | ((raw[5] & 0xff) << 8)
                    | ((raw[6] & 0xff) << 16) | ((raw[7] & 0xff) << 24);
            int seq = (raw[8] & 0xff) | ((raw[9] & 0xff) << 8);
            int flags = (raw[10] & 0xff) | ((raw[11] & 0xff) << 8);
            if (callId <= 0 || (flags & ~FLAG_HAS_SPEECH) != 0) return null;
            short[] pcm = new short[count];
            for (int i = 0; i < count; i++) {
                int off = HEADER_LEN + i * 2;
                pcm[i] = (short) ((raw[off] & 0xff) | (raw[off + 1] << 8));
            }
            return new Packet(callId, seq, flags, pcm);
        }
    }

    static boolean isIfca(byte[] payload) {
        return payload != null && payload.length >= HEADER_LEN
                && payload[0] == 'I' && payload[1] == 'F'
                && payload[2] == 'C' && payload[3] == 'A';
    }

    static final class JitterQueue {
        private final ArrayBlockingQueue<Packet> q = new ArrayBlockingQueue<>(MAX_QUEUE_FRAMES);
        final AtomicLong dropped = new AtomicLong();

        boolean offer(Packet p) {
            if (p == null) return false;
            while (!q.offer(p)) {
                if (q.poll() != null) dropped.incrementAndGet();
            }
            return true;
        }

        int size() { return q.size(); }

        Packet poll(long timeoutMs) throws InterruptedException {
            return q.poll(timeoutMs, TimeUnit.MILLISECONDS);
        }

        void clear() { q.clear(); }
    }

    // Never renew a lease from a running thread alone. A dead output or a
    // stalled network must not be able to leave a conversation muted on PC.
    static final class Progress {
        private long lastAck;
        boolean advanced(long written, long lastWriteMs, long now) {
            if (written <= lastAck || now < lastWriteMs || now - lastWriteMs > 500) return false;
            lastAck = written;
            return true;
        }
    }

    private final Context appContext;
    private final Listener listener;
    private final HapticPlayer.CallAudio haptics;
    private final int callId;
    private final JitterQueue queue = new JitterQueue();
    private final Thread worker = new Thread(this::loop, "ifruit-call-pcm");
    private volatile boolean stopped;
    private volatile boolean speaker;
    private volatile int route;
    private volatile long written, lastWriteMs;
    private final Progress progress = new Progress();

    // One worker per attempt. A blocked write from a retired call cannot
    // consume a new call's queue or report a route change for the wrong call.
    StoryCallAudio(Context appContext, int callId, boolean speaker, Listener listener) {
        this.appContext = appContext;
        this.listener = listener;
        this.callId = callId;
        this.speaker = speaker;
        haptics = HapticPlayer.get(appContext).new CallAudio();
    }

    void start() { worker.start(); }
    void setSpeaker(boolean enabled) { speaker = enabled; }
    int routedType() { return route; }
    boolean advanced(long now) {
        return !stopped && route != 0 && progress.advanced(written, lastWriteMs, now);
    }

    void enqueue(byte[] raw) {
        Packet pkt = Packet.parse(raw);
        if (!stopped && pkt != null && pkt.callId == callId) queue.offer(pkt);
    }

    void stop() {
        stopped = true;
        haptics.close();
        worker.interrupt();
        queue.clear();
    }

    private void loop() {
        try (StoryCallOutput out = new StoryCallOutput(appContext, SAMPLE_RATE)) {
            Process.setThreadPriority(Process.THREAD_PRIORITY_AUDIO);
            boolean selected = false;
            boolean buffered = false;
            while (!stopped) {
                if (route == 0 || speaker != selected) {
                    haptics.rerouting();
                    route = 0;
                    selected = speaker;
                    out.select(selected);
                    if (stopped) break;
                    route = out.routedDeviceType();
                    listener.selected(this);
                    buffered = false;
                }
                if (!buffered && queue.size() < PREBUFFER_FRAMES) {
                    Thread.sleep(8);
                    continue;
                }
                Packet pkt = queue.poll(40);
                buffered = pkt != null;
                if (pkt == null || stopped || selected != speaker) continue;
                out.write(pkt.pcm);
                lastWriteMs = SystemClock.elapsedRealtime();
                written++;
                if (!stopped && selected == speaker) haptics.accept(pkt.pcm, lastWriteMs);
            }
        } catch (InterruptedException ignored) {
            // Normal shutdown.
        } catch (IOException | RuntimeException error) {
            if (!stopped) listener.failed(this, error.getMessage());
        } finally {
            haptics.close();
            route = 0;
        }
    }
}
