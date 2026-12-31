package com.gta6.ifruit;

import java.nio.ByteBuffer;

public class ShareFramesTest {
    public static void main(String[] args) {
        ShareFrames fit = new ShareFrames(1080, 2400);
        if (fit.width != 460 || fit.height != 1024 || fit.left() != 26 || fit.top() != 0)
            throw new AssertionError("tall phone fit");
        if (fit.captureWidth != 920 || fit.captureHeight != 2048)
            throw new AssertionError("bounded GPU source");
        ShareFrames small = new ShareFrames(512, 1024);
        if (small.captureWidth != 512 || small.captureHeight != 1024)
            throw new AssertionError("native source");
        if (small.nextProjection(100) != 131 || small.nextProjection(131) != 164
                || small.nextProjection(164) != 197 || small.nextProjection(500) != 531)
            throw new AssertionError("early callback credit must be bounded");
        small.noteChange(0);
        if (small.period(349) != 33 || small.period(350) != 80 || small.period(2000) != 160)
            throw new AssertionError("GPU capture cadence");
        fit = new ShareFrames(1920, 1080);
        if (fit.width != 512 || fit.height != 288 || fit.left() != 0 || fit.top() != 368)
            throw new AssertionError("landscape letterbox");
        fit = new ShareFrames(1280, 1280);
        if (fit.width != 512 || fit.height != 512 || fit.top() != 256)
            throw new AssertionError("fold open");

        // Two rows, with padding only between rows. Changes to padding are not new frames.
        ByteBuffer src = ByteBuffer.wrap(new byte[]{1,2,3,4,5,6,7,8,0,0,0,0,9,10,11,12,13,14,15,16});
        ByteBuffer packed = ByteBuffer.allocateDirect(16);
        ShareFrames.pack(src, 12, 2, 2, packed);
        for (int i = 0; i < 16; ++i)
            if (packed.get(i) != i+1) throw new AssertionError("bad stride at " + i);
        if (!fit.changed(packed, 100) || packed.position() != 0) throw new AssertionError("first frame");
        src.put(9, (byte) 14);
        ShareFrames.pack(src, 12, 2, 2, packed);
        if (fit.changed(packed, 200)) throw new AssertionError("duplicate");
        if (fit.period(100) >= fit.period(1000) || fit.period(1000) >= fit.period(5000))
            throw new AssertionError("idle cadence");
        src.put(19, (byte) 22);
        ShareFrames.pack(src, 12, 2, 2, packed);
        if (!fit.changed(packed, 5001) || fit.period(5001) > 40)
            throw new AssertionError("resume motion");
        if (!fit.heartbeat(0)) throw new AssertionError("initial contact");
        fit.sent(512);
        if (fit.heartbeat(513) || !fit.heartbeat(1300)) throw new AssertionError("idle heartbeat");
        try {
            ShareFrames.pack(src, 13, 2, 2, packed);
            throw new AssertionError("truncated row");
        } catch (IllegalArgumentException expected) {}
        // Separate position/limit calls must not mutate the encoder's buffer on Android.
        ByteBuffer input = ByteBuffer.allocateDirect(24);
        for (int i = 0; i < input.capacity(); i++) input.put((byte)i);
        input.position(3);
        input.limit(23);
        ByteBuffer plane = input.asReadOnlyBuffer();
        for (int stride : new int[]{8, 12}) {
            ShareFrames.pack(plane, stride, 2, 2, packed);
            if (plane.position() != 3 || plane.limit() != 23 || packed.remaining() != 16)
                throw new AssertionError("frame packing changed input bounds");
            for (int i = 0; i < 16; i++) {
                int expected = 3 + (i / 8)*stride + i%8;
                if (packed.get(i) != expected) throw new AssertionError("row offset changed");
            }
        }
        System.out.println("Screen sharing frame layout, motion and heartbeat passed");
    }
}
