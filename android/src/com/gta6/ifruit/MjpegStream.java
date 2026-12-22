package com.gta6.ifruit;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/** Reads the multipart MJPEG stream from /stream and hands decoded frames to a listener. */
public final class MjpegStream implements Runnable {
    public interface Listener {
        void onFrame(Bitmap frame, int fps);
        void onState(String message, boolean live);
    }

    private final String url;
    private final Listener listener;
    private volatile boolean running = true;
    private volatile HttpURLConnection conn;

    public MjpegStream(String url, Listener listener) {
        this.url = url;
        this.listener = listener;
    }

    public void stop() {
        running = false;
        HttpURLConnection c = conn;
        if (c != null) {
            try { c.disconnect(); } catch (Exception ignored) {}
        }
    }

    @Override
    public void run() {
        int backoffMs = 500;
        int frameCount = 0;
        long fpsWindowStart = System.currentTimeMillis();
        while (running) {
            try {
                HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
                conn = c;
                c.setConnectTimeout(4000);
                c.setReadTimeout(20000);
                c.setRequestProperty("Accept", "multipart/x-mixed-replace");
                int code = c.getResponseCode();
                if (code != 200) {
                    listener.onState("stream HTTP " + code, false);
                    sleep(backoffMs);
                    backoffMs = Math.min(4000, backoffMs * 2);
                    continue;
                }
                backoffMs = 500;
                android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_DISPLAY);
                InputStream in = c.getInputStream();
                ByteArrayOutputStream cur = null;
                byte[] buf = new byte[32768];
                int prev = -1;
                int n;
                BitmapFactory.Options opts = new BitmapFactory.Options();
                opts.inPreferredConfig = Bitmap.Config.RGB_565;
                while (running && (n = in.read(buf)) > 0) {
                    for (int i = 0; i < n; i++) {
                        int b = buf[i] & 0xFF;
                        if (cur == null) {
                            if (prev == 0xFF && b == 0xD8) {
                                cur = new ByteArrayOutputStream(65536);
                                cur.write(0xFF);
                                cur.write(0xD8);
                            }
                        } else {
                            cur.write(b);
                            if (prev == 0xFF && b == 0xD9) {
                                byte[] jpg = cur.toByteArray();
                                cur = null;
                                Bitmap bmp = null;
                                try {
                                    bmp = BitmapFactory.decodeByteArray(jpg, 0, jpg.length, opts);
                                } catch (OutOfMemoryError oom) {
                                    listener.onState("low memory", false);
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
                                    listener.onFrame(bmp, fps);
                                }
                            } else if (cur.size() > 4_000_000) {
                                cur = null;
                            }
                        }
                        prev = b;
                    }
                }
                listener.onState("stream closed", false);
                sleep(backoffMs);
            } catch (Exception e) {
                if (running) {
                    listener.onState("stream: " + e.getMessage(), false);
                    sleep(backoffMs);
                    backoffMs = Math.min(4000, backoffMs * 2);
                }
            }
        }
    }

    private static void sleep(long ms) {
        try { Thread.sleep(ms); } catch (InterruptedException ignored) {}
    }
}
