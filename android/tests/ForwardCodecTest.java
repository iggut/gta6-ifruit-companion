package com.gta6.ifruit;

import java.util.Map;

public final class ForwardCodecTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    private static byte[] headerBytes(int flags, int codec, int route, long pts, int len) {
        byte[] b = new byte[ForwardCodec.HEADER_LEN];
        b[0] = 'I'; b[1] = 'F'; b[2] = 'V'; b[3] = '1';
        b[4] = (byte) (flags & 0xff);
        b[5] = (byte) ((flags >>> 8) & 0xff);
        b[6] = (byte) (codec & 0xff);
        b[8] = (byte) (route & 0xff);
        b[9] = (byte) ((route >>> 8) & 0xff);
        b[10] = (byte) ((route >>> 16) & 0xff);
        b[11] = (byte) ((route >>> 24) & 0xff);
        for (int i = 0; i < 8; i++) b[12 + i] = (byte) ((pts >>> (8 * i)) & 0xff);
        b[20] = (byte) (len & 0xff);
        b[21] = (byte) ((len >>> 8) & 0xff);
        b[22] = (byte) ((len >>> 16) & 0xff);
        b[23] = (byte) ((len >>> 24) & 0xff);
        return b;
    }

    public static void main(String[] args) {
        ForwardCodec.Header idr = ForwardCodec.parseHeader(
                headerBytes(ForwardCodec.FLAG_KEYFRAME | ForwardCodec.FLAG_ANNEX_B,
                        ForwardCodec.CODEC_H264, 17, 555_000L, 4096));
        require(idr != null && idr.isKeyframe() && idr.routeId == 17L && idr.ptsUs == 555_000L,
                "IDR header parse");
        require(ForwardCodec.parseHeader(headerBytes(0, 5, 1, 1, 100)) == null, "unknown codec");
        require(ForwardCodec.parseHeader(headerBytes(0, 1, 1, 1, 0)) == null, "zero length");

        ForwardCodec.DecoderState st = new ForwardCodec.DecoderState(3);
        ForwardCodec.Header pframe = ForwardCodec.parseHeader(
                headerBytes(ForwardCodec.FLAG_ANNEX_B, ForwardCodec.CODEC_H264, 17, 570_000L, 512));
        require(!st.shouldDecode(pframe), "must wait for initial keyframe");
        require(st.shouldDecode(idr), "keyframe unlocks decoding");
        require(st.shouldDecode(pframe), "P-frame allowed after keyframe");
        st.onPacketLoss();
        require(!st.shouldDecode(pframe), "packet loss re-gates on keyframe");

        st.onDecodeError();
        st.onDecodeError();
        require(!st.isFellBackToJpeg(), "two errors do not yet trigger fallback");
        st.onDecodeError();
        require(st.isFellBackToJpeg(), "third error triggers MJPEG fallback");

        Map<String, String> avcHeaders = ForwardCodec.requestHeaders(true);
        require("avc-v1".equals(avcHeaders.get(ForwardCodec.VIDEO_HEADER)), "avc header");
        Map<String, String> jpegHeaders = ForwardCodec.requestHeaders(false);
        require("jpeg-v1".equals(jpegHeaders.get(ForwardCodec.VIDEO_HEADER)), "jpeg header");

        require(ForwardCodec.shouldUseAvc(true, false, false), "avc enabled when healthy and not in camera");
        require(!ForwardCodec.shouldUseAvc(false, false, false), "avc disabled when pref off");
        require(!ForwardCodec.shouldUseAvc(true, true, false), "avc disabled after fallback");
        require(!ForwardCodec.shouldUseAvc(true, false, true), "avc suspended during Camera Pro");

        // Pure-Java YUV420 -> ARGB conversion tests (I420 compact + NV12 interleaved/padded stride).
        int w = 4, h = 4;
        byte[] y = new byte[w * h];
        byte[] u = new byte[4];
        byte[] v = new byte[4];
        java.util.Arrays.fill(y, (byte) 16);  // black luma
        java.util.Arrays.fill(u, (byte) 128); // neutral chroma
        java.util.Arrays.fill(v, (byte) 128);
        int[] out = new int[w * h];
        ForwardVideoDecoder.yuv420ToArgb(y, w, 1, u, 2, 1, v, 2, 1, w, h, out);
        require(out[0] == 0xFF000000 && out[15] == 0xFF000000, "I420 black");

        // Pure white (Y=235, U=128, V=128) with padded row stride and NV12 interleaved chroma.
        int yStride = 6;
        byte[] yPad = new byte[yStride * h];
        for (int row = 0; row < h; row++) {
            for (int col = 0; col < w; col++) yPad[row * yStride + col] = (byte) 235;
        }
        int uvStride = 6;
        byte[] uv = new byte[uvStride * 2];
        for (int row = 0; row < 2; row++) {
            for (int col = 0; col < 2; col++) {
                uv[row * uvStride + col * 2] = (byte) 128;
                uv[row * uvStride + col * 2 + 1] = (byte) 128;
            }
        }
        ForwardVideoDecoder.yuv420ToArgb(yPad, yStride, 1, uv, uvStride, 2,
                java.util.Arrays.copyOfRange(uv, 1, uv.length), uvStride, 2, w, h, out);
        require((out[0] & 0xFFFFFF) == 0xFFFFFF, "NV12 padded white");

        // Red-tinted chroma (Y=81, U=90, V=240) verifies R > G and R > B.
        java.util.Arrays.fill(y, (byte) 81);
        java.util.Arrays.fill(u, (byte) 90);
        java.util.Arrays.fill(v, (byte) 240);
        ForwardVideoDecoder.yuv420ToArgb(y, w, 1, u, 2, 1, v, 2, 1, w, h, out);
        int rr = (out[0] >> 16) & 0xff, gg = (out[0] >> 8) & 0xff, bb = out[0] & 0xff;
        require(rr > 200 && gg < 40 && bb < 40, "I420 red tint: " + rr + "," + gg + "," + bb);
    }
}
