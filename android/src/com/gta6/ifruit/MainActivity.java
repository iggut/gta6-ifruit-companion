package com.gta6.ifruit;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.text.InputType;
import android.util.Log;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

/**
 * iFruit Companion Android app.
 *
 * Shows the in-game phone stream from GTA VI (PengVIn native mod via the shared host
 * relay, or Vodka/FruitBowl), turns the touchscreen into A/B/X/D-pad input, and keeps
 * the in-game phone in step with the real phone: opening iFruit opens the phone, leaving
 * iFruit (Home, app switch, or locking the screen) stows it, and unlocking only brings
 * it back when iFruit is the app in front.
 */
public class MainActivity extends Activity implements MjpegStream.Listener {
    private static final String TAG = "iFruit";
    private static final float TAP_SLOP_DP = 24f;
    private static final float SWIPE_MIN_DP = 48f;
    private static final long TAP_MAX_MS = 450L;
    private static final long SWIPE_MAX_MS = 700L;

    // In-game iFruit home grid, measured on the 512x1024 stream: 4 columns x 4 rows of circular
    // icons (bottom-right cell is empty). A selected icon draws a thin white ring around it.
    private static final float[] GRID_COLS = {101f, 205f, 306f, 410f};
    private static final float[] GRID_ROWS = {400f, 512f, 628f, 744f};
    private static final float ROW_SPACING = 113f;   // measured; rows shift a little between screens
    private static final float RING_SCORE_MIN = 0.55f;

    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService io = Executors.newCachedThreadPool();
    private final ExecutorService inputExec = Executors.newSingleThreadExecutor();
    // Phone open/stow flows run one at a time, in order (pause stow, resume open...).
    private final ExecutorService syncExec = Executors.newSingleThreadExecutor();

    // Latest-frame-only handoff: the stream thread replaces the pending frame and posts at
    // most one draw runnable, so a slow UI never builds a queue (and never drifts behind).
    private final AtomicReference<Bitmap> pendingFrame = new AtomicReference<>();
    private final AtomicBoolean frameScheduled = new AtomicBoolean(false);
    private final Runnable showFrame = new Runnable() {
        @Override
        public void run() {
            frameScheduled.set(false);
            Bitmap b = pendingFrame.getAndSet(null);
            if (b == null) return;
            if (!resumed || !viewing) return;
            streamView.setImageBitmap(b);
        }
    };

    private ImageView streamView;
    private TextView statusText;
    private View controls;
    private ScrollView setupPanel;
    private EditText hostInput;
    private EditText tokenInput;
    private EditText pinInput;
    private TextView setupMsg;
    private Button connectBtn;

    private MjpegStream stream;
    private Vibrator vibrator;

    private volatile boolean resumed;
    private volatile boolean viewing;
    private volatile boolean lastPhoneVisible;
    private volatile CompanionClient.Status lastStatus;
    private volatile int streamFps = 0;
    // The user's intent for this viewing session: phone should be out while iFruit is in front.
    private volatile boolean wantPhoneOpen;
    private volatile boolean showingStowed;
    private volatile long lastOpenAttemptMs = 0;
    private volatile long lastFrameAt = 0;   // elapsedRealtime of the newest decoded frame
    private volatile int ringCx = -1, ringCy = -1, ringR = 0;  // selection ring on the home grid

    // touch gesture state
    private float downX, downY, density;
    private long downT;
    private int maxPointers;
    private float lastX, lastY, dragAccX, dragAccY;
    private boolean dragSent;

    private final Runnable pollRunnable = new Runnable() {
        @Override
        public void run() {
            if (!resumed || !viewing) return;
            io.execute(() -> {
                try {
                    CompanionClient.Status s = CompanionClient.status(
                            Config.baseUrl(MainActivity.this), Config.token(MainActivity.this), Config.pin(MainActivity.this));
                    lastStatus = s;
                    lastPhoneVisible = s.phoneVisible;
                    long now = SystemClock.elapsedRealtime();
                    // The phone fields can be stale when no capture is running; frames are the
                    // truth. No frames for 5s while iFruit should be up -> toggle and re-check.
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
            main.postDelayed(this, 1500);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_main);

        streamView = findViewById(R.id.stream);
        statusText = findViewById(R.id.status);
        controls = findViewById(R.id.controls);
        setupPanel = findViewById(R.id.setup);
        hostInput = findViewById(R.id.hostInput);
        tokenInput = findViewById(R.id.tokenInput);
        pinInput = findViewById(R.id.pinInput);
        setupMsg = findViewById(R.id.setupMsg);
        connectBtn = findViewById(R.id.connectBtn);

        density = getResources().getDisplayMetrics().density;
        vibrator = (Vibrator) getSystemService(VIBRATOR_SERVICE);

        streamView.setOnTouchListener((v, ev) -> onStreamTouch(ev));

        findViewById(R.id.btnBack).setOnClickListener(v -> sendInput("B", 80));
        findViewById(R.id.btnLb).setOnClickListener(v -> sendInput("LB", 80));
        findViewById(R.id.btnRb).setOnClickListener(v -> sendInput("RB", 80));
        findViewById(R.id.btnAction).setOnClickListener(v -> sendInput("X", 80));
        findViewById(R.id.btnLock).setOnClickListener(v -> {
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
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        applyExtras(intent);
        if (resumed && Config.configured(this)) beginViewing();
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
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
        boolean wasRendered = SystemClock.elapsedRealtime() - lastFrameAt < 3000;
        boolean wasViewing = viewing;
        wantPhoneOpen = false;
        super.onPause();
        // Leaving iFruit (Home, app switch, or locking the Fold7) stows the in-game phone.
        if (wasViewing && wasRendered) {
            // keep the stream alive for the frame-based stow detection, then close it
            syncExec.execute(() -> {
                stowPhone();
                main.post(() -> { if (!resumed) stopStream(); });
            });
        } else {
            stopStream();
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) immersive(viewing);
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
        if (!parsed.host.isEmpty() && parsed.token != null && !parsed.token.isEmpty()) {
            Config.save(this, parsed.host, parsed.token, pin);
        }
    }

    // ---------------------------------------------------------------- screens

    private void showSetup() {
        viewing = false;
        main.removeCallbacks(pollRunnable);
        stopStream();
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        hostInput.setText(Config.host(this));
        tokenInput.setText(Config.token(this));
        pinInput.setText(Config.pin(this));
        setupMsg.setText("");
        setupPanel.setVisibility(View.VISIBLE);
        controls.setVisibility(View.GONE);
        statusText.setVisibility(View.GONE);
        streamView.setImageBitmap(null);
        immersive(false);
    }

    private void beginViewing() {
        viewing = true;
        setupPanel.setVisibility(View.GONE);
        controls.setVisibility(View.VISIBLE);
        statusText.setVisibility(View.VISIBLE);
        statusText.setText("Connecting…");
        lastPhoneVisible = false;
        wantPhoneOpen = true;
        showingStowed = false;
        ((Button) findViewById(R.id.btnLock)).setText("STOW");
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
        Config.Parsed parsed = Config.parseInput(rawHost, rawToken);
        if (parsed.host.isEmpty() || parsed.token == null || parsed.token.isEmpty()) {
            setupMsg.setText("Enter the PC address (e.g. http://<pc-ip>:8768 or :8765 for direct Vodka) and the token, or paste the pairing link.");
            return;
        }
        setupMsg.setText("Connecting…");
        connectBtn.setEnabled(false);
        io.execute(() -> {
            try {
                CompanionClient.status(parsed.host, parsed.token, pin);
                Config.save(MainActivity.this, parsed.host, parsed.token, pin);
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

    /** Phone is stowed on purpose: blank the stale frame and offer OPEN. */
    private void applyStowed() {
        if (showingStowed) return;
        showingStowed = true;
        streamView.setImageBitmap(null);
        stopStream();
        statusText.setText("○ phone stowed — tap OPEN or the screen to bring iFruit back");
        ((Button) findViewById(R.id.btnLock)).setText("OPEN");
    }

    // ---------------------------------------------------------------- phone lifecycle sync

    /** Opens the in-game phone if it is not already up (D-pad Up toggles, so never send it blind). */
    private void openPhoneIfNeeded() {
        main.post(() -> {
            if (wantPhoneOpen && viewing) {
                boolean restart = showingStowed || stream == null;
                showingStowed = false;
                ((Button) findViewById(R.id.btnLock)).setText("STOW");
                if (restart && resumed) startStream();
            }
        });
        try {
            String b = Config.baseUrl(this), t = Config.token(this), p = Config.pin(this);
            // Frames are the truth: if the stream is already delivering the phone is up and the
            // status fields (which can be stale when capture stopped) do not matter.
            for (int i = 0; i < 11; i++) {
                if (SystemClock.elapsedRealtime() - lastFrameAt < 1200) return;
                Thread.sleep(150);
            }
            pressUp(b, t, p);                      // toggles the phone (D-pad Up)
            for (int i = 0; i < 12; i++) {
                Thread.sleep(150);
                if (SystemClock.elapsedRealtime() - lastFrameAt < 700) return;
            }
            pressUp(b, t, p);                      // first press not picked up - try once more
        } catch (Exception e) {
            Log.w(TAG, "open failed: " + e);
        }
    }

    /** D-pad Up toggle that works in both plugin states: /api/input when the session is live,
     *  /api/unlock (which also re-arms the session and presses Up) when the plugin is locked. */
    private void pressUp(String b, String t, String p) throws Exception {
        String r = CompanionClient.input(b, t, p, "UP", 70);
        if (r != null && r.contains("\"ok\":false")) CompanionClient.unlock(b, t, p);
    }

    /** Inconsistent state (no frames while iFruit should be up): one D-pad Up toggle and the
     *  next frames, or the next watchdog tick, settle it. */
    private void recoverPhone() {
        try {
            pressUp(Config.baseUrl(this), Config.token(this), Config.pin(this));
        } catch (Exception e) {
            Log.w(TAG, "recover failed: " + e);
        }
    }

    /**
     * Stows the in-game phone: one B per level (app screen -> home grid -> stowed).
     * B goes through /api/input so the plugin session and the frame stream stay live, which
     * makes the incoming frames the truth: they stop exactly when the phone is put away.
     */
    private void stowPhone() {
        try {
            String base = Config.baseUrl(this), token = Config.token(this), pin = Config.pin(this);
            boolean rendering = SystemClock.elapsedRealtime() - lastFrameAt < 1500;
            if (!rendering) {
                CompanionClient.Status s = CompanionClient.status(base, token, pin);
                lastPhoneVisible = s.phoneVisible && s.unlocked;
                if (lastPhoneVisible) CompanionClient.lock(base, token, pin);   // stream dead: best-effort single B
            } else {
                for (int i = 0; i < 6; i++) {
                    if (SystemClock.elapsedRealtime() - lastFrameAt > 900) break;   // frames stopped: phone away
                    try {
                        CompanionClient.input(base, token, pin, "B", 70);
                    } catch (Exception e) {
                        CompanionClient.lock(base, token, pin);
                    }
                    Thread.sleep(500);
                }
                lastPhoneVisible = SystemClock.elapsedRealtime() - lastFrameAt < 900;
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
    }

    private void showStatus(CompanionClient.Status s) {
        if (!wantPhoneOpen) {
            applyStowed();
            return;
        }
        if (showingStowed) {
            showingStowed = false;
            ((Button) findViewById(R.id.btnLock)).setText("STOW");
        }
        boolean live = SystemClock.elapsedRealtime() - lastFrameAt < 2500;
        String st = live ? "● live" : "◌ connecting…";
        StringBuilder b = new StringBuilder(st);
        if (!s.app.isEmpty()) b.append(" · ").append(s.app);
        if (!s.mode.isEmpty()) b.append("/").append(s.mode);
        if (s.width > 0) b.append(" · ").append(s.width).append("×").append(s.height);
        if (s.frames > 0) b.append(" · f").append(s.frames);
        if (streamFps > 0) b.append(" · ").append(streamFps).append("/s");
        String text = b.toString();
        if (!text.equals(statusText.getText().toString())) statusText.setText(text);
    }

    @Override
    public void onFrame(Bitmap frame, int fps) {
        lastFrameAt = SystemClock.elapsedRealtime();
        detectRing(frame);
        if (fps >= 0) streamFps = fps;
        pendingFrame.set(frame);
        if (frameScheduled.compareAndSet(false, true)) main.post(showFrame);
    }

    /** Finds the thin white selection ring on the home grid (its position shifts a little with
     *  the layout, so it is searched instead of assumed): coarse 8-direction scan, then a
     *  thinness check that rejects white app content. */
    private void detectRing(Bitmap b) {
        int w = b.getWidth(), h = b.getHeight();
        if (w != 512 || h != 1024) { ringCx = -1; return; }
        int[] px = new int[w * h];
        b.getPixels(px, 0, w, 0, 0, w, h);
        boolean[] mask = new boolean[w * h];
        for (int i = 0; i < px.length; i++) {
            int p = px[i];
            mask[i] = ((p >> 16) & 0xff) > 195 && ((p >> 8) & 0xff) > 195 && (p & 0xff) > 195;
        }
        int bestCx = -1, bestCy = -1, bestR = 0, refined = 0;
        float bestScore = 0f;
        outer:
        for (int cy = 330; cy <= 790; cy += 6) {
            for (int cx = 44; cx <= 470; cx += 6) {
                int hit = 0;
                for (int a = 0; a < 360; a += 45) {
                    double t = Math.toRadians(a), ct = Math.cos(t), st = Math.sin(t);
                    boolean ok = false;
                    for (int rr = 34; rr <= 44; rr += 2) {
                        if (isMask(mask, w, h, cx + ct * rr, cy + st * rr)) { ok = true; break; }
                    }
                    if (ok) hit++;
                }
                if (hit < 7) continue;
                for (int cy2 = cy - 3; cy2 <= cy + 3; cy2 += 3) {
                    for (int cx2 = cx - 3; cx2 <= cx + 3; cx2 += 3) {
                        for (int r = 36; r <= 42; r += 3) {
                            int thin = 0, tot = 0;
                            for (int a = 0; a < 360; a += 10) {
                                tot++;
                                double t = Math.toRadians(a), ct = Math.cos(t), st = Math.sin(t);
                                boolean rw = false;
                                for (int k = -2; k <= 2 && !rw; k += 2) {
                                    if (isMask(mask, w, h, cx2 + ct * (r + k), cy2 + st * (r + k))) rw = true;
                                }
                                if (rw && !isMask(mask, w, h, cx2 + ct * (r - 6), cy2 + st * (r - 6))
                                        && !isMask(mask, w, h, cx2 + ct * (r + 6), cy2 + st * (r + 6))
                                        && !isMask(mask, w, h, cx2 + ct * (r + 8), cy2 + st * (r + 8))) {
                                    thin++;
                                }
                            }
                            float sc = thin / (float) tot;
                            if (sc > bestScore) { bestScore = sc; bestCx = cx2; bestCy = cy2; bestR = r; }
                        }
                    }
                }
                if (++refined > 60) break outer;
            }
        }
        if (bestScore >= RING_SCORE_MIN) { ringCx = bestCx; ringCy = bestCy; ringR = bestR; }
        else { ringCx = -1; ringCy = -1; }
    }

    private static boolean isMask(boolean[] mask, int w, int h, double xf, double yf) {
        int x = (int) Math.round(xf), y = (int) Math.round(yf);
        return x >= 0 && y >= 0 && x < w && y < h && mask[y * w + x];
    }

    @Override
    public void onState(String message, boolean live) {
        main.post(() -> {
            if (!resumed || !viewing) return;
            statusText.setText((live ? "● " : "… ") + message);
        });
    }

    // ---------------------------------------------------------------- input

    private void sendInput(String btn, int ms) {
        haptic();
        inputExec.execute(() -> {
            try {
                CompanionClient.input(Config.baseUrl(MainActivity.this), Config.token(MainActivity.this),
                        Config.pin(MainActivity.this), btn, ms);
            } catch (Exception e) {
                Log.w(TAG, "input " + btn + " failed: " + e);
            }
        });
    }

    private boolean onStreamTouch(MotionEvent ev) {
        switch (ev.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                downX = lastX = ev.getX();
                downY = lastY = ev.getY();
                dragAccX = dragAccY = 0f;
                dragSent = false;
                downT = SystemClock.uptimeMillis();
                maxPointers = 1;
                return true;
            case MotionEvent.ACTION_POINTER_DOWN:
                maxPointers = Math.max(maxPointers, ev.getPointerCount());
                return true;
            case MotionEvent.ACTION_MOVE: {
                if (!wantPhoneOpen || maxPointers != 1) return true;
                float x = ev.getX(), y = ev.getY();
                dragAccX += x - lastX;
                dragAccY += y - lastY;
                lastX = x;
                lastY = y;
                float step = 70f * density;   // about one icon cell
                while (Math.abs(dragAccX) >= step || Math.abs(dragAccY) >= step) {
                    if (Math.abs(dragAccX) >= step) {
                        sendInput(dragAccX > 0 ? "RIGHT" : "LEFT", 60);
                        dragAccX -= Math.signum(dragAccX) * step;
                    } else {
                        sendInput(dragAccY > 0 ? "DOWN" : "UP", 60);
                        dragAccY -= Math.signum(dragAccY) * step;
                    }
                    dragSent = true;
                }
                return true;
            }
            case MotionEvent.ACTION_UP: {
                float dx = ev.getX() - downX;
                float dy = ev.getY() - downY;
                double dist = Math.hypot(dx, dy);
                long dt = SystemClock.uptimeMillis() - downT;
                float tapSlop = TAP_SLOP_DP * density;
                float swipeMin = SWIPE_MIN_DP * density;
                if (!wantPhoneOpen) {
                    if (dist < swipeMin && dt < TAP_MAX_MS) {
                        wantPhoneOpen = true;
                        syncExec.execute(this::openPhoneIfNeeded);
                    }
                    return true;
                }
                if (maxPointers >= 2 && dist < swipeMin && dt < TAP_MAX_MS) {
                    sendInput("B", 70);                      // two-finger tap = B
                } else if (!dragSent && dist < tapSlop && dt < TAP_MAX_MS) {
                    handleTap(ev.getX(), ev.getY());         // tap: icon under the finger, else A
                } else if (!dragSent && dist >= swipeMin && dt < SWIPE_MAX_MS) {
                    if (Math.abs(dx) > Math.abs(dy)) {
                        sendInput(dx > 0 ? "RIGHT" : "LEFT", 110);
                    } else {
                        sendInput(dy > 0 ? "DOWN" : "UP", 110);
                    }
                }
                return true;
            }
            case MotionEvent.ACTION_CANCEL:
                return true;
            default:
                return true;
        }
    }

    /** A tap on the mirrored home grid: walk the highlight from the ring position to the icon
     *  under the finger, then press A. Anywhere else (or when no ring is visible) a tap is A. */
    private void handleTap(float vx, float vy) {
        if (SystemClock.elapsedRealtime() - lastFrameAt > 1500) {
            // screen is stale (phone hidden in game or stream stalled): wake it instead of
            // sending an A press into normal gameplay
            lastOpenAttemptMs = SystemClock.elapsedRealtime();
            syncExec.execute(this::recoverPhone);
            return;
        }
        float w = streamView.getWidth(), h = streamView.getHeight();
        int rcx = ringCx, rcy = ringCy;
        if (w > 0 && h > 0 && rcx >= 0) {
            float sc = Math.min(w / 512f, h / 1024f);
            float ox = (w - 512f * sc) / 2f, oy = (h - 1024f * sc) / 2f;
            float sx = (vx - ox) / sc, sy = (vy - oy) / sc;
            if (sx >= 44f && sx <= 470f && sy >= 330f && sy <= 800f) {
                int curCol = 0, tgtCol = 0;
                float bd = Float.MAX_VALUE;
                for (int c = 0; c < 4; c++) {
                    float d = Math.abs(rcx - GRID_COLS[c]);
                    if (d < bd) { bd = d; curCol = c; }
                }
                bd = Float.MAX_VALUE;
                for (int c = 0; c < 4; c++) {
                    float d = Math.abs(sx - GRID_COLS[c]);
                    if (d < bd) { bd = d; tgtCol = c; }
                }
                int dRow = Math.round((sy - rcy) / ROW_SPACING);
                if (Math.abs(dRow) <= 3) {
                    int dCol = tgtCol - curCol;
                    if (dRow == 0 && dCol == 0) {
                        sendInput("A", 70);
                    } else {
                        navigateRelative(dCol, dRow);
                    }
                    return;
                }
            }
        }
        sendInput("A", 70);
    }

    /** Walks the iFruit highlight across the grid with D-pad presses, then presses A. */
    private void navigateRelative(int dCol, int dRow) {
        final java.util.List<String> seq = new java.util.ArrayList<>();
        String hk = dCol > 0 ? "RIGHT" : "LEFT";
        String vk = dRow > 0 ? "DOWN" : "UP";
        for (int i = 0; i < Math.abs(dCol); i++) seq.add(hk);
        for (int i = 0; i < Math.abs(dRow); i++) seq.add(vk);
        haptic();
        inputExec.execute(() -> {
            try {
                String b = Config.baseUrl(this), t = Config.token(this), p = Config.pin(this);
                for (String k : seq) {
                    CompanionClient.input(b, t, p, k, 55);
                    Thread.sleep(150);   // let each D-pad press release before the next one
                }
                CompanionClient.input(b, t, p, "A", 70);
            } catch (Exception e) {
                Log.w(TAG, "navigate failed: " + e);
            }
        });
    }

    private void haptic() {
        try {
            if (vibrator == null || !vibrator.hasVibrator()) return;
            if (Build.VERSION.SDK_INT >= 26) {
                vibrator.vibrate(VibrationEffect.createOneShot(12, 120));
            } else {
                vibrator.vibrate(12);
            }
        } catch (Exception ignored) {}
    }

    // ---------------------------------------------------------------- misc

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
