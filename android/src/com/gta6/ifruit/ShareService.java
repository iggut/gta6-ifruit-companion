package com.gta6.ifruit;

import android.app.*;
import android.content.*;
import android.content.pm.ServiceInfo;
import android.content.res.Configuration;
import android.graphics.*;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.Image;
import android.media.ImageReader;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.os.*;
import android.view.WindowManager;
import android.widget.Toast;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.util.concurrent.atomic.AtomicReference;

/** One user grant, one virtual display. No audio, input, saved images or automatic reconnect. */
public final class ShareService extends Service {
    private static final String CHANNEL = "android.display";
    private static final int NOTIFICATION = 805;
    private static final long MAX_DURATION = 30 * 60_000L;
    static final SharePrivacy privacy = new SharePrivacy();

    private static ShareStats report;
    private ShareStats measurements;
    private final SharePowerMonitor battery = new SharePowerMonitor();

    static boolean sharing() { return privacy.busy(); }

    static ShareStats.Snapshot snapshot() {
        return report == null ? null : report.snapshot(System.nanoTime());
    }

    static boolean hasReport() { return report != null; }

    static void clearReport() { if (!sharing()) report = null; }

    static void start(Activity activity, Intent grant) {
        if (sharing() || grant == null) return;
        activity.startForegroundService(new Intent(activity, ShareService.class).putExtra("grant", grant));
        report = new ShareStats();
        privacy.requested();
    }

    private final Handler main = new Handler(Looper.getMainLooper());
    private final AtomicReference<ShareLink> link = new AtomicReference<>();
    private MediaProjection projection;
    private final HandlerThread thread = new HandlerThread("ifruit-share", android.os.Process.THREAD_PRIORITY_DISPLAY);
    private Handler worker;
    private volatile boolean stopping, haveFrame;
    private volatile long lastSend, waitingSince;
    private long started;
    private boolean registered;

    private final BroadcastReceiver lock = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) { finishShare(null); }
    };
    private final MediaProjection.Callback callback = new MediaProjection.Callback() {
        @Override public void onStop() { finishShare(null); }
        @Override public void onCapturedContentResize(int width, int height) {
            if (!stopping && width > 0 && height > 0) worker.post(() -> resize(width, height));
        }
        @Override public void onCapturedContentVisibilityChanged(boolean visible) {
            if (!visible && haveFrame) finishShare(null);
        }
    };

    @Override public IBinder onBind(Intent intent) { return null; }

    private Notification notification() {
        NotificationManager manager = getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(CHANNEL, "Screen sharing",
                NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        manager.createNotificationChannel(channel);
        PendingIntent open = PendingIntent.getActivity(this, NOTIFICATION,
                new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent stop = PendingIntent.getService(this, NOTIFICATION,
                new Intent(this, ShareService.class).setAction("stop"),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_CANCEL_CURRENT);
        Notification.Builder card = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_menu_view)
                .setContentTitle("iFruit is sharing your screen")
                .setContentText("Open Android on the in-game phone. Tap Stop to finish.")
                .setContentIntent(open).setOngoing(true).setOnlyAlertOnce(true)
                .addAction(new Notification.Action.Builder((android.graphics.drawable.Icon) null,
                        "Stop", stop).build());
        if (Build.VERSION.SDK_INT >= 31) card.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        return card.build();
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (!sharing() || intent == null || "stop".equals(intent.getAction())) {
            finishShare(null);
            return START_NOT_STICKY;
        }
        if (projection != null || stopping) return START_NOT_STICKY;
        if (!privacy.attach(() -> finishShare(null))) {
            finishShare(null);
            return START_NOT_STICKY;
        }
        try {
            startForeground(NOTIFICATION, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
            if (!ShareLink.ready(this) || !unlocked() || !notificationVisible()) {
                finishShare("Screen sharing needs an unlocked phone, notifications and a secure pairing.");
                return START_NOT_STICKY;
            }
            Intent grant = intent.getParcelableExtra("grant");
            if (grant == null) throw new IllegalStateException("Missing consent");
            projection = getSystemService(MediaProjectionManager.class)
                    .getMediaProjection(Activity.RESULT_OK, grant);
            if (projection == null) throw new IllegalStateException("Sharing cancelled");
            measurements = report;
            battery.start(this);
            thread.start();
            worker = new Handler(thread.getLooper());
            projection.registerCallback(callback, main);
            IntentFilter screenOff = new IntentFilter(Intent.ACTION_SCREEN_OFF);
            if (Build.VERSION.SDK_INT >= 33) registerReceiver(lock, screenOff, RECEIVER_NOT_EXPORTED);
            else registerReceiver(lock, screenOff);
            registered = true;
            waitingSince = lastSend = started = SystemClock.elapsedRealtime();
            Rect bounds = displayBounds();
            worker.post(() -> begin(bounds));
            main.postDelayed(check, 500);
        } catch (RuntimeException denied) {
            finishShare("Android could not start screen sharing. Try again from iFruit.");
        }
        return START_NOT_STICKY;
    }

    @SuppressWarnings("deprecation")
    private Rect displayBounds() {
        WindowManager window = getSystemService(WindowManager.class);
        if (Build.VERSION.SDK_INT >= 30) return window.getMaximumWindowMetrics().getBounds();
        Point size = new Point();
        window.getDefaultDisplay().getRealSize(size);
        return new Rect(0, 0, size.x, size.y);
    }

    @Override public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        // On newer Android the source can be just one app. Follow its size, not the display.
        if (Build.VERSION.SDK_INT < 34 && worker != null && !stopping) {
            Rect bounds = displayBounds();
            worker.post(() -> resize(bounds.width(), bounds.height()));
        }
    }

    private boolean unlocked() {
        return getSystemService(PowerManager.class).isInteractive()
                && !getSystemService(KeyguardManager.class).isKeyguardLocked();
    }

    private boolean notificationVisible() {
        NotificationManager manager = getSystemService(NotificationManager.class);
        return manager.areNotificationsEnabled()
                && manager.getNotificationChannel(CHANNEL).getImportance() != NotificationManager.IMPORTANCE_NONE;
    }

    private final Runnable check = new Runnable() {
        @Override public void run() {
            if (stopping) return;
            long now = SystemClock.elapsedRealtime();
            if (!unlocked() || !notificationVisible()) finishShare(null);
            else if (now - started >= MAX_DURATION) finishShare("Screen sharing ended after 30 minutes.");
            else if (now - lastSend > 4000 || (!haveFrame && now - waitingSince > 8000))
                finishShare("Screen sharing timed out.");
            else {
                battery.tick(ShareService.this, now);
                main.postDelayed(this, 500);
            }
        }
    };

    private void finishShare(String reason) {
        if (stopping) return;
        cutOff();
        privacy.stopping();
        stopSelf();
        if (reason != null) Toast.makeText(this, reason, Toast.LENGTH_LONG).show();
    }

    // Stop producing pictures and cancel a blocked upload immediately. Service destruction
    // and the worker's encoder cleanup can follow later, including on a direct stopService.
    private void cutOff() {
        if (stopping) return;
        stopping = true;
        main.removeCallbacks(check);
        ShareLink active = link.getAndSet(null);
        if (active != null) new Thread(active::close, "ifruit-share-stop").start();
        if (projection != null) {
            projection.unregisterCallback(callback);
            projection.stop();
        }
    }

    @Override public void onDestroy() {
        cutOff();
        if (measurements != null) measurements.stop(System.nanoTime(), battery.finish(this));
        privacy.released();
        if (registered) unregisterReceiver(lock);
        if (worker != null) {
            worker.post(() -> {
                releaseVideo();
                if (display != null) display.release();
                if (reader != null) reader.close();
                if (gpu != null) gpu.close();
                if (input != null) input.recycle();
                if (output != null) output.recycle();
                thread.quitSafely();
            });
        }
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }

    // Everything below runs serially off the UI thread. Both paths acquire
    // the newest available picture and share the same frame and lease timers.
    private VirtualDisplay display;
    private ImageReader reader;
    private ProjectionSurface gpu;
    private boolean useGpu;
    private long earliest;
    private final Runnable nextPump = this::pump;
    private boolean waitingForImage;
    private ShareFrames frames;
    private ShareAvc video;
    private boolean restartOnTcp;
    private ShareFrames.Motion motion = new ShareFrames.Motion();

    private void releaseVideo() {
        restartOnTcp = false;
        if (video != null) video.close();
        video = null;
    }
    private ByteBuffer packed;
    private Bitmap input, output;
    private Canvas canvas;
    private final ByteArrayOutputStream jpeg = new ByteArrayOutputStream(128 * 1024);

    private void begin(Rect bounds) {
        if (stopping) return;
        try {
            ShareLink transport = new ShareLink(this, measurements);
            link.set(transport);
            if (stopping) {
                if (link.compareAndSet(transport, null)) transport.close();
                return;
            }
            output = Bitmap.createBitmap(ShareFrames.WIDTH, ShareFrames.HEIGHT, Bitmap.Config.ARGB_8888);
            canvas = new Canvas(output);
            useGpu = transport.avc;
            resize(bounds.width(), bounds.height());
            pump();
        } catch (IOException | RuntimeException failure) {
            main.post(() -> finishShare("Open Android on the in-game phone first, then try sharing again."));
        }
    }

    private void resize(int width, int height) {
        if (stopping || output == null) return;
        try {
            ShareFrames next = new ShareFrames(width, height);
            if (frames != null && frames.width == next.width && frames.height == next.height
                    && (gpu == null || next.captureWidth == frames.captureWidth)) return;
            int dpi = getResources().getConfiguration().densityDpi;
            waitingForImage = false;
            releaseVideo();
            if (display != null) display.setSurface(null);
            if (reader != null) reader.close();
            reader = null;
            if (gpu != null) gpu.close();
            gpu = null;
            if (input != null) input.recycle();
            input = null;
            packed = null;
            earliest = 0;
            if (useGpu) {
                try {
                    gpu = new ProjectionSurface(next, worker, this::wakeProjection);
                    android.util.Log.i("iFruitShare", "GPU projection active");
                } catch (RuntimeException unsupported) {
                    useGpu = false;
                    android.util.Log.w("iFruitShare", "GPU projection unavailable, using image reader");
                }
            }
            if (gpu == null) {
                reader = ImageReader.newInstance(next.width, next.height, PixelFormat.RGBA_8888, 3);
                reader.setOnImageAvailableListener(source -> {
                    if (source != reader || stopping || !waitingForImage) return;
                    waitingForImage = false;
                    worker.removeCallbacks(nextPump);
                    worker.post(nextPump);
                }, worker);
                input = Bitmap.createBitmap(next.width, next.height, Bitmap.Config.ARGB_8888);
                packed = ByteBuffer.allocateDirect(next.width * next.height * 4);
            }
            android.view.Surface target = gpu != null ? gpu.surface() : reader.getSurface();
            int w = gpu != null ? next.captureWidth : next.width;
            int h = gpu != null ? next.captureHeight : next.height;
            if (display == null) {
                display = projection.createVirtualDisplay("iFruit", w, h, dpi,
                        DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, target, null, worker);
                if (display == null) throw new IllegalStateException("Display unavailable");
            } else {
                display.resize(w, h, dpi);
                display.setSurface(target);
            }
            motion = new ShareFrames.Motion();
            frames = next;
            canvas.drawColor(Color.BLACK);
            // A fold or rotation gets its own first-frame deadline.
            waitingSince = SystemClock.elapsedRealtime();
            haveFrame = false;
        } catch (RuntimeException failure) {
            main.post(() -> finishShare("Android stopped sharing this screen."));
        }
    }

    private void wakeProjection() {
        if (stopping || gpu == null) return;
        worker.removeCallbacks(nextPump);
        worker.postDelayed(nextPump, Math.max(0, earliest - SystemClock.elapsedRealtime()));
    }

    private void fallbackReader() {
        // Rebind the existing display without consuming another consent grant.
        android.util.Log.w("iFruitShare", "GPU capture failed, switching to image reader");
        useGpu = false;
        int w = frames.width, h = frames.height;
        frames = null;
        resize(w, h);
    }

    private boolean latest(long now) throws IOException {
        if (gpu != null) {
            if (!gpu.changed()) return false;
            frames.noteChange(now);
            earliest = frames.nextProjection(now);
            return true;
        }
        try (Image image = reader.acquireLatestImage()) {
            // A 25 Hz video often misses the 33 ms poll by just a few ms.
            // After an empty poll, wake on the next image during motion only.
            waitingForImage = image == null && video != null;
            if (image == null) return false;
            Image.Plane plane = image.getPlanes()[0];
            if (plane.getPixelStride() != 4 || image.getWidth() != frames.width
                    || image.getHeight() != frames.height) throw new IOException("Unsupported screen format");
            ShareFrames.pack(plane.getBuffer(), plane.getRowStride(), frames.width, frames.height, packed);
            if (!frames.changed(packed, now)) return false;
            input.copyPixelsFromBuffer(packed);
        }
        input.setHasAlpha(false);
        canvas.drawBitmap(input, frames.left(), frames.top(), null);
        return true;
    }

    private boolean sendLatest(ShareLink transport, long now, boolean changed) throws IOException {
        if (changed && transport.avc) {
            boolean moving = motion.change(now);
            if (moving || video != null) {
                try {
                    if (video == null) {
                        video = new ShareAvc(gpu);
                        transport.beginMotion();
                        // Return to the worker so queued projection callbacks
                        // can replace the old image before the first IDR.
                        if (motion.deferFirst(SystemClock.elapsedRealtime())) return false;
                    } else {
                        boolean refresh = transport.takeSync();
                        video.adjust(refresh || restartOnTcp, transport.behind());
                    }
                    long encoding = System.nanoTime();
                    byte[] encoded = video.encode(output);
                    measurements.encoded(System.nanoTime() - encoding);
                    if (restartOnTcp && !ShareTransport.independent(encoded)) {
                        // Use the same cold restart as an unsupported sync request.
                        // Keep the recovery upload outside the codec try block.
                        throw new IllegalStateException("Missing independent AVC restart");
                    }
                    restartOnTcp = false;
                    long sending = SystemClock.elapsedRealtime();
                    if (!stopping && transport.sendAvc(encoded, now)) {
                        video.noteWrite(SystemClock.elapsedRealtime() - sending);
                        return true;
                    }
                } catch (ShareLink.SwitchTransport transition) {
                    // A reliable still commits the switch even if motion
                    // stops. Keep the live codec only for UDP to TCP.
                    if (transition.toTcp) restartOnTcp = true;
                    else releaseVideo();
                    return sendJpeg(transport);
                } catch (IOException error) {
                    if (video != null) throw error; // Transport failure, never replay.
                } catch (RuntimeException codecError) {
                    if (restartOnTcp) {
                        releaseVideo();
                        return sendJpeg(transport);
                    }
                    android.util.Log.w("iFruitShare", "Encoder unavailable: " + codecError.getClass().getSimpleName());
                }
                android.util.Log.i("iFruitShare", "Falling back to JPEG");
                motion.failed();
                releaseVideo();
            }
        }
        // Send a final still even if the encoder buffered its most recent input.
        if (!changed) releaseVideo();
        return sendJpeg(transport);
    }

    private boolean sendJpeg(ShareLink transport) throws IOException {
        if (gpu != null) {
            try { gpu.snapshot(output); }
            catch (RuntimeException failed) {
                fallbackReader();
                return false;
            }
        }
        jpeg.reset();
        if (!output.compress(Bitmap.CompressFormat.JPEG, 75, jpeg) || jpeg.size() > 512 * 1024)
            throw new IOException("Image encoding failed");
        if (stopping) return false;
        transport.send(jpeg.toByteArray());
        return true;
    }

    private void pump() {
        if (stopping) return;
        long now = SystemClock.elapsedRealtime();
        try {
            boolean changed;
            try {
                changed = latest(now);
            } catch (RuntimeException failed) {
                if (gpu == null) throw failed;
                fallbackReader();
                if (!stopping) worker.post(nextPump);
                return;
            }
            ShareLink transport = link.get();
            if (stopping || transport == null) return;
            // A motion burst can end on a rejected picture. Do not leave its
            // response pending until the next change or a heartbeat.
            boolean rejected = !changed && video != null && !transport.drain();
            if (rejected) motion.failed();
            boolean still = video != null && (rejected || motion.idle(now));
            boolean sent = false;
            if (changed || still) {
                sent = sendLatest(transport, now, changed);
                if (sent) haveFrame = true;
            } else if (frames.heartbeat(now)) {
                transport.send(null);
                sent = true;
            }
            if (sent) {
                lastSend = SystemClock.elapsedRealtime();
                frames.sent(lastSend);
            }
            int period = frames.period(now);
            if (gpu != null && period > 33) earliest = now + period;
            // Timer and callback wakeups share one lower bound. An old
            // polling deadline must not consume a bunched image early.
            long finished = SystemClock.elapsedRealtime();
            long spent = finished - now;
            long delay = period - spent;
            if (gpu != null) delay = Math.max(delay, earliest - finished);
            if (!stopping) worker.postDelayed(nextPump, Math.max(1, delay));
        } catch (IOException | RuntimeException failure) {
            main.post(() -> finishShare("Sharing stopped. Check the connection and the Android tile."));
        }
    }
}
