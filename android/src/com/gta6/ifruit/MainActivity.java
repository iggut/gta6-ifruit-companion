package com.gta6.ifruit;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.util.Log;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

/**
 * iFruit Companion Android app (v0.2.0).
 *
 * Displays the live 512x1024 iFruit phone screen from GTA VI (PengVIn native mod via the
 * shared host relay, or Vodka/FruitBowl), turns touch/swipes/flicks/long-press into crisp
 * controller inputs with visual feedback, keeps the in-game phone synced to app lifecycle,
 * and uses persistent HTTP/1.1 Keep-Alive + TCP_NODELAY + zero-alloc MJPEG decoding.
 */
public class MainActivity extends Activity implements MjpegStream.Listener, TouchController.Callbacks {
    private static final String TAG = "iFruit";
    private static final long OPTIMISTIC_CURSOR_TTL_MS = 900L;

    private static final class FrameEntry {
        final MjpegStream owner;
        final Bitmap bitmap;
        final int slot;

        FrameEntry(MjpegStream owner, Bitmap bitmap, int slot) {
            this.owner = owner;
            this.bitmap = bitmap;
            this.slot = slot;
        }
    }

    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService io = Executors.newCachedThreadPool();
    private final ExecutorService inputExec = Executors.newSingleThreadExecutor();
    private final ExecutorService syncExec = Executors.newSingleThreadExecutor();

    private final GridDetector gridDetector = new GridDetector();
    private final AtomicReference<FrameEntry> pendingFrame = new AtomicReference<>();
    private final AtomicBoolean frameScheduled = new AtomicBoolean(false);
    private FrameEntry displayedFrame; // UI thread only

    private final Runnable showFrame = new Runnable() {
        @Override
        public void run() {
            frameScheduled.set(false);
            FrameEntry next = pendingFrame.getAndSet(null);
            if (next == null) return;
            if (!resumed || !viewing || next.owner != stream) {
                next.owner.releaseSlot(next.slot);
                return;
            }
            streamView.setImageBitmap(next.bitmap);
            FrameEntry prev = displayedFrame;
            displayedFrame = next;
            if (prev != null) {
                prev.owner.releaseSlot(prev.slot);
            }
        }
    };

    private final Runnable longPressRunnable = new Runnable() {
        @Override
        public void run() {
            if (resumed && viewing && touchController != null) {
                touchController.onLongPressTimer(wantPhoneOpen);
            }
        }
    };

    private ImageView streamView;
    private TouchOverlayView touchOverlay;
    private TextView statusText;
    private View controls;
    private Button btnLock;
    private ScrollView setupPanel;
    private EditText hostInput;
    private EditText tokenInput;
    private EditText pinInput;
    private CheckBox chkNaturalScroll;
    private CheckBox chkHaptics;
    private CheckBox chkOverlay;
    private CheckBox chkLockPortrait;
    private TextView setupMsg;
    private Button connectBtn;

    private MjpegStream stream;
    private Vibrator vibrator;
    private TouchController touchController;
    private VelocityTracker velocityTracker;

    private volatile boolean resumed;
    private volatile boolean viewing;
    private volatile boolean lastPhoneVisible;
    private volatile CompanionClient.Status lastStatus;
    private volatile int streamFps = 0;
    private volatile boolean wantPhoneOpen;
    private volatile boolean showingStowed;
    private volatile long lastOpenAttemptMs = 0;
    private volatile long lastFrameAt = 0;

    // Optimistic grid cursor for crisp back-to-back icon taps (UI thread only).
    private int predCol = -1;
    private int predRow = -1;
    private long predUntilMs = 0;

    private boolean hapticsEnabled = true;

    private final Runnable pollRunnable = new Runnable() {
        @Override
        public void run() {
            if (!resumed || !viewing) return;
            io.execute(() -> {
                try {
                    CompanionClient.Status s = CompanionClient.status(
                            Config.baseUrl(MainActivity.this),
                            Config.token(MainActivity.this),
                            Config.pin(MainActivity.this));
                    lastStatus = s;
                    lastPhoneVisible = s.phoneVisible;
                    long now = SystemClock.elapsedRealtime();
                    if (resumed && viewing && wantPhoneOpen && now - lastFrameAt > 5000
                            && now - lastOpenAttemptMs > 5000) {
                        lastOpenAttemptMs = now;
                        syncExec.execute(MainActivity.this::recoverPhone);
                    }
                    main.post(() -> {
                        if (resumed && viewing) showStatus(s);
                    });
                } catch (Exception e) {
                    main.post(() -> {
                        if (resumed && viewing) statusText.setText("! " + shortMsg(e));
                    });
                }
            });
            main.postDelayed(this, 1200);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(lp);
        }
        setContentView(R.layout.activity_main);

        streamView = findViewById(R.id.stream);
        touchOverlay = findViewById(R.id.touchOverlay);
        statusText = findViewById(R.id.status);
        controls = findViewById(R.id.controls);
        btnLock = findViewById(R.id.btnLock);
        setupPanel = findViewById(R.id.setup);
        hostInput = findViewById(R.id.hostInput);
        tokenInput = findViewById(R.id.tokenInput);
        pinInput = findViewById(R.id.pinInput);
        chkNaturalScroll = findViewById(R.id.chkNaturalScroll);
        chkHaptics = findViewById(R.id.chkHaptics);
        chkOverlay = findViewById(R.id.chkOverlay);
        chkLockPortrait = findViewById(R.id.chkLockPortrait);
        setupMsg = findViewById(R.id.setupMsg);
        connectBtn = findViewById(R.id.connectBtn);

        vibrator = (Vibrator) getSystemService(VIBRATOR_SERVICE);
        touchController = new TouchController(this, getResources().getDisplayMetrics().density);
        applyPreferences();

        streamView.setOnTouchListener((v, ev) -> onStreamTouch(ev));

        findViewById(R.id.btnBack).setOnClickListener(v -> {
            predUntilMs = 0L;
            touchOverlay.showBadge("BACK");
            sendInput("B", 55, false);
        });
        findViewById(R.id.btnLb).setOnClickListener(v -> {
            predUntilMs = 0L;
            touchOverlay.showBadge("LB");
            sendInput("LB", 55, false);
        });
        findViewById(R.id.btnRb).setOnClickListener(v -> {
            predUntilMs = 0L;
            touchOverlay.showBadge("RB");
            sendInput("RB", 55, false);
        });
        findViewById(R.id.btnAction).setOnClickListener(v -> {
            predUntilMs = 0L;
            touchOverlay.showBadge("X");
            sendInput("X", 55, false);
        });
        findViewById(R.id.btnY).setOnClickListener(v -> {
            predUntilMs = 0L;
            touchOverlay.showBadge("Y");
            sendInput("Y", 55, false);
        });
        btnLock.setOnClickListener(v -> {
            haptic(14);
            if (wantPhoneOpen) {
                wantPhoneOpen = false;
                statusText.setText("… stowing phone");
                syncExec.execute(this::stowPhone);
            } else {
                wantPhoneOpen = true;
                syncExec.execute(this::openPhoneIfNeeded);
            }
        });
        findViewById(R.id.btnSetup).setOnClickListener(v -> {
            if (lastPhoneVisible) syncExec.execute(this::stowPhone);
            showSetup();
        });
        connectBtn.setOnClickListener(v -> onConnectClicked());

        immersive(true);
        applyExtras(getIntent());
        if (!Config.configured(this)) showSetup();
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        if (touchController != null) {
            touchController.setDensity(getResources().getDisplayMetrics().density);
        }
        immersive(viewing);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        applyExtras(intent);
        if (resumed && Config.configured(this)) beginViewing();
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
        applyPreferences();
        if (!Config.configured(this)) {
            showSetup();
        } else {
            beginViewing();
        }
    }

    @Override
    protected void onPause() {
        resumed = false;
        main.removeCallbacks(pollRunnable);
        main.removeCallbacks(longPressRunnable);
        recycleVelocityTracker();
        boolean wasRendered = SystemClock.elapsedRealtime() - lastFrameAt < 3000;
        boolean wasViewing = viewing;
        wantPhoneOpen = false;
        super.onPause();
        if (wasViewing && (wasRendered || lastPhoneVisible)) {
            syncExec.execute(() -> {
                stowPhone();
                main.post(() -> {
                    if (!resumed) stopStream();
                });
            });
        } else {
            stopStream();
        }
    }

    @Override
    protected void onDestroy() {
        main.removeCallbacksAndMessages(null);
        recycleVelocityTracker();
        stopStream();
        CompanionClient.closeAll();
        io.shutdownNow();
        inputExec.shutdownNow();
        syncExec.shutdownNow();
        super.onDestroy();
    }

    @Override
    public void onBackPressed() {
        if (setupPanel.getVisibility() == View.VISIBLE && Config.configured(this)) {
            beginViewing();
            return;
        }
        if (viewing && wantPhoneOpen) {
            predUntilMs = 0L;
            touchOverlay.showBadge("BACK");
            sendInput("B", 55, false);
            return;
        }
        super.onBackPressed();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) immersive(viewing);
    }

    private void applyPreferences() {
        boolean natural = Config.naturalScroll(this);
        hapticsEnabled = Config.hapticsEnabled(this);
        boolean overlayOn = Config.showOverlay(this);
        boolean lockPort = Config.lockPortrait(this);
        touchController.setDensity(getResources().getDisplayMetrics().density);
        touchController.setNaturalScroll(natural);
        touchOverlay.setOverlayEnabled(overlayOn);
        setRequestedOrientation(lockPort
                ? ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
    }

    private void applyExtras(Intent it) {
        if (it == null) return;
        String h = it.getStringExtra("host");
        String t = it.getStringExtra("token");
        String p = it.getStringExtra("pin");
        if (h == null && t == null && p == null) return;
        Config.Parsed parsed = Config.parseInput(h != null ? h : Config.host(this),
                t != null ? t : Config.token(this));
        String pin = p != null ? p : Config.pin(this);
        if (!parsed.host.isEmpty() && !parsed.token.isEmpty()) {
            Config.save(this, parsed.host, parsed.token, pin);
        }
    }

    // ---------------------------------------------------------------- screens

    private void showSetup() {
        viewing = false;
        main.removeCallbacks(pollRunnable);
        main.removeCallbacks(longPressRunnable);
        stopStream();
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        hostInput.setText(Config.host(this));
        tokenInput.setText(Config.token(this));
        pinInput.setText(Config.pin(this));
        chkNaturalScroll.setChecked(Config.naturalScroll(this));
        chkHaptics.setChecked(Config.hapticsEnabled(this));
        chkOverlay.setChecked(Config.showOverlay(this));
        chkLockPortrait.setChecked(Config.lockPortrait(this));
        setupMsg.setText("");
        setupPanel.setVisibility(View.VISIBLE);
        controls.setVisibility(View.GONE);
        statusText.setVisibility(View.GONE);
        touchOverlay.setVisibility(View.GONE);
        immersive(false);
    }

    private void beginViewing() {
        viewing = true;
        setupPanel.setVisibility(View.GONE);
        controls.setVisibility(View.VISIBLE);
        statusText.setVisibility(View.VISIBLE);
        touchOverlay.setVisibility(View.VISIBLE);
        statusText.setText("Connecting…");
        lastPhoneVisible = false;
        wantPhoneOpen = true;
        showingStowed = false;
        predCol = -1;
        predRow = -1;
        btnLock.setText("STOW");
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        immersive(true);
        startStream();
        main.removeCallbacks(pollRunnable);
        main.post(pollRunnable);
        syncExec.execute(this::openPhoneIfNeeded);
    }

    private void onConnectClicked() {
        String rawHost = hostInput.getText().toString().trim();
        String rawToken = tokenInput.getText().toString().trim();
        String pin = pinInput.getText().toString().trim();
        Config.savePrefs(this,
                chkNaturalScroll.isChecked(),
                chkHaptics.isChecked(),
                chkOverlay.isChecked(),
                chkLockPortrait.isChecked());
        applyPreferences();

        Config.Parsed parsed = Config.parseInput(rawHost, rawToken);
        if (parsed.host.isEmpty() || parsed.token.isEmpty()) {
            setupMsg.setText("Enter the PC address (e.g. http://<pc-ip>:8768 for relay or :8765 for direct Vodka) and the token, or paste the pairing link.");
            return;
        }
        setupMsg.setText("Connecting…");
        connectBtn.setEnabled(false);
        io.execute(() -> {
            try {
                CompanionClient.Status s = CompanionClient.status(parsed.host, parsed.token, pin);
                Config.save(MainActivity.this, parsed.host, parsed.token, pin);
                lastStatus = s;
                main.post(() -> {
                    connectBtn.setEnabled(true);
                    setupMsg.setText("");
                    if (resumed) beginViewing();
                });
            } catch (Exception e) {
                main.post(() -> {
                    connectBtn.setEnabled(true);
                    setupMsg.setText("Connection failed: " + shortMsg(e));
                });
            }
        });
    }

    private void applyStowed() {
        if (showingStowed) return;
        showingStowed = true;
        predCol = -1;
        predRow = -1;
        stopStream();
        statusText.setText("○ phone stowed — tap OPEN or the screen");
        btnLock.setText("OPEN");
    }

    // ---------------------------------------------------------------- phone lifecycle sync

    /**
     * Checks /api/status immediately instead of sleeping 1.65s up front:
     * - If the game already reports phoneVisible, waits briefly for frames.
     * - Otherwise sends D-pad Up immediately to open the phone.
     */
    private void openPhoneIfNeeded() {
        main.post(() -> {
            if (wantPhoneOpen && viewing) {
                boolean restart = showingStowed || stream == null;
                showingStowed = false;
                btnLock.setText("STOW");
                if (restart && resumed) startStream();
            }
        });
        try {
            String b = Config.baseUrl(this), t = Config.token(this), p = Config.pin(this);
            if (SystemClock.elapsedRealtime() - lastFrameAt < 1000) return;

            boolean alreadyVisible = false;
            try {
                CompanionClient.Status s = CompanionClient.status(b, t, p);
                lastStatus = s;
                lastPhoneVisible = s.phoneVisible;
                alreadyVisible = s.phoneVisible && s.unlocked && s.frames > 0;
            } catch (Exception ignored) {}

            if (alreadyVisible) {
                for (int i = 0; i < 6; i++) {
                    if (SystemClock.elapsedRealtime() - lastFrameAt < 900) return;
                    Thread.sleep(100);
                }
            }
            if (!wantPhoneOpen || !resumed) return;
            pressUp(b, t, p);
            for (int i = 0; i < 10; i++) {
                Thread.sleep(120);
                if (SystemClock.elapsedRealtime() - lastFrameAt < 600) return;
            }
            if (!wantPhoneOpen || !resumed) return;
            pressUp(b, t, p);
        } catch (Exception e) {
            Log.w(TAG, "open failed: " + e);
        }
    }

    private void pressUp(String b, String t, String p) throws Exception {
        String r = CompanionClient.input(b, t, p, "UP", 65);
        if (r != null && r.contains("\"ok\":false")) CompanionClient.unlock(b, t, p);
    }

    private void recoverPhone() {
        try {
            pressUp(Config.baseUrl(this), Config.token(this), Config.pin(this));
        } catch (Exception e) {
            Log.w(TAG, "recover failed: " + e);
        }
    }

    private void stowPhone() {
        try {
            String base = Config.baseUrl(this), token = Config.token(this), pin = Config.pin(this);
            // Prefer server-side / relay-side multi-level stow (never presses B/Esc after closed).
            String resp = null;
            try {
                resp = CompanionClient.lock(base, token, pin);
            } catch (Exception e) {
                Log.w(TAG, "lock request failed: " + e);
            }
            if (resp != null && resp.contains("\"stowing\":true")) {
                // Keep stream alive briefly while the server/relay completes stow so 3P stays latched.
                for (int i = 0; i < 6; i++) {
                    if (!resumed || wantPhoneOpen) break;
                    Thread.sleep(180);
                    try {
                        CompanionClient.Status s = CompanionClient.status(base, token, pin);
                        lastStatus = s;
                        lastPhoneVisible = s.phoneVisible;
                        if (!s.phoneVisible) break;
                    } catch (Exception ignored) {
                        break;
                    }
                }
                return;
            }

            // Direct Vodka fallback (no relay): check phoneVisible BEFORE every B press to avoid crouching.
            for (int i = 0; i < 8; i++) {
                if (wantPhoneOpen) break;
                CompanionClient.Status s;
                try {
                    s = CompanionClient.status(base, token, pin);
                    lastStatus = s;
                    lastPhoneVisible = s.phoneVisible;
                } catch (Exception e) {
                    break;
                }
                if (!s.phoneVisible) break;
                try {
                    CompanionClient.input(base, token, pin, "B", 55, false);
                } catch (Exception e) {
                    break;
                }
                Thread.sleep(280);
            }
        } catch (Exception e) {
            Log.w(TAG, "stow failed: " + e);
        } finally {
            main.post(() -> {
                if (!wantPhoneOpen && viewing && resumed) applyStowed();
            });
        }
    }

    // ---------------------------------------------------------------- stream + status

    private void startStream() {
        stopStream();
        MjpegStream s = new MjpegStream(
                CompanionClient.streamUrl(Config.baseUrl(this), Config.token(this), Config.pin(this)), this);
        stream = s;
        Thread t = new Thread(s, "mjpeg-stream");
        t.setDaemon(true);
        t.start();
    }

    private void stopStream() {
        MjpegStream s = stream;
        stream = null;
        if (s != null) s.stop();
        streamView.setImageBitmap(null);
        FrameEntry pending = pendingFrame.getAndSet(null);
        if (pending != null) pending.owner.releaseSlot(pending.slot);
        FrameEntry disp = displayedFrame;
        displayedFrame = null;
        if (disp != null) disp.owner.releaseSlot(disp.slot);
    }

    private void showStatus(CompanionClient.Status s) {
        if (!wantPhoneOpen) {
            applyStowed();
            return;
        }
        if (showingStowed) {
            showingStowed = false;
            btnLock.setText("STOW");
        }
        boolean live = SystemClock.elapsedRealtime() - lastFrameAt < 2500;
        StringBuilder b = new StringBuilder(live ? "● live" : "◌ connecting…");
        if (!s.app.isEmpty()) b.append(" · ").append(s.app);
        if (!s.mode.isEmpty()) b.append(" · ").append(s.mode);
        if (s.width > 0) b.append(" · ").append(s.width).append("×").append(s.height);
        if (streamFps > 0) b.append(" · ").append(streamFps).append(" fps");
        long rtt = CompanionClient.lastRttMs();
        if (rtt >= 0) b.append(" · ").append(rtt).append(" ms");
        if (s.thirdPersonPhone) b.append(" · 3P");
        String text = b.toString();
        if (!text.equals(statusText.getText().toString())) statusText.setText(text);
    }

    @Override
    public void onFrame(Bitmap frame, int slot, int fps) {
        MjpegStream owner = stream;
        if (owner == null || !resumed || !viewing) {
            if (owner != null) owner.releaseSlot(slot);
            return;
        }
        lastFrameAt = SystemClock.elapsedRealtime();
        if (fps >= 0) streamFps = fps;
        FrameEntry old = pendingFrame.getAndSet(new FrameEntry(owner, frame, slot));
        if (old != null) old.owner.releaseSlot(old.slot);
        if (frameScheduled.compareAndSet(false, true)) main.post(showFrame);
    }

    @Override
    public void onState(String message, boolean live) {
        main.post(() -> {
            if (!resumed || !viewing) return;
            statusText.setText((live ? "● " : "… ") + message);
        });
    }

    // ---------------------------------------------------------------- touch + input

    private void recycleVelocityTracker() {
        if (velocityTracker != null) {
            velocityTracker.recycle();
            velocityTracker = null;
        }
    }

    private boolean onStreamTouch(MotionEvent ev) {
        int action = ev.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            recycleVelocityTracker();
            velocityTracker = VelocityTracker.obtain();
        }
        if (velocityTracker != null) {
            velocityTracker.addMovement(ev);
        }

        switch (action) {
            case MotionEvent.ACTION_DOWN:
                touchController.onDown(ev.getX(), ev.getY(), ev.getEventTime());
                main.removeCallbacks(longPressRunnable);
                if (wantPhoneOpen) {
                    main.postDelayed(longPressRunnable, TouchController.LONG_PRESS_MS);
                }
                return true;
            case MotionEvent.ACTION_POINTER_DOWN:
                main.removeCallbacks(longPressRunnable);
                touchController.onPointerDown(ev.getPointerCount());
                return true;
            case MotionEvent.ACTION_MOVE: {
                boolean cancelLp = touchController.onMove(ev.getX(), ev.getY(), wantPhoneOpen);
                if (cancelLp) {
                    main.removeCallbacks(longPressRunnable);
                }
                return true;
            }
            case MotionEvent.ACTION_UP: {
                main.removeCallbacks(longPressRunnable);
                float vx = 0f, vy = 0f;
                if (velocityTracker != null) {
                    velocityTracker.computeCurrentVelocity(1000);
                    vx = velocityTracker.getXVelocity();
                    vy = velocityTracker.getYVelocity();
                }
                touchController.onUp(ev.getX(), ev.getY(), ev.getEventTime(), vx, vy, wantPhoneOpen);
                recycleVelocityTracker();
                return true;
            }
            case MotionEvent.ACTION_CANCEL:
                main.removeCallbacks(longPressRunnable);
                touchController.onCancel();
                recycleVelocityTracker();
                return true;
            default:
                return true;
        }
    }

    // TouchController.Callbacks

    @Override
    public void onTap(float x, float y) {
        touchOverlay.showTap(x, y);
        handleTap(x, y);
    }

    @Override
    public void onDirection(String btn, int ms, float x, float y) {
        predUntilMs = 0L; // Manual D-pad move invalidates optimistic icon prediction.
        touchOverlay.showSwipe(btn, x, y);
        sendInput(btn, ms, false);
    }

    @Override
    public void onBack(float x, float y) {
        predUntilMs = 0L;
        touchOverlay.showBadge("BACK");
        sendInput("B", 55, false);
    }

    @Override
    public void onAction(float x, float y) {
        haptic(20);
        touchOverlay.showBadge("X");
        sendInput("X", 55, false);
    }

    @Override
    public void onWake() {
        haptic(14);
        wantPhoneOpen = true;
        syncExec.execute(this::openPhoneIfNeeded);
    }

    private void sendInput(String btn, int ms, boolean replace) {
        haptic(10);
        inputExec.execute(() -> {
            try {
                CompanionClient.input(
                        Config.baseUrl(MainActivity.this),
                        Config.token(MainActivity.this),
                        Config.pin(MainActivity.this),
                        btn, ms, replace);
            } catch (Exception e) {
                Log.w(TAG, "input " + btn + " failed: " + e);
            }
        });
    }

    private void handleTap(float vx, float vy) {
        if (SystemClock.elapsedRealtime() - lastFrameAt > 1500) {
            lastOpenAttemptMs = SystemClock.elapsedRealtime();
            syncExec.execute(this::recoverPhone);
            return;
        }
        float w = streamView.getWidth(), h = streamView.getHeight();
        FrameEntry cur = displayedFrame;
        if (w > 0 && h > 0 && cur != null && cur.bitmap != null
                && cur.bitmap.getWidth() == GridDetector.STREAM_W
                && cur.bitmap.getHeight() == GridDetector.STREAM_H) {
            float sc = Math.min(w / GridDetector.STREAM_W, h / GridDetector.STREAM_H);
            float ox = (w - GridDetector.STREAM_W * sc) * 0.5f;
            float oy = (h - GridDetector.STREAM_H * sc) * 0.5f;
            float sx = (vx - ox) / sc;
            float sy = (vy - oy) / sc;

            if (sx >= 44f && sx <= 470f && sy >= 330f && sy <= 800f) {
                long now = SystemClock.elapsedRealtime();
                int curCol = -1, curRow = -1;
                if (predCol >= 0 && predRow >= 0 && now < predUntilMs) {
                    curCol = predCol;
                    curRow = predRow;
                } else {
                    GridDetector.RingResult ring = gridDetector.detect(cur.bitmap);
                    if (ring != null) {
                        curCol = GridDetector.nearestCol(ring.cx);
                        curRow = GridDetector.nearestRow(ring.cy);
                    }
                }
                if (curCol >= 0 && curRow >= 0) {
                    int tgtCol = GridDetector.nearestCol(sx);
                    int tgtRow = GridDetector.nearestRow(sy);
                    int dCol = tgtCol - curCol;
                    int dRow = tgtRow - curRow;
                    touchOverlay.showTargetRing(GridDetector.GRID_COLS[tgtCol], GridDetector.GRID_ROWS[tgtRow], 45f);
                    predCol = tgtCol;
                    predRow = tgtRow;
                    predUntilMs = now + OPTIMISTIC_CURSOR_TTL_MS;
                    if (dRow == 0 && dCol == 0) {
                        predUntilMs = 0L;
                        sendInput("A", 55, false);
                    } else {
                        navigateRelative(dCol, dRow);
                    }
                    return;
                }
            }
        }
        predUntilMs = 0L;
        sendInput("A", 55, false);
    }

    private void navigateRelative(int dCol, int dRow) {
        final List<String> seq = new ArrayList<>(Math.abs(dCol) + Math.abs(dRow) + 1);
        String hk = dCol > 0 ? "RIGHT" : "LEFT";
        String vk = dRow > 0 ? "DOWN" : "UP";
        for (int i = 0; i < Math.abs(dCol); i++) seq.add(hk);
        for (int i = 0; i < Math.abs(dRow); i++) seq.add(vk);
        seq.add("A");
        // Final "A" opens the app/item and leaves the home grid, so clear optimistic cursor state.
        predUntilMs = 0L;
        haptic(10);

        CompanionClient.Status st = lastStatus;
        final boolean useBatch = st != null && st.batchInput;
        inputExec.execute(() -> {
            try {
                String b = Config.baseUrl(this), t = Config.token(this), p = Config.pin(this);
                if (useBatch) {
                    CompanionClient.inputSeq(b, t, p, seq, 55, true);
                } else {
                    for (int i = 0; i < seq.size(); i++) {
                        String k = seq.get(i);
                        boolean last = i == seq.size() - 1;
                        CompanionClient.input(b, t, p, k, 55, false);
                        if (!last) Thread.sleep(100);
                    }
                }
            } catch (Exception e) {
                Log.w(TAG, "navigate failed: " + e);
            }
        });
    }

    private void haptic(int ms) {
        if (!hapticsEnabled) return;
        try {
            if (vibrator == null || !vibrator.hasVibrator()) return;
            if (Build.VERSION.SDK_INT >= 26) {
                vibrator.vibrate(VibrationEffect.createOneShot(ms, VibrationEffect.DEFAULT_AMPLITUDE));
            } else {
                vibrator.vibrate(ms);
            }
        } catch (Exception ignored) {}
    }

    private void immersive(boolean on) {
        View decor = getWindow().getDecorView();
        int flags = on
                ? (View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION)
                : View.SYSTEM_UI_FLAG_VISIBLE;
        decor.setSystemUiVisibility(flags);
    }

    private static String shortMsg(Throwable e) {
        String m = e.getMessage();
        if (m == null) m = e.getClass().getSimpleName();
        return m.length() > 90 ? m.substring(0, 90) : m;
    }
}
