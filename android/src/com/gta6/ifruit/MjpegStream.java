package com.gta6.ifruit;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;

import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/** Multipart MJPEG reader with one displayed, one pending and one decoding bitmap. */
public final class MjpegStream implements Runnable {
    public interface Listener {
        void onFrame(MjpegStream owner, Bitmap frame, int slot, int fps, long routeId);
        void onState(MjpegStream owner, String message, boolean live);
    }

    private static final int MAX_FRAME_BYTES = 4 * 1024 * 1024;
    private static final int MAX_FRAME_PIXELS = 4 * 1024 * 1024;
    private static final int SLOT_COUNT = 3;
    // The route occupies the first APP15 segment immediately after JPEG SOI.
    private static final byte[] ROUTE_PREFIX = {
            (byte) 0xFF, (byte) 0xD8, (byte) 0xFF, (byte) 0xEF, 0, 0x10,
            'I', 'F', 'R', 'T', '1', ':'
    };

    private final CompanionClient client;
    private final Listener listener;
    private final int pacing;
    private final boolean preferAvc;
    private volatile boolean avcFailed;
    private volatile boolean cameraSuspended;
    private volatile boolean avcActive;
    private volatile boolean modeSwitching;
    private int avcErrors;
    private volatile boolean running = true;
    private volatile Socket activeSocket;
    private volatile Reader connection;

    Reader recordingSource() { return connection; }

    boolean isAvcActive() { return avcActive; }

    /**
     * Camera Pro recording and pacing require the MJPEG {@link Reader}.
     * Switch cleanly off/back onto IFV1 without permanently disabling AVC.
     */
    void setCameraMode(boolean cameraActive) {
        cameraSuspended = cameraActive;
        if (!preferAvc || avcFailed) return;
        boolean needSwitch = (cameraActive && avcActive)
                || (!cameraActive && !avcActive && connection != null);
        if (!needSwitch) return;
        modeSwitching = true;
        Socket s = activeSocket;
        if (s != null) {
            try { s.close(); } catch (IOException ignored) {}
        }
        synchronized (this) { notifyAll(); }
    }

    private final Bitmap[] slots = new Bitmap[SLOT_COUNT];
    private final boolean[] slotInUse = new boolean[SLOT_COUNT];
    private int nextSlot;

    MjpegStream(CompanionClient client, Listener listener, int pacing) {
        this(client, listener, pacing, false);
    }

    MjpegStream(CompanionClient client, Listener listener, int pacing, boolean preferAvc) {
        this.pacing = pacing;
        this.client = client;
        this.listener = listener;
        this.preferAvc = preferAvc;
    }

    public void stop() {
        running = false;
        Socket s = activeSocket;
        if (s != null) {
            try { s.close(); } catch (IOException ignored) {}
        }
        synchronized (this) { notifyAll(); }
    }

    /** Called when neither the pending frame nor the live view holds this slot. */
    public synchronized void releaseSlot(int slot) {
        if (slot >= 0 && slot < SLOT_COUNT) slotInUse[slot] = false;
    }

    private synchronized int acquireSlot() {
        for (int i = 0; i < SLOT_COUNT; i++) {
            int index = (nextSlot + i) % SLOT_COUNT;
            if (!slotInUse[index]) {
                slotInUse[index] = true;
                nextSlot = (index + 1) % SLOT_COUNT;
                return index;
            }
        }
        return -1;
    }

    // One complete JPEG may wait for the decoder. Network reads must continue
    // during a slow decode so we don't work through stale frames after a stall.
    static final class Jpeg {
        byte[] bytes = new byte[64 * 1024];
        int length;

        // Derive the route from this part's bytes, even when a slot previously
        // held a larger JPEG. Zero means there is no usable route marker.
        long routeId() {
            int end = ROUTE_PREFIX.length + 8;
            if (length < end + 2 || length > bytes.length || bytes[end] != (byte) 0xFF) return 0;
            for (int i = 0; i < ROUTE_PREFIX.length; i++) {
                if (bytes[i] != ROUTE_PREFIX[i]) return 0;
            }
            long id = 0;
            for (int i = ROUTE_PREFIX.length; i < end; i++) {
                int c = bytes[i];
                if (c >= '0' && c <= '9') id = (id << 4) | (c - '0');
                else if (c >= 'A' && c <= 'F') id = (id << 4) | (c - 'A' + 10);
                else return 0;
            }
            return id;
        }

        // Optional APP15 after IFRT1. Never read into bytes from an older, larger part.
        long publishedUs() {
            if (length < 44 || routeId() == 0 || bytes[42] != (byte) 0xff) return -1;
            for (int i = 0; i < TIME_PREFIX.length; i++)
                if (bytes[20 + i] != TIME_PREFIX[i]) return -1;
            long value = 0;
            for (int i = 30; i < 42; i++) {
                int c = bytes[i];
                if (c >= '0' && c <= '9') value = value * 16 + c - '0';
                else if (c >= 'A' && c <= 'F') value = value * 16 + c - 'A' + 10;
                else return -1;
            }
            return value;
        }

        private static final byte[] TIME_PREFIX = {
            (byte) 0xff, (byte) 0xef, 0, 0x14, 'I', 'F', 'T', 'S', '1', ':'
        };

        private boolean packed;

        void read(InputStream input) throws IOException { read(input, false); }

        void read(InputStream input, boolean negotiated) throws IOException {
            packed = false;
            length = readPartContentLength(input, this);
            if (packed && length >= 0) {
                if (!negotiated || length == 0) throw new IOException("Unexpected packed frame");
                unpack(input, length);
                return;
            }
            if (length < 0) throw new EOFException("Stream closed");
            if (length == 0) {
                bytes = scanNextJpeg(input);
                length = bytes.length;
            } else {
                if (bytes.length < length)
                    bytes = new byte[Math.min(MAX_FRAME_BYTES, Math.max(length, bytes.length * 2))];
                HttpWire.readFully(input, bytes, length);
            }
        }

        // Rebuild the exact JPEG before timing, recording or decoder handoff.
        // Account for both lengths before each read so a malformed record
        // cannot consume any part of the following picture.
        private void unpack(InputStream input, int wire) throws IOException {
            if (wire < 5 || wire >= 96 * 1024) throw new IOException("Invalid packed size");
            DataInputStream in = new DataInputStream(input);
            int size = in.readInt();
            int runs = in.readUnsignedByte();
            if (size <= wire || size > 96 * 1024 || runs < 1 || runs > 16)
                throw new IOException("Invalid packed header");
            if (bytes.length < size) bytes = new byte[size];
            int offset = 0;
            wire -= 5;
            for (int i = 0; i < runs; i++) {
                if (wire < 8) throw new IOException("Short packed run");
                int literal = in.readInt();
                int zeros = in.readInt();
                wire -= 8;
                if (literal < (i == 0 ? 42 : 1) || literal > wire || literal > size - offset
                        || zeros < 64 || zeros > size - offset - literal)
                    throw new IOException("Invalid packed run");
                in.readFully(bytes, offset, literal);
                wire -= literal;
                offset += literal;
                Arrays.fill(bytes, offset, offset + zeros, (byte) 0);
                offset += zeros;
            }
            if (wire < 2 || wire != size - offset) throw new IOException("Invalid packed trailer");
            in.readFully(bytes, offset, wire);
            length = size;
            if (publishedUs() < 0 || bytes[size - 2] != (byte) 0xff || bytes[size - 1] != (byte) 0xd9)
                throw new IOException("Invalid packed picture");
        }
    }

    static final class Reader implements Runnable {
        private final InputStream input;
        private Jpeg pending, spare;
        private IOException failure;
        private ClipQueue recording;
        private long recordingStart;
        private final ClipQueue.Clock clock = new ClipQueue.Clock();

        synchronized void attach(ClipQueue queue) {
            if (failure != null || recording != null) {
                queue.close();
                return;
            }
            recordingStart = System.nanoTime();
            clock.attach(queue, recordingStart / 1000);
            recording = queue;
        }

        synchronized void requestStop(ClipQueue queue) {
            if (recording == queue) queue.requestStop((System.nanoTime() - recordingStart) / 1000);
        }

        synchronized void detach(ClipQueue queue) {
            if (recording == queue) {
                if (queue.wallUs < 0) queue.wallUs = (System.nanoTime() - recordingStart) / 1000;
                recording = null;
            }
            queue.close();
        }

        final String viewer;
        final String pacingLabel;
        private final boolean packing;
        Reader(InputStream input) { this(input, null, "", false); }
        Reader(InputStream input, String viewer, String pacingLabel, boolean packing) {
            this.packing = packing;
            this.pacingLabel = pacingLabel;
            this.input = input;
            this.viewer = viewer;
        }

        @Override public void run() {
            Jpeg next = new Jpeg();
            try {
                while (true) {
                    long begin = System.nanoTime();
                    next.read(input, packing);
                    long end = System.nanoTime();
                    synchronized (this) {
                        clock.observe(next, end / 1000);
                        if (recording != null && end >= recordingStart)
                            recording.offerRead(next, (begin - recordingStart) / 1000,
                                    (end - recordingStart) / 1000);
                        Jpeg recycle = pending;
                        if (recycle == null) {
                            recycle = spare;
                            spare = null;
                        }
                        pending = next;
                        notifyAll();
                        next = recycle == null ? new Jpeg() : recycle;
                    }
                }
            } catch (IOException e) {
                synchronized (this) {
                    failure = e;
                    if (recording != null) detach(recording);
                    notifyAll();
                }
            }
        }

        synchronized Jpeg take(Jpeg decoded) throws IOException {
            spare = decoded;
            while (pending == null && failure == null) {
                try { wait(); }
                catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                    throw new IOException("Decoder interrupted", e);
                }
            }
            if (pending == null) throw failure;
            Jpeg result = pending;
            pending = null;
            return result;
        }
    }

    @Override
    public void run() {
        int backoffMs = 300;
        BitmapFactory.Options opts = new BitmapFactory.Options();
        opts.inPreferredConfig = Bitmap.Config.ARGB_8888;
        opts.inMutable = true;
        try {
            android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_DISPLAY);
        } catch (SecurityException denied) {
            // Some devices restrict priority changes. Normal priority still allows playback.
        }

        while (running) {
            try (Socket raw = new Socket()) {
                activeSocket = raw;
                if (!running) return;
                String viewer = java.util.UUID.randomUUID().toString().replace("-", "");
                modeSwitching = false;
                if (ForwardCodec.shouldUseAvc(preferAvc, avcFailed, cameraSuspended)) {
                    boolean fallback = runIfv1(raw, viewer, opts);
                    if (fallback) {
                        avcFailed = true;
                        backoffMs = 150;
                        continue;
                    }
                    backoffMs = modeSwitching ? 0 : 300;
                    continue;
                }
                Reader reader = openStream(raw, viewer);
                connection = reader;
                // Closing the socket on stop or reconnect unblocks this reader.
                new Thread(reader, "iFruit-MJPEG").start();
                Jpeg jpeg = null;
                int frameCount = 0;
                int invalidFrames = 0;
                long fpsWindowStart = System.nanoTime();
                while (running) {
                    jpeg = reader.take(jpeg);
                    int slot = acquireSlot();
                    if (slot < 0) continue; // UI stalled, skip this frame rather than growing a queue.
                    boolean delivered = false;
                    try {
                        Bitmap bmp = decode(jpeg.bytes, jpeg.length, opts, slots[slot]);
                        if (!running) return;
                        if (bmp == null) {
                            if (++invalidFrames >= 3) throw new IOException("Cannot decode stream");
                            continue;
                        }
                        invalidFrames = 0;
                        slots[slot] = bmp;
                        backoffMs = 300;
                        frameCount++;
                        long now = System.nanoTime();
                        long dt = now - fpsWindowStart;
                        int fps = -1;
                        if (dt >= 1_000_000_000L) {
                            fps = (int) Math.round(frameCount * 1_000_000_000.0 / dt);
                            frameCount = 0;
                            fpsWindowStart = now;
                        }
                        listener.onFrame(this, bmp, slot, fps, jpeg.routeId());
                        delivered = true;
                    } finally {
                        if (!delivered) releaseSlot(slot);
                    }
                }
            } catch (IOException e) {
                if (running && modeSwitching) {
                    backoffMs = 0;
                } else if (running) {
                    String message = e instanceof SocketTimeoutException ? "Waiting for a frame" : e.getMessage();
                    listener.onState(this, message == null ? "Stream unavailable" : message, false);
                }
            } finally {
                avcActive = false;
                connection = null;
                activeSocket = null;
            }
            if (modeSwitching) {
                modeSwitching = false;
                continue;
            }
            synchronized (this) {
                if (!running) return;
                try { wait(backoffMs); } catch (InterruptedException interrupted) { return; }
            }
            backoffMs = Math.min(3000, backoffMs * 2);
        }
    }

    // Positions in camera_pacing_modes. Omission leaves the PC default intact.
    static String pacingHeader(boolean pinned, int choice) {
        if (!pinned) return "";
        if (choice == 1) return "X-iFruit-Camera-Pacing: early\r\n";
        if (choice == 2) return "X-iFruit-Camera-Pacing: standard\r\n";
        return "";
    }

    static String pacingLabel(boolean pinned, HttpWire.Response response) {
        if (!pinned) return "Camera pacing needs secure pairing";
        String mode = response.cameraPacing;
        if ("early".equals(mode) || "standard".equals(mode) || "off".equals(mode))
            return "Camera pacing · " + mode;
        return "Camera pacing unavailable on this PC";
    }

    private void requestIdrAsync() {
        new Thread(() -> {
            try {
                HttpWire.Endpoint ep = new HttpWire.Endpoint(client.base + "/api/resync?idr=1");
                try (Socket s = new Socket()) {
                    s.setSoTimeout(1500);
                    Socket conn = ep.connect(s);
                    String req = "POST " + ep.path + " HTTP/1.1\r\n"
                            + "Host: " + ep.authority + "\r\n"
                            + (client.authHeader == null ? "" : "Authorization: " + client.authHeader + "\r\n")
                            + "Content-Length: 0\r\nConnection: close\r\n\r\n";
                    OutputStream out = conn.getOutputStream();
                    out.write(req.getBytes(StandardCharsets.US_ASCII));
                    out.flush();
                }
            } catch (IOException ignored) {}
        }, "ifruit-idr").start();
    }

    /** Returns true if the caller should permanently fall back to jpeg-v1 for this session. */
    private boolean runIfv1(Socket raw, String viewer, BitmapFactory.Options opts) throws IOException {
        HttpWire.Endpoint endpoint = new HttpWire.Endpoint(client.streamUrl());
        raw.setReceiveBufferSize(131072);
        Socket connected = endpoint.connect(raw);
        OutputStream out = connected.getOutputStream();
        String request = "GET " + endpoint.path + " HTTP/1.1\r\n"
                + "Host: " + endpoint.authority + "\r\n"
                + (client.authHeader == null ? "" : "Authorization: " + client.authHeader + "\r\n")
                + (endpoint.pinned() ? "X-iFruit-Viewer: " + viewer + "\r\n" : "")
                + "X-iFruit-Camera-Timing: 1\r\n"
                + "X-iFruit-Camera-Recovery: 1\r\n"
                + pacingHeader(endpoint.pinned(), pacing)
                + ForwardCodec.VIDEO_HEADER + ": " + ForwardCodec.MODE_AVC + "\r\n"
                + "Accept: application/octet-stream\r\n"
                + "Connection: close\r\n\r\n";
        out.write(request.getBytes(StandardCharsets.US_ASCII));
        out.flush();
        InputStream in = new BufferedInputStream(connected.getInputStream(), 32768);
        HttpWire.Response response = HttpWire.readResponse(in);
        if (response.code != 200) throw new CompanionClient.HttpException(response.code);
        if (!"ifv1".equalsIgnoreCase(response.framing)) {
            // This host selected MJPEG. Keep the same stream across Camera Pro transitions.
            avcFailed = true;
            Reader reader = new Reader(response.content(in), viewer,
                    pacingLabel(endpoint.pinned(), response),
                    endpoint.pinned() && "zeros-v1".equals(response.cameraPack));
            connection = reader;
            new Thread(reader, "iFruit-MJPEG").start();
            Jpeg jpeg = null;
            int frameCount = 0;
            int invalidFrames = 0;
            long fpsWindowStart = System.nanoTime();
            while (running) {
                jpeg = reader.take(jpeg);
                int slot = acquireSlot();
                if (slot < 0) continue;
                boolean delivered = false;
                try {
                    Bitmap bmp = decode(jpeg.bytes, jpeg.length, opts, slots[slot]);
                    if (!running) return false;
                    if (bmp == null) {
                        if (++invalidFrames >= 3) throw new IOException("Cannot decode stream");
                        continue;
                    }
                    invalidFrames = 0;
                    slots[slot] = bmp;
                    frameCount++;
                    long now = System.nanoTime();
                    long dt = now - fpsWindowStart;
                    int fps = -1;
                    if (dt >= 1_000_000_000L) {
                        fps = (int) Math.round(frameCount * 1_000_000_000.0 / dt);
                        frameCount = 0;
                        fpsWindowStart = now;
                    }
                    listener.onFrame(this, bmp, slot, fps, jpeg.routeId());
                    delivered = true;
                } finally {
                    if (!delivered) releaseSlot(slot);
                }
            }
            return false;
        }

        InputStream body = response.content(in);
        byte[] hdrBuf = new byte[ForwardCodec.HEADER_LEN];
        byte[] payload = new byte[64 * 1024];
        ForwardVideoDecoder avc = new ForwardVideoDecoder();
        int frameCount = 0;
        int avcNullStreak = 0;
        long fpsWindowStart = System.nanoTime();
        long lastIdrMs = 0L;
        avcActive = true;
        if (cameraSuspended) {
            avcActive = false;
            avc.close();
            modeSwitching = true;
            return false;
        }
        try {
            while (running && !cameraSuspended) {
                HttpWire.readFully(body, hdrBuf, ForwardCodec.HEADER_LEN);
                ForwardCodec.Header hdr = ForwardCodec.parseHeader(hdrBuf);
                if (hdr == null) {
                    if (cameraSuspended || modeSwitching) return false;
                    avc.state.onDecodeError();
                    if (avc.isFellBackToJpeg() || ++avcErrors >= 3) return true;
                    throw new IOException("Invalid IFV1 header");
                }
                if (payload.length < hdr.payloadLen) {
                    payload = new byte[Math.min(ForwardCodec.MAX_PAYLOAD,
                            Math.max(hdr.payloadLen, payload.length * 2))];
                }
                HttpWire.readFully(body, payload, hdr.payloadLen);
                if (!avc.state.shouldDecode(hdr)) {
                    if (hdr.codec == ForwardCodec.CODEC_H264) {
                        long nowMs = System.nanoTime() / 1_000_000L;
                        if (nowMs - lastIdrMs >= 500L) {
                            lastIdrMs = nowMs;
                            requestIdrAsync();
                        }
                    }
                    continue;
                }
                int slot = acquireSlot();
                if (slot < 0) {
                    avc.state.onPacketLoss();
                    continue;
                }
                boolean delivered = false;
                try {
                    Bitmap bmp;
                    if (hdr.codec == ForwardCodec.CODEC_H264) {
                        bmp = avc.decodeH264(payload, hdr.payloadLen, hdr.ptsUs,
                                hdr.isKeyframe(), slots[slot]);
                        if (cameraSuspended || modeSwitching) return false;
                        if (avc.isFellBackToJpeg()) return true;
                        if (bmp != null) avcErrors = 0;
                    } else {
                        bmp = decode(payload, hdr.payloadLen, opts, slots[slot]);
                    }
                    if (!running || cameraSuspended || modeSwitching) return false;
                    if (bmp == null) {
                        if (hdr.codec == ForwardCodec.CODEC_H264) {
                            if (++avcNullStreak >= 10) {
                                avc.state.onDecodeError();
                                return true;
                            }
                            long nowMs = System.nanoTime() / 1_000_000L;
                            if (nowMs - lastIdrMs >= 500L) {
                                lastIdrMs = nowMs;
                                requestIdrAsync();
                            }
                        }
                        continue;
                    }
                    if (hdr.codec == ForwardCodec.CODEC_H264) avcNullStreak = 0;
                    slots[slot] = bmp;
                    frameCount++;
                    long now = System.nanoTime();
                    long dt = now - fpsWindowStart;
                    int fps = -1;
                    if (dt >= 1_000_000_000L) {
                        fps = (int) Math.round(frameCount * 1_000_000_000.0 / dt);
                        frameCount = 0;
                        fpsWindowStart = now;
                    }
                    listener.onFrame(this, bmp, slot, fps, hdr.routeId);
                    delivered = true;
                } finally {
                    if (!delivered) releaseSlot(slot);
                }
            }
            return false;
        } finally {
            avcActive = false;
            connection = null;
            avc.close();
        }
    }

    private Reader openStream(Socket raw, String viewer) throws IOException {
        HttpWire.Endpoint endpoint = new HttpWire.Endpoint(client.streamUrl());
        raw.setReceiveBufferSize(131072);
        Socket connected = endpoint.connect(raw);
        // Keep the raw socket for UI cancellation. Closing TLS can write close_notify.
        OutputStream out = connected.getOutputStream();
        String request = "GET " + endpoint.path + " HTTP/1.1\r\n"
                + "Host: " + endpoint.authority + "\r\n"
                + (client.authHeader == null ? "" : "Authorization: " + client.authHeader + "\r\n")
                + (endpoint.pinned() ? "X-iFruit-Viewer: " + viewer + "\r\n" : "")
                + "X-iFruit-Camera-Timing: 1\r\n"
                + "X-iFruit-Camera-Recovery: 1\r\n"
                + (endpoint.pinned() ? "X-iFruit-Camera-Pack: zeros-v1\r\n" : "")
                + pacingHeader(endpoint.pinned(), pacing)
                + "Accept: multipart/x-mixed-replace\r\n"
                + "Connection: close\r\n\r\n";
        out.write(request.getBytes(StandardCharsets.US_ASCII));
        out.flush();
        InputStream in = new BufferedInputStream(connected.getInputStream(), 32768);
        HttpWire.Response response = HttpWire.readResponse(in);
        if (response.code != 200) throw new CompanionClient.HttpException(response.code);
        return new Reader(response.content(in), viewer, pacingLabel(endpoint.pinned(), response),
                endpoint.pinned() && "zeros-v1".equals(response.cameraPack));
    }

    static Bitmap decode(byte[] data, int len, BitmapFactory.Options opts, Bitmap reuse)
            throws IOException {
        // Compressed size alone does not bound the memory needed to decode an image.
        // Parse SOF dimensions directly in Java to avoid invoking the native decoder twice per frame.
        opts.inBitmap = null;
        int[] dims = readJpegDimensions(data, len);
        int width;
        int height;
        if (dims != null) {
            width = dims[0];
            height = dims[1];
        } else {
            opts.inJustDecodeBounds = true;
            BitmapFactory.decodeByteArray(data, 0, len, opts);
            opts.inJustDecodeBounds = false;
            width = opts.outWidth;
            height = opts.outHeight;
        }
        if (width <= 0 || height <= 0) return null;
        long pixels = (long) width * height;
        if (pixels > MAX_FRAME_PIXELS) throw new IOException("Frame dimensions too large");
        try {
            if (reuse != null && reuse.getAllocationByteCount() >= pixels * 4) {
                opts.inBitmap = reuse;
                try {
                    return BitmapFactory.decodeByteArray(data, 0, len, opts);
                } catch (IllegalArgumentException mismatch) {
                    // A change in the camera's format can also invalidate a large enough bitmap.
                    opts.inBitmap = null;
                }
            }
            return BitmapFactory.decodeByteArray(data, 0, len, opts);
        } catch (OutOfMemoryError oom) {
            throw new IOException("Low memory while decoding");
        }
    }

    /** Extracts {width, height} from a JPEG SOF header without native decoding, or null to fall back. */
    static int[] readJpegDimensions(byte[] data, int len) {
        if (data == null || len < 4 || (data[0] & 0xFF) != 0xFF || (data[1] & 0xFF) != 0xD8) {
            return null;
        }
        int i = 2;
        while (i < len) {
            while (i < len && (data[i] & 0xFF) != 0xFF) i++;
            while (i < len && (data[i] & 0xFF) == 0xFF) i++;
            if (i >= len) return null;
            int marker = data[i++] & 0xFF;
            if (marker == 0x00 || marker == 0x01 || (marker >= 0xD0 && marker <= 0xD7)) continue;
            if (marker == 0xD8) continue;
            if (marker == 0xD9 || marker == 0xDA) return null;
            if (i + 2 > len) return null;
            int segLen = ((data[i] & 0xFF) << 8) | (data[i + 1] & 0xFF);
            if (segLen < 2 || i + segLen > len) return null;
            boolean isSof = (marker >= 0xC0 && marker <= 0xC3)
                    || (marker >= 0xC5 && marker <= 0xC7)
                    || (marker >= 0xC9 && marker <= 0xCB)
                    || (marker >= 0xCD && marker <= 0xCF);
            if (isSof) {
                if (segLen < 7) return null;
                int h = ((data[i + 3] & 0xFF) << 8) | (data[i + 4] & 0xFF);
                int w = ((data[i + 5] & 0xFF) << 8) | (data[i + 6] & 0xFF);
                return (w > 0 && h > 0) ? new int[]{w, h} : null;
            }
            i += segLen;
        }
        return null;
    }

    /** Positive for a framed JPEG, zero for SOI/EOI scanning, or -1 at the end of the stream. */
    static int readPartContentLength(InputStream in) throws IOException {
        return readPartContentLength(in, null);
    }

    private static int readPartContentLength(InputStream in, Jpeg part) throws IOException {
        int contentLength = 0;
        int headerBytes = 0;
        boolean sawHeader = false;
        while (true) {
            String line = HttpWire.readLineAscii(in);
            if (line == null) return -1;
            headerBytes += line.length() + 2;
            if (headerBytes > HttpWire.MAX_HEADERS) throw new IOException("Frame headers too large");
            if (line.isEmpty()) {
                if (sawHeader) return contentLength;
                continue;
            }
            sawHeader = true;
            if (line.startsWith("--")) {
                if (line.endsWith("--")) return -1;
                contentLength = 0;
                if (part != null) part.packed = false;
                continue;
            }
            int colon = line.indexOf(':');
            if (colon <= 0) continue;
            String name = line.substring(0, colon).trim();
            if (part != null && "content-type".equalsIgnoreCase(name)
                    && "application/x-ifruit-zeros-v1".equalsIgnoreCase(line.substring(colon + 1).trim())) {
                part.packed = true;
            }
            if ("content-length".equalsIgnoreCase(name)) {
                int length = HttpWire.parseNumber(line.substring(colon + 1).trim(), 10);
                if (length <= 0 || length > MAX_FRAME_BYTES || (contentLength != 0 && contentLength != length)) {
                    throw new IOException("Invalid frame length");
                }
                contentLength = length;
            }
        }
    }

    /** Fallback for multipart servers that omit Content-Length. */
    static byte[] scanNextJpeg(InputStream in) throws IOException {
        ByteArrayOutputStream frame = null;
        int prev = -1;
        for (int i = 0; i < MAX_FRAME_BYTES; i++) {
            int b = in.read();
            if (b == -1) throw new EOFException("Missing JPEG data");
            if (frame == null) {
                if (prev == 0xFF && b == 0xD8) {
                    frame = new ByteArrayOutputStream(48 * 1024);
                    frame.write(0xFF);
                    frame.write(0xD8);
                }
            } else {
                frame.write(b);
                if (prev == 0xFF && b == 0xD9) return frame.toByteArray();
            }
            prev = b;
        }
        throw new IOException("Missing JPEG boundary");
    }
}
