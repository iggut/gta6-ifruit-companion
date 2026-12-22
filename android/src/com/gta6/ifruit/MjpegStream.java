package com.gta6.ifruit;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;

import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

import javax.net.ssl.SSLSocketFactory;

/**
 * Low-latency multipart MJPEG stream reader.
 *
 * Uses a raw socket with TCP_NODELAY and a compact 64 KB receive buffer (no bufferbloat),
 * bulk Content-Length reads into a single reusable byte[], and a 3-slot RGB_565 inBitmap ring
 * so steady-state 512x1024 streaming causes zero GC allocations and zero frame tearing.
 */
public final class MjpegStream implements Runnable {
    public interface Listener {
        void onFrame(Bitmap frame, int slot, int fps);
        void onState(String message, boolean live);
    }

    private static final int CONNECT_TIMEOUT_MS = 4000;
    private static final int READ_TIMEOUT_MS = 20000;
    private static final int MAX_FRAME_BYTES = 4 * 1024 * 1024;
    private static final int SLOT_COUNT = 3;

    private final String url;
    private final Listener listener;
    private volatile boolean running = true;
    private volatile Socket activeSocket;

    // 3-slot ring: one displayed in ImageView, one pending on UI handler, one being decoded.
    private final Bitmap[] slots = new Bitmap[SLOT_COUNT];
    private final boolean[] slotInUse = new boolean[SLOT_COUNT];
    private final Object slotLock = new Object();

    public MjpegStream(String url, Listener listener) {
        this.url = url;
        this.listener = listener;
    }

    public void stop() {
        running = false;
        Socket s = activeSocket;
        if (s != null) {
            try { s.close(); } catch (IOException ignored) {}
        }
    }

    /** Called by the UI thread once a frame slot is no longer held by pendingFrame or ImageView. */
    public void releaseSlot(int slot) {
        if (slot < 0 || slot >= SLOT_COUNT) return;
        synchronized (slotLock) {
            slotInUse[slot] = false;
        }
    }

    private int acquireSlot() {
        synchronized (slotLock) {
            for (int i = 0; i < SLOT_COUNT; i++) {
                if (!slotInUse[i]) {
                    slotInUse[i] = true;
                    return i;
                }
            }
            return -1;
        }
    }

    @Override
    public void run() {
        int backoffMs = 300;
        int frameCount = 0;
        long fpsWindowStart = System.currentTimeMillis();
        byte[] jpegBuf = new byte[64 * 1024];

        while (running) {
            Socket sock = null;
            try {
                URL u = new URL(url);
                String scheme = u.getProtocol().toLowerCase(Locale.ROOT);
                String host = u.getHost();
                int port = u.getPort();
                if (port == -1) port = "https".equals(scheme) ? 443 : 80;
                String path = u.getFile();
                if (path == null || path.isEmpty()) path = "/";
                String hostHeader = (("http".equals(scheme) && port == 80) || ("https".equals(scheme) && port == 443))
                        ? host
                        : (host + ":" + port);

                sock = new Socket();
                sock.setTcpNoDelay(true);
                sock.setKeepAlive(true);
                sock.setReceiveBufferSize(131072);
                sock.setSoTimeout(READ_TIMEOUT_MS);
                activeSocket = sock;
                sock.connect(new InetSocketAddress(host, port), CONNECT_TIMEOUT_MS);
                if ("https".equals(scheme)) {
                    SSLSocketFactory sf = (SSLSocketFactory) SSLSocketFactory.getDefault();
                    sock = sf.createSocket(sock, host, port, true);
                    sock.setSoTimeout(READ_TIMEOUT_MS);
                    activeSocket = sock;
                }

                OutputStream out = sock.getOutputStream();
                String req = "GET " + path + " HTTP/1.1\r\n"
                        + "Host: " + hostHeader + "\r\n"
                        + "Accept: multipart/x-mixed-replace\r\n"
                        + "Connection: close\r\n\r\n";
                out.write(req.getBytes(StandardCharsets.US_ASCII));
                out.flush();

                BufferedInputStream in = new BufferedInputStream(sock.getInputStream(), 32768);
                String statusLine = CompanionClient.readLineAscii(in);
                if (statusLine == null || statusLine.isEmpty()) {
                    throw new EOFException("stream closed before response");
                }
                int code = CompanionClient.parseStatusCode(statusLine);
                if (code != 200) {
                    listener.onState("stream HTTP " + code, false);
                    closeQuiet(sock);
                    sleep(backoffMs);
                    backoffMs = Math.min(3000, backoffMs * 2);
                    continue;
                }
                String line;
                while ((line = CompanionClient.readLineAscii(in)) != null && !line.isEmpty()) {
                    // Drain HTTP response headers
                }

                backoffMs = 300;
                android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_DISPLAY);

                BitmapFactory.Options opts = new BitmapFactory.Options();
                opts.inPreferredConfig = Bitmap.Config.RGB_565;
                opts.inSampleSize = 1;
                opts.inMutable = true;

                while (running) {
                    int contentLength = readPartContentLength(in);
                    int jpegLen;
                    if (contentLength > 0) {
                        if (contentLength > MAX_FRAME_BYTES) {
                            throw new IOException("frame too large: " + contentLength);
                        }
                        if (jpegBuf.length < contentLength) {
                            jpegBuf = new byte[Math.max(contentLength, jpegBuf.length * 2)];
                        }
                        CompanionClient.readFully(in, jpegBuf, 0, contentLength);
                        jpegLen = contentLength;
                    } else if (contentLength == 0) {
                        // Sentinel: fallback SOI/EOI scan inside the stream.
                        byte[] scanned = scanNextJpeg(in);
                        if (scanned == null) break;
                        jpegBuf = scanned.length > jpegBuf.length ? scanned : jpegBuf;
                        if (jpegBuf != scanned) System.arraycopy(scanned, 0, jpegBuf, 0, scanned.length);
                        jpegLen = scanned.length;
                    } else {
                        break;
                    }

                    int slot = acquireSlot();
                    Bitmap bmp = null;
                    if (slot >= 0) {
                        opts.inBitmap = slots[slot];
                        try {
                            bmp = BitmapFactory.decodeByteArray(jpegBuf, 0, jpegLen, opts);
                        } catch (IllegalArgumentException mismatch) {
                            // Stream resolution changed (e.g. Vodka camera viewfinder) — decode fresh.
                            opts.inBitmap = null;
                            try {
                                bmp = BitmapFactory.decodeByteArray(jpegBuf, 0, jpegLen, opts);
                            } catch (OutOfMemoryError oom) {
                                listener.onState("low memory", false);
                            }
                        } catch (OutOfMemoryError oom) {
                            listener.onState("low memory", false);
                        }
                        if (bmp != null) {
                            slots[slot] = bmp;
                        } else {
                            releaseSlot(slot);
                        }
                    } else {
                        // All 3 slots busy (UI stalled) — drop frame cleanly instead of allocating or queueing.
                        continue;
                    }

                    if (bmp != null) {
                        frameCount++;
                        long now = System.currentTimeMillis();
                        long dt = now - fpsWindowStart;
                        int fps;
                        if (dt >= 1000) {
                            fps = (int) Math.round(frameCount * 1000.0 / dt);
                            frameCount = 0;
                            fpsWindowStart = now;
                        } else {
                            fps = -1;
                        }
                        listener.onFrame(bmp, slot, fps);
                    }
                }
                if (running) {
                    listener.onState("stream closed", false);
                    sleep(backoffMs);
                }
            } catch (Exception e) {
                if (running) {
                    listener.onState("stream: " + e.getMessage(), false);
                    sleep(backoffMs);
                    backoffMs = Math.min(3000, backoffMs * 2);
                }
            } finally {
                closeQuiet(sock);
                if (activeSocket == sock) activeSocket = null;
            }
        }
    }

    /**
     * Reads multipart part headers until the blank line before JPEG payload.
     * Returns Content-Length (>0), 0 if headers omitted Content-Length (caller should SOI/EOI scan),
     * or -1 on clean EOF.
     */
    static int readPartContentLength(InputStream in) throws IOException {
        int contentLength = 0;
        boolean sawHeader = false;
        while (true) {
            String line = CompanionClient.readLineAscii(in);
            if (line == null) return -1;
            if (line.isEmpty()) {
                if (sawHeader) return contentLength;
                continue;
            }
            if (line.startsWith("--")) {
                sawHeader = false;
                contentLength = 0;
                continue;
            }
            sawHeader = true;
            int colon = line.indexOf(':');
            if (colon > 0) {
                String name = line.substring(0, colon).trim().toLowerCase(Locale.ROOT);
                if ("content-length".equals(name)) {
                    try {
                        contentLength = Integer.parseInt(line.substring(colon + 1).trim());
                    } catch (NumberFormatException ignored) {}
                }
            }
        }
    }

    /** Fallback parser when a multipart server omits Content-Length. */
    private byte[] scanNextJpeg(InputStream in) throws IOException {
        ByteArrayOutputStream cur = null;
        int prev = -1;
        int b;
        while (running && (b = in.read()) != -1) {
            if (cur == null) {
                if (prev == 0xFF && b == 0xD8) {
                    cur = new ByteArrayOutputStream(48 * 1024);
                    cur.write(0xFF);
                    cur.write(0xD8);
                }
            } else {
                cur.write(b);
                if (prev == 0xFF && b == 0xD9) {
                    return cur.toByteArray();
                } else if (cur.size() > MAX_FRAME_BYTES) {
                    cur = null;
                }
            }
            prev = b;
        }
        return null;
    }

    private static void closeQuiet(Socket s) {
        if (s != null) {
            try { s.close(); } catch (IOException ignored) {}
        }
    }

    private static void sleep(long ms) {
        try { Thread.sleep(ms); } catch (InterruptedException ignored) {}
    }
}
