package com.gta6.ifruit;

import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.Map;

/** IFV1 header parser and MediaCodec fallback state machine for forward H.264 video (P2). */
final class ForwardCodec {
    static final int HEADER_LEN = 24;
    static final int MAX_PAYLOAD = 2 << 20;
    static final int CODEC_JPEG = 0;
    static final int CODEC_H264 = 1;
    static final int FLAG_KEYFRAME = 1;
    static final int FLAG_ANNEX_B = 2;
    static final int FLAG_CAMERA_MODE = 4;
    static final String VIDEO_HEADER = "X-iFruit-Video";
    static final String MODE_AVC = "avc-v1";
    static final String MODE_JPEG = "jpeg-v1";

    static final class Header {
        final int flags;
        final int codec;
        final long routeId;
        final long ptsUs;
        final int payloadLen;

        Header(int flags, int codec, long routeId, long ptsUs, int payloadLen) {
            this.flags = flags;
            this.codec = codec;
            this.routeId = routeId;
            this.ptsUs = ptsUs;
            this.payloadLen = payloadLen;
        }

        boolean isKeyframe() {
            return (flags & FLAG_KEYFRAME) != 0;
        }
    }

    static final class DecoderState {
        private final int maxErrors;
        private boolean awaitingKeyframe = true;
        private int consecutiveErrors;
        private boolean fellBackToJpeg;

        DecoderState(int maxErrors) {
            this.maxErrors = Math.max(1, maxErrors);
        }

        boolean isFellBackToJpeg() {
            return fellBackToJpeg;
        }

        void onPacketLoss() {
            awaitingKeyframe = true;
        }

        void onDecodeError() {
            awaitingKeyframe = true;
            consecutiveErrors++;
            if (consecutiveErrors >= maxErrors) {
                fellBackToJpeg = true;
            }
        }

        void onDecodeSuccess() {
            consecutiveErrors = 0;
        }

        boolean shouldDecode(Header header) {
            if (header == null || fellBackToJpeg) return false;
            if (header.codec == CODEC_JPEG) return true;
            if (header.isKeyframe()) {
                awaitingKeyframe = false;
                return true;
            }
            return !awaitingKeyframe;
        }
    }

    private ForwardCodec() {}

    private static int u16le(byte[] b, int off) {
        return (b[off] & 0xff) | ((b[off + 1] & 0xff) << 8);
    }

    private static long u32le(byte[] b, int off) {
        return ((long) (b[off] & 0xff))
                | ((long) (b[off + 1] & 0xff) << 8)
                | ((long) (b[off + 2] & 0xff) << 16)
                | ((long) (b[off + 3] & 0xff) << 24);
    }

    private static long i64le(byte[] b, int off) {
        long v = 0;
        for (int i = 0; i < 8; i++) {
            v |= ((long) (b[off + i] & 0xff)) << (8 * i);
        }
        return v;
    }

    static Header parseHeader(byte[] raw) {
        if (raw == null || raw.length < HEADER_LEN) return null;
        if (raw[0] != 'I' || raw[1] != 'F' || raw[2] != 'V' || raw[3] != '1') return null;
        int flags = u16le(raw, 4);
        int codec = raw[6] & 0xff;
        if (codec != CODEC_JPEG && codec != CODEC_H264) return null;
        long routeId = u32le(raw, 8);
        long ptsUs = i64le(raw, 12);
        long len = u32le(raw, 20);
        if (len <= 0 || len > MAX_PAYLOAD) return null;
        return new Header(flags, codec, routeId, ptsUs, (int) len);
    }

    static boolean shouldUseAvc(boolean preferAvc, boolean avcFailed, boolean cameraSuspended) {
        return preferAvc && !avcFailed && !cameraSuspended;
    }

    static Map<String, String> requestHeaders(boolean preferAvc) {
        Map<String, String> headers = new LinkedHashMap<>();
        if (preferAvc) {
            headers.put("Accept", "application/octet-stream");
            headers.put(VIDEO_HEADER, MODE_AVC);
        } else {
            headers.put("Accept", "multipart/x-mixed-replace");
            headers.put(VIDEO_HEADER, MODE_JPEG);
        }
        return Collections.unmodifiableMap(headers);
    }
}
