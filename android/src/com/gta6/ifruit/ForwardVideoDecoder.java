package com.gta6.ifruit;

import android.graphics.Bitmap;
import android.graphics.Rect;
import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import android.util.Log;

import java.io.Closeable;
import java.io.IOException;
import java.nio.ByteBuffer;

/** Hardware/platform MediaCodec H.264 decoder for IFV1 forward video (P2, Java 11 / API 29+). */
final class ForwardVideoDecoder implements Closeable {
    private static final String TAG = "iFruitAVC";
    private static final int DEFAULT_WIDTH = 512;
    private static final int DEFAULT_HEIGHT = 1024;
    private static final long DEQUEUE_TIMEOUT_US = 25_000L;
    private static final int MAX_PIXELS = 4 * 1024 * 1024;

    final ForwardCodec.DecoderState state = new ForwardCodec.DecoderState(3);

    private MediaCodec codec;
    private final MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
    private int width = DEFAULT_WIDTH;
    private int height = DEFAULT_HEIGHT;
    private int[] argbBuf = new int[0];
    private byte[] yTmp = new byte[0];
    private byte[] uTmp = new byte[0];
    private byte[] vTmp = new byte[0];
    private int decodedCount;
    private boolean sawOutput;

    private static int clampByte(int v) {
        return v < 0 ? 0 : Math.min(255, v);
    }

    /**
     * Converts planar or semi-planar YUV 4:2:0 planes (I420, NV12, NV21, or padded hardware
     * strides) into packed ARGB_8888 pixels. Safe to run on plain desktop JVM for tests.
     */
    static void yuv420ToArgb(
            byte[] y, int yRowStride, int yPixelStride,
            byte[] u, int uRowStride, int uPixelStride,
            byte[] v, int vRowStride, int vPixelStride,
            int width, int height, int[] outArgb) {
        if (y == null || u == null || v == null || outArgb == null) return;
        if (width <= 0 || height <= 0 || outArgb.length < width * height) return;
        for (int row = 0; row < height; row++) {
            int yRow = row * yRowStride;
            int uvRow = row >>> 1;
            int uRow = uvRow * uRowStride;
            int vRow = uvRow * vRowStride;
            int outRow = row * width;
            for (int col = 0; col < width; col++) {
                int yIdx = yRow + col * yPixelStride;
                int uvCol = col >>> 1;
                int uIdx = uRow + uvCol * uPixelStride;
                int vIdx = vRow + uvCol * vPixelStride;
                if (yIdx < 0 || yIdx >= y.length || uIdx < 0 || uIdx >= u.length
                        || vIdx < 0 || vIdx >= v.length) {
                    outArgb[outRow + col] = 0xFF000000;
                    continue;
                }
                int yy = (y[yIdx] & 0xff) - 16;
                if (yy < 0) yy = 0;
                int uu = (u[uIdx] & 0xff) - 128;
                int vv = (v[vIdx] & 0xff) - 128;
                int y1192 = 1192 * yy + 512;
                int r = (y1192 + 1634 * vv) >> 10;
                int g = (y1192 - 833 * vv - 400 * uu) >> 10;
                int b = (y1192 + 2066 * uu) >> 10;
                outArgb[outRow + col] = 0xFF000000
                        | (clampByte(r) << 16)
                        | (clampByte(g) << 8)
                        | clampByte(b);
            }
        }
    }

    private boolean ensureCodec() {
        if (codec != null) return true;
        if (state.isFellBackToJpeg()) return false;
        try {
            MediaCodec dec = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);
            MediaFormat format = MediaFormat.createVideoFormat(
                    MediaFormat.MIMETYPE_VIDEO_AVC, width, height);
            format.setInteger(MediaFormat.KEY_COLOR_FORMAT,
                    MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
            dec.configure(format, null, null, 0);
            dec.start();
            codec = dec;
            sawOutput = false;
            Log.i(TAG, "Opened AVC decoder: " + dec.getName() + " (" + width + "x" + height + ")");
            return true;
        } catch (IOException | RuntimeException e) {
            Log.w(TAG, "AVC decoder init failed: " + e.getMessage());
            state.onDecodeError();
            close();
            return false;
        }
    }

    boolean isFellBackToJpeg() {
        return state.isFellBackToJpeg();
    }

    Bitmap decodeH264(byte[] annexB, int len, long ptsUs, boolean keyframe, Bitmap reusable) {
        if (annexB == null || len <= 0 || len > annexB.length) {
            state.onDecodeError();
            return null;
        }
        if (!ensureCodec()) return null;
        try {
            int inIdx = codec.dequeueInputBuffer(DEQUEUE_TIMEOUT_US);
            if (inIdx >= 0) {
                ByteBuffer inBuf = codec.getInputBuffer(inIdx);
                if (inBuf == null || inBuf.capacity() < len) {
                    codec.queueInputBuffer(inIdx, 0, 0, ptsUs, 0);
                    state.onDecodeError();
                    return null;
                }
                inBuf.clear();
                inBuf.put(annexB, 0, len);
                int flags = keyframe ? MediaCodec.BUFFER_FLAG_KEY_FRAME : 0;
                codec.queueInputBuffer(inIdx, 0, len, Math.max(0L, ptsUs), flags);
            } else {
                // Input temporarily full; wait on output without failing right away.
                state.onPacketLoss();
            }

            Bitmap latest = null;
            int maxDrain = sawOutput ? 2 : 8;
            for (int attempt = 0; attempt < maxDrain; attempt++) {
                long timeout = (attempt == 0 && !sawOutput) ? DEQUEUE_TIMEOUT_US : 2_000L;
                int outIdx = codec.dequeueOutputBuffer(info, timeout);
                if (outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    MediaFormat outFmt = codec.getOutputFormat();
                    int nw = outFmt.getInteger(MediaFormat.KEY_WIDTH);
                    int nh = outFmt.getInteger(MediaFormat.KEY_HEIGHT);
                    if (nw > 0 && nh > 0 && (long) nw * nh <= MAX_PIXELS) {
                        width = nw;
                        height = nh;
                    }
                    Log.i(TAG, "AVC output format: " + width + "x" + height);
                    continue;
                }
                if (outIdx < 0) {
                    if (latest != null || sawOutput) break;
                    continue;
                }
                Image image = null;
                try {
                    image = codec.getOutputImage(outIdx);
                    if (image != null) {
                        Bitmap bmp = imageToBitmap(image, reusable);
                        if (bmp != null) {
                            latest = bmp;
                            reusable = bmp;
                            sawOutput = true;
                            decodedCount++;
                            if (decodedCount == 1 || decodedCount % 30 == 0) {
                                Log.i(TAG, "Decoded AVC frames=" + decodedCount
                                        + " size=" + bmp.getWidth() + "x" + bmp.getHeight());
                            }
                        }
                    } else if (!sawOutput) {
                        Log.w(TAG, "getOutputImage returned null for outIdx=" + outIdx);
                    }
                } finally {
                    if (image != null) image.close();
                    codec.releaseOutputBuffer(outIdx, false);
                }
            }
            if (latest != null) {
                state.onDecodeSuccess();
            }
            return latest;
        } catch (RuntimeException e) {
            Log.w(TAG, "AVC decode error: " + e.getMessage());
            state.onDecodeError();
            if (state.isFellBackToJpeg()) {
                Log.w(TAG, "Falling back to MJPEG after repeated AVC errors");
                close();
            }
            return null;
        }
    }

    private static byte[] ensureBytes(byte[] buf, int needed) {
        return buf.length >= needed ? buf : new byte[needed];
    }

    private static void copyPlane(Image.Plane plane, int cropOffset, byte[] dst, int needed) {
        ByteBuffer src = plane.getBuffer().duplicate();
        src.position(Math.max(0, Math.min(src.capacity(), cropOffset)));
        int count = Math.min(needed, src.remaining());
        src.get(dst, 0, count);
    }

    private Bitmap imageToBitmap(Image image, Bitmap reusable) {
        Rect crop = image.getCropRect();
        int w = crop != null && crop.width() > 0 ? crop.width() : image.getWidth();
        int h = crop != null && crop.height() > 0 ? crop.height() : image.getHeight();
        if (w <= 0 || h <= 0 || (long) w * h > MAX_PIXELS) return null;
        Image.Plane[] planes = image.getPlanes();
        if (planes == null || planes.length < 3) return null;

        int cropLeft = crop != null ? crop.left : 0;
        int cropTop = crop != null ? crop.top : 0;

        int yRowStride = planes[0].getRowStride();
        int yPixelStride = planes[0].getPixelStride();
        int uRowStride = planes[1].getRowStride();
        int uPixelStride = planes[1].getPixelStride();
        int vRowStride = planes[2].getRowStride();
        int vPixelStride = planes[2].getPixelStride();

        int yOff = cropTop * yRowStride + cropLeft * yPixelStride;
        int uvOffU = (cropTop >>> 1) * uRowStride + (cropLeft >>> 1) * uPixelStride;
        int uvOffV = (cropTop >>> 1) * vRowStride + (cropLeft >>> 1) * vPixelStride;

        int yNeed = Math.max(0, (h - 1) * yRowStride + (w - 1) * yPixelStride + 1);
        int uvH = (h + 1) >>> 1;
        int uvW = (w + 1) >>> 1;
        int uNeed = Math.max(0, (uvH - 1) * uRowStride + (uvW - 1) * uPixelStride + 1);
        int vNeed = Math.max(0, (uvH - 1) * vRowStride + (uvW - 1) * vPixelStride + 1);

        yTmp = ensureBytes(yTmp, yNeed);
        uTmp = ensureBytes(uTmp, uNeed);
        vTmp = ensureBytes(vTmp, vNeed);
        copyPlane(planes[0], yOff, yTmp, yNeed);
        copyPlane(planes[1], uvOffU, uTmp, uNeed);
        copyPlane(planes[2], uvOffV, vTmp, vNeed);

        int pixels = w * h;
        if (argbBuf.length < pixels) argbBuf = new int[pixels];
        yuv420ToArgb(yTmp, yRowStride, yPixelStride,
                uTmp, uRowStride, uPixelStride,
                vTmp, vRowStride, vPixelStride,
                w, h, argbBuf);

        Bitmap out;
        if (reusable != null && reusable.isMutable()
                && reusable.getWidth() == w && reusable.getHeight() == h) {
            out = reusable;
        } else {
            out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        }
        out.setPixels(argbBuf, 0, w, 0, 0, w, h);
        return out;
    }

    @Override
    public void close() {
        MediaCodec dec = codec;
        codec = null;
        if (dec != null) {
            try { dec.stop(); } catch (RuntimeException ignored) {}
            try { dec.release(); } catch (RuntimeException ignored) {}
        }
    }
}
