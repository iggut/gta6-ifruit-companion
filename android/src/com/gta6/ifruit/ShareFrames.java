package com.gta6.ifruit;

import java.nio.ByteBuffer;
import java.util.zip.CRC32;

/** Fit both capture paths to the same fixed-size game texture. */
final class ShareFrames {
    static final int WIDTH = 512, HEIGHT = 1024;
    final int width, height, captureWidth, captureHeight;
    private final CRC32 crc = new CRC32();
    private long previous = -1, motion = -1, sent = -1;

    ShareFrames(int sourceWidth, int sourceHeight) {
        if (sourceWidth <= 0 || sourceHeight <= 0) throw new IllegalArgumentException("Empty display");
        double scale = Math.min((double) WIDTH / sourceWidth, (double) HEIGHT / sourceHeight);
        width = Math.max(2, (int)(sourceWidth * scale) & ~1);
        height = Math.max(2, (int)(sourceHeight * scale) & ~1);
        // Limit the producer to twice the fitted dimensions on each axis.
        // The external-texture shader does the final filtered downscale.
        int factor = sourceWidth >= 2 * width && sourceHeight >= 2 * height ? 2 : 1;
        captureWidth = factor * width;
        captureHeight = factor * height;
    }

    int left() { return (WIDTH - width) / 2; }
    int top() { return (HEIGHT - height) / 2; }

    // Some devices omit the padding after the last row. Never include padding in the pixels.
    static void pack(ByteBuffer source, int stride, int width, int height, ByteBuffer packed) {
        int row = width * 4;
        if (stride < row || source.remaining() < (long)(height - 1) * stride + row)
            throw new IllegalArgumentException("Incomplete RGBA plane");
        ByteBuffer pixels = source.duplicate();
        packed.clear();
        if (stride == row) {
            pixels.limit(pixels.position() + row * height);
            packed.put(pixels);
        } else {
            for (int y = 0; y < height; ++y) {
                int start = source.position() + y * stride;
                pixels.limit(start + row);
                pixels.position(start);
                packed.put(pixels);
            }
        }
        packed.flip();
    }

    boolean changed(ByteBuffer pixels, long now) {
        crc.reset();
        crc.update(pixels);
        pixels.rewind();
        long current = crc.getValue();
        if (current == previous) return false;
        previous = current;
        noteChange(now);
        return true;
    }

    // The GPU path has already compared every fitted pixel.
    void noteChange(long now) { motion = now; }

    // A 60 Hz compositor may bunch two callbacks together. Allow only
    // 2 ms of timer jitter before the 33 ms deadline and carry the
    // borrowed time into the next deadline, so sustained motion is still
    // limited to one picture per 33 ms. Never bank unused idle time.
    private long cadence;
    long nextProjection(long now) {
        cadence = Math.max(now, cadence) + 33;
        return cadence - 2;
    }

    int period(long now) {
        if (motion < 0 || now - motion < 350) return 33;
        return now - motion < 2000 ? 80 : 160;
    }

    boolean heartbeat(long now) { return sent < 0 || now - sent >= 650; }
    void sent(long now) { sent = now; }

    // A short menu transition should never pay codec startup cost.
    static final class Motion {
        private int consecutive;
        private long last, stillDeadline;
        private boolean disabled;

        boolean change(long now) {
            consecutive = now - last <= 120 ? Math.min(6, consecutive + 1) : 1;
            last = now;
            stillDeadline = 0;
            return !disabled && consecutive >= 6;
        }

        // If setup took two frame periods, encoding and upload can easily
        // exhaust the relay's 100 ms freshness allowance. Keep the encoder
        // ready for a new picture. If motion stopped, publish a JPEG soon.
        boolean deferFirst(long ready) {
            if (ready - last < 66) return false;
            stillDeadline = ready + 66;
            return true;
        }

        boolean idle(long now) {
            return stillDeadline != 0 ? now >= stillDeadline : now - last >= 400;
        }
        void failed() { disabled = true; }
    }
}
