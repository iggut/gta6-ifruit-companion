package com.gta6.ifruit;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.SharedPreferences;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;
import android.widget.Toast;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** An immersive viewer. Only the active session may publish frames or receive touches. */
public final class MainActivity extends Activity implements MjpegStream.Listener, TouchController.Callbacks {
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService polls = Executors.newSingleThreadExecutor();
    // Wake, gestures, and stow share ordering. The next session waits for the previous lock.
    private final ExecutorService commands = Executors.newSingleThreadExecutor();
    // Dedicated executor for coalesced gyro look so aiming never blocks buttons, touch, or stow.
    private final ExecutorService lookExecutor = Executors.newSingleThreadExecutor();
    private final GridDetector gridDetector = new GridDetector();
    private final Runnable pollRunnable = this::poll;
    private final Runnable watchdog = this::checkFrame;
    private final Runnable longPress = this::hold;
    private PhoneScreen screen;
    private TouchOverlayView overlay;
    private View standby, handle, controls, sheet;
    private TextView statusText, stats, setupMsg;
    private ScrollView setup;
    private EditText host, token, pin;
    private CheckBox natural, haptics, hints, portrait;
    private Button connect;
    private boolean resumed, editing, sleeping, hapticsEnabled;
    private int pairingAttempt;
    private PhoneSession session;
    private volatile MjpegStream stream;
    private volatile WsClient wsClient;
    private volatile boolean wsOpen;
    private Button btnFps, btnQuality;
    private int desiredFps = 60, desiredQuality = 62;
    private int fps;
    private long openedAt, navigatingUntil;
    private TouchController touch;
    private VelocityTracker velocity;
    private float density, firstX, firstY, secondX, secondY, handleY;
    private boolean edgeBack, multiTouch;
    private boolean rawTouch, rawDown, rawMulti, rawMultiMoved;
    private final Object moveLock = new Object();
    private float pendingMoveX, pendingMoveY;
    private boolean moveQueued;
    private long moveGeneration, pendingMoveAt;
    private boolean rawEdge, rawEdgeBack;
    private float rawX, rawY, rawStartX, rawStartY;
    private long rawDownAt, rawMultiAt;
    private static final float EDGE_BACK_DP = 24f;
    private static final float EDGE_BACK_TRAVEL_DP = 30f;
    private static final float EDGE_BACK_SLOP_DP = 26f;

    // Phone camera viewfinder: the mod streams the game frame's centre square and the app
    // draws its own buttons; gyro aiming sends rotation deltas to /api/look.
    private LinearLayout cameraBar;
    private Button camGyro, camGyroGear;
    private boolean cameraMode, gyroOn = true, gyroListening, haveOrientation;
    private boolean camTouching, camPinching;
    private float camLastX, camLastY, camPinchSpan;
    private static final float CAM_TOUCH_PX = 1.6f;
    private static final float CAM_PINCH_STEP_DP = 28f;
    private static final int[] FPS_PRESETS = {60, 30, 15};
    private static final int[] QUALITY_PRESETS = {45, 62, 82};
    private SensorManager sensors;
    private Sensor rotationSensor;
    private float[] rotationMatrix;
    private float lastYaw, lastPitch, gyroDx, gyroDy;
    private long lastGyroSend, lastPollAt;
    private final Object gyroLock = new Object();
    private float pendingGyroDx, pendingGyroDy;
    private boolean gyroQueued;
    private long gyroGeneration, pendingGyroAt;
    private Runnable idleLook;
    private static final float GYRO_PX_PER_RAD = 900f;
    /** Gyro aiming speed against the 1:1 base mapping; the gear on the Gyro button sets it. */
    private static final float GYRO_GAIN_DEFAULT = 2.0f;
    private static final String PREF_GYRO_GAIN = "gyro_gain";
    private float gyroGain = GYRO_GAIN_DEFAULT;
    private SharedPreferences prefs;
    private final SensorEventListener rotationListener = new SensorEventListener() {
        @Override public void onSensorChanged(SensorEvent ev) {
            if (!cameraMode || !gyroOn) return;
            float[] v = ev.values;
            if (v == null || v.length < 3) return;
            if (rotationMatrix == null) rotationMatrix = new float[9];
            SensorManager.getRotationMatrixFromVector(rotationMatrix, v);
            // The user looks through the phone: the view direction is the screen's back,
            // i.e. the device's -Z axis in world coordinates.
            float fx = -rotationMatrix[2], fy = -rotationMatrix[5], fz = -rotationMatrix[8];
            float yaw = (float) Math.atan2(fy, fx);
            float pitch = (float) Math.asin(Math.max(-1f, Math.min(1f, fz)));
            if (!haveOrientation) {
                lastYaw = yaw; lastPitch = pitch; haveOrientation = true;
                return;
            }
            float dyaw = yaw - lastYaw;
            if (dyaw > Math.PI) dyaw -= (float)(2 * Math.PI);
            else if (dyaw < -Math.PI) dyaw += (float)(2 * Math.PI);
            float dpitch = pitch - lastPitch;
            lastYaw = yaw; lastPitch = pitch;
            if (Math.abs(dyaw) > 0.7f || Math.abs(dpitch) > 0.7f) return;
            gyroDx += -dyaw * GYRO_PX_PER_RAD * gyroGain;
            gyroDy += -dpitch * GYRO_PX_PER_RAD * gyroGain;
            long t = now();
            if (t - lastGyroSend >= 16) flushGyro(t);
        }
        @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}
    };

    private static final class Frame {
        final MjpegStream owner;
        final Bitmap image;
        final int slot, fps;
        Frame(MjpegStream owner, Bitmap image, int slot, int fps) {
            this.owner = owner;
            this.image = image;
            this.slot = slot;
            this.fps = fps;
        }
        void release() { owner.releaseSlot(slot); }
    }
    private Frame pending; // guarded by this
    private Frame displayed; // UI thread only

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        setContentView(R.layout.activity_main);
        prefs = getSharedPreferences("ifruit", MODE_PRIVATE);
        gyroGain = prefs.getFloat(PREF_GYRO_GAIN, GYRO_GAIN_DEFAULT);
        screen = findViewById(R.id.stream);
        overlay = findViewById(R.id.touchOverlay);
        standby = findViewById(R.id.standby);
        handle = findViewById(R.id.handle);
        controls = findViewById(R.id.controls);
        sheet = findViewById(R.id.sheet);
        stats = findViewById(R.id.stats);
        statusText = findViewById(R.id.status);
        setup = findViewById(R.id.setup);
        setupMsg = findViewById(R.id.setupMsg);
        host = findViewById(R.id.hostInput);
        token = findViewById(R.id.tokenInput);
        pin = findViewById(R.id.pinInput);
        natural = findViewById(R.id.chkNaturalScroll);
        haptics = findViewById(R.id.chkHaptics);
        hints = findViewById(R.id.chkOverlay);
        portrait = findViewById(R.id.chkLockPortrait);
        connect = findViewById(R.id.connectBtn);
        density = getResources().getDisplayMetrics().density;
        touch = new TouchController(this, density);
        screen.setOnTouchListener((v, ev) -> onStreamTouch(ev));
        standby.setOnClickListener(v -> {
            if (sleeping || (session != null && now() - openedAt > 3500)) {
                feedback(HapticFeedbackConstants.VIRTUAL_KEY);
                endSession(false);
                beginViewing();
            }
        });
        findViewById(R.id.standbySetup).setOnClickListener(v -> showSetup());
        handle.setOnClickListener(v -> openControls());
        handle.setOnTouchListener((v, e) -> {
            if (e.getActionMasked() == MotionEvent.ACTION_DOWN) handleY = e.getY();
            if (e.getActionMasked() == MotionEvent.ACTION_UP && handleY - e.getY() > 18*density) {
                v.performClick();
                v.setPressed(false);
                return true;
            }
            return false;
        });
        controls.setOnClickListener(v -> closeControls());
        findViewById(R.id.closeControls).setOnClickListener(v -> closeControls());
        bindKey(R.id.btnBack, "B");
        bindKey(R.id.btnSelect, "A");
        bindKey(R.id.btnLb, "LB");
        bindKey(R.id.btnRb, "RB");
        bindKey(R.id.btnAction, "X");
        bindKey(R.id.btnY, "Y");
        findViewById(R.id.btnLock).setOnClickListener(v -> {
            feedback(HapticFeedbackConstants.LONG_PRESS);
            sleepPhone(true);
        });
        findViewById(R.id.btnSetup).setOnClickListener(v -> showSetup());
        btnFps = findViewById(R.id.btnFps);
        btnQuality = findViewById(R.id.btnQuality);
        btnFps.setOnClickListener(v -> cycleFps());
        btnQuality.setOnClickListener(v -> cycleQuality());
        connect.setOnClickListener(v -> pair());
        pin.setOnEditorActionListener((v, action, ev) -> {
            if (connect.isEnabled()) pair();
            return true;
        });
        cameraBar = findViewById(R.id.cameraBar);
        camGyro = findViewById(R.id.camGyro);
        camGyroGear = findViewById(R.id.camGyroGear);
        updateGyroGear();
        camGyroGear.setOnClickListener(v -> {
            feedback(HapticFeedbackConstants.CLOCK_TICK);
            showGyroGainDialog();
        });
        findViewById(R.id.camPhoto).setOnClickListener(v -> cameraAction("take"));
        findViewById(R.id.camSelfie).setOnClickListener(v -> cameraAction("selfie"));
        findViewById(R.id.camLight).setOnClickListener(v -> cameraAction("light"));
        findViewById(R.id.camZoomOut).setOnClickListener(v -> cameraAction("zoom_out"));
        findViewById(R.id.camZoomIn).setOnClickListener(v -> cameraAction("zoom_in"));
        findViewById(R.id.camExit).setOnClickListener(v -> cameraAction("exit"));
        camGyro.setOnClickListener(v -> {
            gyroOn = !gyroOn;
            camGyro.setText(gyroOn ? "Gyro on" : "Gyro off");
            if (!gyroOn) {
                gyroDx = gyroDy = 0f;
                haveOrientation = false;
                stopLook();
            }
            feedback(HapticFeedbackConstants.CLOCK_TICK);
        });
        sizePanels();
        if (saved == null) applyExtras(getIntent());
        if (!editing && !Config.configured(this)) showSetup();
    }

    private void sizePanels() {
        density = getResources().getDisplayMetrics().density;
        touch.setDensity(density);
        int width = getResources().getDisplayMetrics().widthPixels;
        for (View panel : new View[]{sheet, findViewById(R.id.form)}) {
            ViewGroup.LayoutParams params = panel.getLayoutParams();
            params.width = width > 550*density ? (int)(520*density) : ViewGroup.LayoutParams.MATCH_PARENT;
            panel.setLayoutParams(params);
        }
    }

    @Override public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        cancelGesture();
        sizePanels();
        immersive();
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (applyExtras(intent) && resumed) beginViewing();
    }

    private boolean applyExtras(Intent intent) {
        // This activity is exported. Never forward a saved token/PIN to a host from an intent.
        if (intent == null) return false;
        Uri data = intent.getData();
        if (data != null && "ifruit".equalsIgnoreCase(data.getScheme())) {
            Config.Parsed p = Config.parseInput(data.toString(), "", "");
            if (p.host.isEmpty()) return false;
            showSetup();
            host.setText(p.host);
            token.setText(p.token);
            pin.setText(p.pin);
            setupMsg.setText("Review pairing details and tap Save and connect.");
            setupMsg.setVisibility(View.VISIBLE);
            return false;
        }
        if (!intent.hasExtra("host")) return false;
        Config.Parsed p = Config.parseInput(intent.getStringExtra("host"),
                intent.getStringExtra("token"), intent.getStringExtra("pin"));
        if (p.host.isEmpty() || p.token.isEmpty() || p.pin.isEmpty()) return false;
        endSession(true);
        Config.save(this, p.host, p.token, p.pin);
        pairingAttempt++;
        editing = sleeping = false;
        return true;
    }

    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        applyPreferences();
        if (!editing && !sleeping) beginViewing();
        immersive();
    }

    @Override protected void onPause() {
        resumed = false;
        stopGyro();
        pairingAttempt++;
        connect.setEnabled(true);
        endSession(true);
        super.onPause();
    }

    @Override protected void onDestroy() {
        main.removeCallbacksAndMessages(null);
        polls.shutdownNow();
        // Do not interrupt a pending stow when the activity is finishing.
        lookExecutor.shutdownNow();
        commands.shutdown();
        super.onDestroy();
    }

    @Override public void onBackPressed() {
        if (controls.getVisibility() == View.VISIBLE) closeControls();
        else if (editing && Config.configured(this)) {
            pairingAttempt++;
            beginViewing();
        } else if (canTouch()) onBack(0, 0);
        else super.onBackPressed();
    }

    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) immersive();
        else cancelGesture();
    }

    private void immersive() {
        WindowManager.LayoutParams attrs = getWindow().getAttributes();
        int mode = editing ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_DEFAULT
                : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        if (attrs.layoutInDisplayCutoutMode != mode) {
            attrs.layoutInDisplayCutoutMode = mode;
            getWindow().setAttributes(attrs);
        }
        getWindow().getDecorView().setSystemUiVisibility(editing ? View.SYSTEM_UI_FLAG_VISIBLE :
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
    }

    private void applyPreferences() {
        touch.setNaturalScroll(Config.naturalScroll(this));
        overlay.setOverlayEnabled(Config.showOverlay(this));
        hapticsEnabled = Config.hapticsEnabled(this);
        setRequestedOrientation(Config.lockPortrait(this) ? ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
    }

    private void showSetup() {
        editing = true;
        endSession(true);
        immersive();
        host.setText(Config.host(this));
        token.setText(Config.token(this));
        pin.setText(Config.pin(this));
        natural.setChecked(Config.naturalScroll(this));
        haptics.setChecked(Config.hapticsEnabled(this));
        hints.setChecked(Config.showOverlay(this));
        portrait.setChecked(Config.lockPortrait(this));
        setupMsg.setVisibility(View.GONE);
        connect.setEnabled(true);
        setup.setVisibility(View.VISIBLE);
        setup.scrollTo(0, 0);
    }

    private void pair() {
        Config.Parsed p = Config.parseInput(host.getText().toString(), token.getText().toString(),
                pin.getText().toString());
        setupMsg.setVisibility(View.VISIBLE);
        if (p.host.isEmpty() || p.token.isEmpty() || p.pin.isEmpty()) {
            setupMsg.setText("Enter a valid address, token and PIN.");
            return;
        }
        setupMsg.setText("Connecting…");
        connect.setEnabled(false);
        int attempt = ++pairingAttempt;
        hideKeyboard();
        // A previous session may still be completing stow and closing its sockets.
        commands.execute(() -> {
            try {
                CompanionClient.status(p.host, p.token, p.pin);
                main.post(() -> {
                    if (attempt != pairingAttempt || !editing || !resumed) return;
                    Config.save(this, p.host, p.token, p.pin);
                    Config.savePrefs(this, natural.isChecked(), haptics.isChecked(),
                            hints.isChecked(), portrait.isChecked());
                    applyPreferences();
                    beginViewing();
                });
            } catch (Exception e) {
                main.post(() -> {
                    if (attempt != pairingAttempt || !editing) return;
                    connect.setEnabled(true);
                    setupMsg.setText(errorMessage(e));
                });
            }
        });
    }

    private void hideKeyboard() {
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(host.getWindowToken(), 0);
    }

    private void beginViewing() {
        if (!resumed || session != null) return;
        editing = sleeping = false;
        hideKeyboard();
        setup.setVisibility(View.GONE);
        immersive();
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        showStandby("Connecting…");
        openedAt = now();
        PhoneSession next = new PhoneSession(Config.host(this), Config.token(this), Config.pin(this));
        session = next;
        commands.execute(() -> main.post(() -> {
            if (next != session) return;
            MjpegStream reader = new MjpegStream(next.streamUrl(), this);
            stream = reader;
            new Thread(reader, "ifruit-video").start();
            poll();
            checkFrame();
        }));
    }

    private void sleepPhone(boolean stow) {
        sleeping = true;
        endSession(stow);
        showStandby("Tap to wake");
    }

    private void showStandby(String text) {
        if (standby.getVisibility() != View.VISIBLE) {
            closeControls();
            cancelGesture();
            handle.setVisibility(View.GONE);
            standby.setVisibility(View.VISIBLE);
        }
        if (!text.contentEquals(statusText.getText())) statusText.setText(text);
    }

    private void endSession(boolean stow) {
        closeControls();
        cancelGesture();
        cameraMode = false;
        if (cameraBar != null) cameraBar.setVisibility(View.GONE);
        stopGyro();
        main.removeCallbacks(pollRunnable);
        main.removeCallbacks(watchdog);
        stopWs();
        lastPollAt = 0;
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        PhoneSession old = session;
        session = null;
        if (old == null) return;
        old.active = false;
        MjpegStream reader;
        synchronized (this) {
            reader = stream;
            stream = null;
            if (pending != null) pending.release();
            pending = null;
        }
        screen.setFrame(null);
        if (displayed != null) displayed.release();
        displayed = null;
        navigatingUntil = fps = 0;
        handle.setVisibility(View.GONE);
        commands.execute(() -> {
            try {
                if (stow) old.stow();
            } catch (Exception e) {
                main.post(() -> {
                    if (sleeping && resumed && session == null)
                        showStandby("Couldn’t confirm stow. Tap to reconnect.");
                });
            } finally {
                if (reader != null) reader.stop();
                CompanionClient.closeAll();
            }
        });
    }

    private void startWs(PhoneSession current) {
        if (wsClient != null || session != current || !current.active) return;
        WsClient client = new WsClient(current.base(), current.token(), current.pin(), new WsClient.Listener() {
            @Override public void onStatus(WsClient owner, CompanionClient.Status s) {
                main.post(() -> {
                    if (owner != wsClient || session != current) return;
                    applyStatus(current, current.lastFrame != 0, s);
                });
            }
            @Override public void onState(WsClient owner, boolean open) {
                main.post(() -> {
                    if (owner != wsClient || session != current) return;
                    wsOpen = open;
                    updateStats();
                });
            }
        });
        wsClient = client;
        new Thread(client, "ifruit-ws").start();
    }

    private void stopWs() {
        WsClient ws = wsClient;
        wsClient = null;
        wsOpen = false;
        if (ws != null) ws.stop();
    }

    private void applyStatus(PhoneSession current, boolean wasLive, CompanionClient.Status s) {
        current.status = s;
        if (s.ws && wsClient == null) startWs(current);
        applyCameraMode(s.camera);
        updateConfigButtons(s);
        if (wasLive && !s.phoneVisible && (s.batchInput || !current.live(now()))) {
            sleepPhone(false); // closed from the game, leave it closed
            return;
        }
        if (current.needsWake(s, now())) {
            current.wakeSent = true;
            commands.execute(() -> {
                try { current.wake(s); }
                catch (Exception e) {
                    main.post(() -> {
                        if (s.batchInput && e instanceof CompanionClient.HttpException
                                && ((CompanionClient.HttpException)e).code == 503) {
                            // PengVIn rejects unlock while the game is unfocused.
                            current.wakeSent = false;
                        }
                        commandFailed(current, e);
                    });
                }
            });
        }
        if (current.lastFrame == 0) {
            if (s.stowing) showStandby("Putting phone away…");
            else if (!s.gameHooked) showStandby("Waiting for the game…");
            else showStandby(now() - openedAt > 3500 ? "Tap to reconnect" : "Waking up…");
        }
        updateStats();
    }

    private void scheduleQuickPoll() {
        if (session == null || wsOpen) return;
        main.removeCallbacks(pollRunnable);
        long delay = now() - lastPollAt >= 180 ? 120 : 180;
        main.postDelayed(pollRunnable, delay);
    }

    // There is at most one poll in flight. Queued status replies belong to their original session.
    private void poll() {
        PhoneSession current = session;
        if (current == null) return;
        lastPollAt = now();
        boolean wasLive = current.lastFrame != 0;
        polls.execute(() -> {
            try {
                CompanionClient.Status s = current.poll();
                main.post(() -> {
                    if (session != current) return;
                    applyStatus(current, wasLive, s);
                    if (session == current) main.postDelayed(pollRunnable, wsOpen ? 2000 : 500);
                });
            } catch (Exception e) {
                main.post(() -> {
                    if (session != current) return;
                    if (!current.live(now())) showStandby(errorMessage(e));
                    main.postDelayed(pollRunnable, 1500);
                });
            }
        });
    }

    private void checkFrame() {
        if (session == null) return;
        if (session.lastFrame != 0 && !session.live(now())) {
            showStandby("Stream paused · Tap to reconnect");
        }
        main.postDelayed(watchdog, 450);
    }

    @Override public synchronized void onFrame(MjpegStream owner, Bitmap frame, int slot, int frameRate) {
        if (owner != stream) {
            owner.releaseSlot(slot);
            return;
        }
        if (pending == null) main.post(this::showFrame);
        else pending.release();
        pending = new Frame(owner, frame, slot, frameRate);
    }

    private void showFrame() {
        Frame next;
        synchronized (this) {
            next = pending;
            pending = null;
        }
        if (next == null) return;
        if (next.owner != stream || session == null || !session.acceptsFrame()) {
            next.release();
            return;
        }
        session.lastFrame = now();
        if (next.fps >= 0) fps = next.fps;
        screen.setFrame(next.image);
        if (displayed != null) displayed.release();
        displayed = next;
        if (standby.getVisibility() == View.VISIBLE) {
            standby.setVisibility(View.GONE);
            if (!cameraMode) handle.setVisibility(View.VISIBLE);
        }
    }

    @Override public void onState(MjpegStream owner, String message, boolean live) {
        main.post(() -> {
            if (owner == stream && session != null && !session.live(now()) && session.lastFrame != 0)
                showStandby("Reconnecting…");
        });
    }

    private void openControls() {
        if (!canTouch()) return;
        cancelGesture();
        feedback(HapticFeedbackConstants.CONTEXT_CLICK);
        controls.setVisibility(View.VISIBLE);
        updateStats();
        sheet.setTranslationY(60*density);
        sheet.animate().translationY(0).setDuration(170).start();
    }

    private void updateStats() {
        if (controls.getVisibility() != View.VISIBLE || session == null) return;
        String info = fps > 0 ? fps + " fps" : "Live";
        long rtt = CompanionClient.lastRttMs();
        if (rtt >= 0) info += "  ·  " + rtt + " ms";
        if (wsOpen) info += "  ·  WS";
        if (session.status != null && session.status.jpegQuality > 0)
            info += "  ·  Q" + session.status.jpegQuality;
        if (session.status != null && session.status.thirdPersonPhone) info += "  ·  3P";
        stats.setText(info);
    }

    private static String qualityLabel(int q) {
        if (q <= 50) return "Low " + q;
        if (q >= 75) return "High " + q;
        return "Bal " + q;
    }

    private void updateConfigButtons(CompanionClient.Status s) {
        if (btnFps == null || btnQuality == null) return;
        if (s != null) {
            if (s.streamFps > 0) desiredFps = s.streamFps;
            if (s.jpegQuality > 0) desiredQuality = s.jpegQuality;
        }
        boolean enabled = s != null && s.config;
        btnFps.setText(desiredFps + " FPS");
        btnQuality.setText(qualityLabel(desiredQuality));
        btnFps.setEnabled(enabled);
        btnQuality.setEnabled(enabled);
        btnFps.setAlpha(enabled ? 1f : 0.45f);
        btnQuality.setAlpha(enabled ? 1f : 0.45f);
    }

    private int nextPreset(int current, int[] presets) {
        for (int i = 0; i < presets.length; i++) {
            if (current == presets[i]) return presets[(i + 1) % presets.length];
        }
        return presets[0];
    }

    private void cycleFps() {
        int next = nextPreset(desiredFps, FPS_PRESETS);
        desiredFps = next;
        btnFps.setText(next + " FPS");
        feedback(HapticFeedbackConstants.CLOCK_TICK);
        sendConfig(next, null);
    }

    private void cycleQuality() {
        int next = nextPreset(desiredQuality, QUALITY_PRESETS);
        desiredQuality = next;
        btnQuality.setText(qualityLabel(next));
        feedback(HapticFeedbackConstants.CLOCK_TICK);
        sendConfig(null, next);
    }

    private void sendConfig(Integer fpsVal, Integer qualityVal) {
        PhoneSession current = session;
        if (current == null || current.status == null || !current.status.config) return;
        commands.execute(() -> {
            WsClient ws = wsClient;
            if (wsOpen && ws != null) {
                StringBuilder json = new StringBuilder("{\"t\":\"config\"");
                if (fpsVal != null) json.append(",\"fps\":").append(fpsVal);
                if (qualityVal != null) json.append(",\"quality\":").append(qualityVal);
                json.append('}');
                if (ws.sendText(json.toString())) return;
            }
            try {
                CompanionClient.config(current.base(), current.token(), current.pin(), fpsVal, qualityVal);
                main.post(this::scheduleQuickPoll);
            } catch (Exception e) {
                main.post(() -> commandFailed(current, e));
            }
        });
    }

    private void closeControls() {
        controls.setVisibility(View.GONE);
    }

    private void bindKey(int id, String key) {
        findViewById(id).setOnClickListener(v -> {
            closeControls();
            send(key);
        });
    }

    private static long now() { return SystemClock.elapsedRealtime(); }
    private boolean canTouch() {
        return resumed && session != null && session.live(now()) && displayed != null;
    }

    private void hold() {
        if (canTouch()) touch.onLongPressTimer(true);
    }

    private void cancelGesture() {
        releaseRaw();
        main.removeCallbacks(longPress);
        if (touch != null) touch.onCancel();
        if (velocity != null) velocity.recycle();
        velocity = null;
        edgeBack = multiTouch = false;
        camTouching = camPinching = false;
    }

    private static float gyroGainFor(int progress) {
        return 0.5f + progress * 0.05f;
    }

    private void updateGyroGear() {
        if (camGyroGear == null) return;
        camGyroGear.setText(String.format(Locale.US, "\u2699 %.1f\u00d7", gyroGain));
        camGyroGear.setContentDescription(String.format(Locale.US, "Gyro sensitivity %.2f times", gyroGain));
    }

    /** The gear on the Gyro button: a slider for how fast gyro motion turns the camera. */
    private void showGyroGainDialog() {
        int pad = (int) (20 * getResources().getDisplayMetrics().density);
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(pad, pad / 2, pad, 0);
        TextView value = new TextView(this);
        value.setTextColor(0xFFEDEBF8);
        value.setTextSize(16);
        value.setText(String.format(Locale.US, "Sensitivity: %.2f\u00d7", gyroGain));
        SeekBar slider = new SeekBar(this);
        slider.setMax(90); // 0.50x .. 5.00x in 0.05 steps
        slider.setProgress(Math.max(0, Math.min(90, Math.round((gyroGain - 0.5f) / 0.05f))));
        slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar seekBar, int progress, boolean fromUser) {
                value.setText(String.format(Locale.US, "Sensitivity: %.2f\u00d7", gyroGainFor(progress)));
            }
            @Override public void onStartTrackingTouch(SeekBar seekBar) {}
            @Override public void onStopTrackingTouch(SeekBar seekBar) {}
        });
        box.addView(value);
        box.addView(slider);
        new AlertDialog.Builder(this)
                .setTitle("Gyro aiming")
                .setView(box)
                .setPositiveButton("OK", (d, w) -> {
                    gyroGain = gyroGainFor(slider.getProgress());
                    prefs.edit().putFloat(PREF_GYRO_GAIN, gyroGain).apply();
                    updateGyroGear();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void applyCameraMode(boolean on) {
        if (cameraMode == on) return;
        cameraMode = on;
        camTouching = camPinching = false;
        if (cameraBar == null) return;
        cameraBar.setVisibility(on ? View.VISIBLE : View.GONE);
        if (on) {
            handle.setVisibility(View.GONE);
            cancelGesture();
            startGyro();
        } else {
            stopGyro();
            if (canTouch()) handle.setVisibility(View.VISIBLE);
        }
    }

    private void startGyro() {
        if (sensors == null) sensors = getSystemService(SensorManager.class);
        if (rotationSensor == null && sensors != null) {
            rotationSensor = sensors.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR);
            if (rotationSensor == null) rotationSensor = sensors.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR);
        }
        if (!gyroListening && sensors != null && rotationSensor != null) {
            sensors.registerListener(rotationListener, rotationSensor, SensorManager.SENSOR_DELAY_GAME, 0);
            gyroListening = true;
        }
        haveOrientation = false;
        gyroDx = gyroDy = 0f;
        lastGyroSend = now();
    }

    private void stopGyro() {
        if (gyroListening && sensors != null) {
            sensors.unregisterListener(rotationListener);
            gyroListening = false;
        }
        haveOrientation = false;
        gyroDx = gyroDy = 0f;
        stopLook();
    }

    private void stopLook() {
        synchronized (gyroLock) {
            gyroGeneration++;
            pendingGyroDx = pendingGyroDy = 0f;
            gyroQueued = false;
        }
        if (idleLook != null) main.removeCallbacks(idleLook);
        idleLook = null;
        PhoneSession current = session;
        if (current != null) lookExecutor.execute(current::stopLook);
    }

    private void flushGyro(long t) {
        lastGyroSend = t;
        float dx = gyroDx, dy = gyroDy;
        gyroDx = gyroDy = 0f;
        if (!cameraMode || !gyroOn || (Math.abs(dx) < 0.05f && Math.abs(dy) < 0.05f)) return;
        enqueueLook(dx, dy, t);
    }

    private void enqueueLook(float dx, float dy, long t) {
        if (!cameraMode || (Math.abs(dx) < 0.05f && Math.abs(dy) < 0.05f)) return;
        PhoneSession current = session;
        if (current == null) return;
        synchronized (gyroLock) {
            pendingGyroDx += dx;
            pendingGyroDy += dy;
            pendingGyroAt = t;
            if (gyroQueued) return;
            gyroQueued = true;
            long generation = gyroGeneration;
            lookExecutor.execute(() -> {
                float lx, ly;
                long queuedAt;
                synchronized (gyroLock) {
                    if (generation != gyroGeneration) return;
                    lx = pendingGyroDx;
                    ly = pendingGyroDy;
                    queuedAt = pendingGyroAt;
                    pendingGyroDx = pendingGyroDy = 0f;
                    gyroQueued = false;
                }
                CompanionClient.Status s = current.status;
                if (wsOpen && s != null && s.batchInput && s.camera && s.phoneVisible
                        && current.live(now()) && now() - queuedAt <= 600) {
                    WsClient ws = wsClient;
                    if (ws != null && ws.sendText(String.format(Locale.US,
                            "{\"t\":\"look\",\"dx\":%.2f,\"dy\":%.2f}", lx, ly))) return;
                }
                try { current.look(lx, ly, queuedAt); } catch (Exception ignored) {}
            });
        }
        if (current.status != null && !current.status.batchInput) {
            if (idleLook != null) main.removeCallbacks(idleLook);
            idleLook = () -> lookExecutor.execute(current::stopLook);
            main.postDelayed(idleLook, 75);
        }
    }

    private void cameraAction(String action) {
        if (!canTouch()) return;
        feedback(HapticFeedbackConstants.CLOCK_TICK);
        PhoneSession current = session;
        long queuedAt = now();
        commands.execute(() -> {
            CompanionClient.Status s = current.status;
            if (wsOpen && s != null && s.batchInput && s.camera && s.phoneVisible
                    && current.live(now()) && now() - queuedAt <= 1200) {
                WsClient ws = wsClient;
                if (ws != null && ws.sendText("{\"t\":\"camera\",\"action\":\"" + action + "\"}")) {
                    return;
                }
            }
            try { current.cameraAction(action, queuedAt); }
            catch (Exception e) { main.post(() -> commandFailed(current, e)); }
        });
        scheduleQuickPoll();
    }

    private boolean rawTouchMode() {
        PhoneSession current = session;
        return current != null && current.status != null && current.status.touch;
    }

    /** True while the stream view is shown and interactive. */
    private boolean onStreamTouch(MotionEvent event) {
        int action = event.getActionMasked();
        float x = event.getX(), y = event.getY();
        if (cameraMode) {
            if (!canTouch() || controls.getVisibility() == View.VISIBLE) {
                cancelGesture();
                return true;
            }
            onCameraTouch(event);
            return true;
        }
        if (!canTouch() || controls.getVisibility() == View.VISIBLE || now() < navigatingUntil) {
            cancelGesture();
            return true;
        }
        if (rawTouchMode()) {
            onRawTouch(event);
            return true;
        }
        if (action == MotionEvent.ACTION_DOWN) {
            cancelGesture();
            if (!screen.contains(x,y)) return true;
            firstX = x;
            firstY = y;
            edgeBack = x - screen.leftEdge() < 22*density;
            touch.onDown(x, y, event.getEventTime());
            velocity = VelocityTracker.obtain();
            main.postDelayed(longPress, TouchController.LONG_PRESS_MS);
        }
        if (velocity == null) return true;
        velocity.addMovement(event);
        switch (action) {
            case MotionEvent.ACTION_POINTER_DOWN:
                main.removeCallbacks(longPress);
                if (event.getPointerCount() != 2 || multiTouch) {
                    cancelGesture();
                    break;
                }
                multiTouch = true;
                secondX = event.getX(1);
                secondY = event.getY(1);
                touch.onPointerDown(2);
                break;
            case MotionEvent.ACTION_MOVE:
                if (multiTouch) {
                    float slop = TouchController.TWO_FINGER_SLOP_DP*density;
                    if (Math.hypot(x-firstX, y-firstY) > slop ||
                            Math.hypot(event.getX(1)-secondX, event.getY(1)-secondY) > slop)
                        cancelGesture();
                } else if (!consumeBack(x, y) && touch.onMove(x, y, true)) {
                    main.removeCallbacks(longPress);
                }
                break;
            case MotionEvent.ACTION_POINTER_UP:
                // Recognize at first lift. Android may reindex the remaining finger to zero.
                if (multiTouch) touch.onUp(x, y, event.getEventTime(), 0, 0, true);
                cancelGesture();
                break;
            case MotionEvent.ACTION_UP:
                if (!consumeBack(x, y)) {
                    velocity.computeCurrentVelocity(1000);
                    touch.onUp(x, y, event.getEventTime(), velocity.getXVelocity(), velocity.getYVelocity(), true);
                }
                cancelGesture();
                break;
            case MotionEvent.ACTION_CANCEL:
                cancelGesture();
                break;
        }
        return true;
    }

    private boolean consumeBack(float x, float y) {
        if (!edgeBack) return false;
        if (Math.abs(y-firstY) > 26*density) edgeBack = false;
        if (edgeBack && x-firstX >= 32*density) {
            cancelGesture();
            onBack(x,y);
            return true;
        }
        return false;
    }

    // ---- Viewfinder touch-drag aiming & pinch-to-zoom ----

    private void onCameraTouch(MotionEvent event) {
        int action = event.getActionMasked();
        switch (action) {
            case MotionEvent.ACTION_DOWN:
                camTouching = true;
                camPinching = false;
                camLastX = event.getX();
                camLastY = event.getY();
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                if (event.getPointerCount() >= 2) {
                    camPinching = true;
                    camPinchSpan = (float) Math.hypot(
                            event.getX(0) - event.getX(1), event.getY(0) - event.getY(1));
                }
                break;
            case MotionEvent.ACTION_MOVE:
                if (camPinching && event.getPointerCount() >= 2) {
                    float span = (float) Math.hypot(
                            event.getX(0) - event.getX(1), event.getY(0) - event.getY(1));
                    float diff = span - camPinchSpan;
                    if (Math.abs(diff) >= CAM_PINCH_STEP_DP * density) {
                        camPinchSpan = span;
                        cameraAction(diff > 0 ? "zoom_in" : "zoom_out");
                    }
                    return;
                }
                if (camTouching) {
                    float x = event.getX(), y = event.getY();
                    float scale = (CAM_TOUCH_PX / Math.max(1f, density)) * gyroGain;
                    float dx = (x - camLastX) * scale;
                    float dy = (y - camLastY) * scale;
                    camLastX = x;
                    camLastY = y;
                    enqueueLook(dx, dy, now());
                }
                break;
            case MotionEvent.ACTION_POINTER_UP:
                if (camPinching) {
                    camPinching = false;
                    // Reset anchor to the remaining finger so lifting never causes a camera jump.
                    int remaining = event.getActionIndex() == 0 ? 1 : 0;
                    if (event.getPointerCount() > remaining) {
                        camLastX = event.getX(remaining);
                        camLastY = event.getY(remaining);
                    }
                }
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                camTouching = camPinching = false;
                break;
        }
    }

    // ---- Positional touch (PengVIn phone touch layer) ----

    private void onRawTouch(MotionEvent event) {
        int action = event.getActionMasked();
        float x = event.getX(), y = event.getY();
        switch (action) {
            case MotionEvent.ACTION_DOWN:
                cancelGesture();
                if (!screen.contains(x, y)) return;
                rawStartX = x;
                rawStartY = y;
                rawX = x;
                rawY = y;
                rawDown = false;
                rawEdge = false;
                rawEdgeBack = false;
                rawMulti = false;
                rawMultiMoved = false;
                rawDownAt = now();
                if (x - screen.leftEdge() < EDGE_BACK_DP * density) {
                    // Starts in the back strip: hold it until it is a swipe or a tap.
                    rawEdge = true;
                } else {
                    beginRawTouch(x, y);
                }
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                if (event.getPointerCount() == 2) {
                    rawMulti = true;
                    rawMultiMoved = false;
                    rawMultiAt = now();
                    secondX = event.getX(1);
                    secondY = event.getY(1);
                    rawEdge = false;
                    rawEdgeBack = false;
                    // Lift the phone finger so a two-finger gesture does not leave it pressed.
                    if (rawDown) {
                        rawDown = false;
                        sendRawTouch(rawX, rawY, false);
                    }
                }
                break;
            case MotionEvent.ACTION_MOVE:
                if (rawMulti) {
                    float slop = TouchController.TWO_FINGER_SLOP_DP * density;
                    if (event.getPointerCount() >= 2 && (Math.hypot(x - rawStartX, y - rawStartY) > slop
                            || Math.hypot(event.getX(1) - secondX, event.getY(1) - secondY) > slop))
                        rawMultiMoved = true;
                    return;
                }
                if (rawEdge) {
                    float dx = x - rawStartX, dy = y - rawStartY;
                    if (dx >= EDGE_BACK_TRAVEL_DP * density
                            && Math.abs(dy) <= EDGE_BACK_SLOP_DP * density) {
                        // Back once the finger lifts: if Android's own back gesture takes
                        // this edge swipe the touch is cancelled before that and
                        // onBackPressed() sends the one Back instead (no double Back).
                        if (!rawEdgeBack) {
                            rawEdgeBack = true;
                            overlay.showBadge("Back");
                            feedback(HapticFeedbackConstants.LONG_PRESS);
                        }
                        return;
                    }
                    if (Math.abs(dy) > EDGE_BACK_SLOP_DP * density) {
                        // Not a back swipe: it is a touch that began at the edge; replay it from there.
                        float sx = rawStartX, sy = rawStartY;
                        rawEdge = false;
                        rawEdgeBack = false;
                        rawDown = true;
                        rawX = x;
                        rawY = y;
                        rawDownAt = now() - 1;
                        overlay.showTap(sx, sy);
                        feedback(HapticFeedbackConstants.CLOCK_TICK);
                        sendRawTouch(sx, sy, true);
                        sendRawTouch(x, y, true);
                    }
                    return;
                }
                if (!rawDown) return;
                rawX = x;
                rawY = y;
                sendRawMove(x, y);
                break;
            case MotionEvent.ACTION_POINTER_UP:
                if (rawMulti) {
                    long dt = now() - rawMultiAt;
                    rawMulti = false;
                    if (!rawMultiMoved && dt < 420) onBack(x, y);
                }
                break;
            case MotionEvent.ACTION_UP:
                if (rawMulti) {
                    rawMulti = false;
                    return;
                }
                if (rawEdge) {
                    rawEdge = false;
                    if (rawEdgeBack || (x - rawStartX >= EDGE_BACK_TRAVEL_DP * density
                            && Math.abs(y - rawStartY) <= EDGE_BACK_SLOP_DP * density)) {
                        rawEdgeBack = false;
                        onBack(x, y);
                        return;
                    }
                    // A tap in the back strip: press where it started, then lift immediately.
                    final float fx = rawStartX, fy = rawStartY;
                    rawX = fx;
                    rawY = fy;
                    overlay.showTap(fx, fy);
                    feedback(HapticFeedbackConstants.CLOCK_TICK);
                    sendRawTouch(fx, fy, true);
                    sendRawTouch(fx, fy, false);
                    scheduleQuickPoll();
                    return;
                }
                if (!rawDown) return;
                rawDown = false;
                rawX = x;
                rawY = y;
                sendRawTouch(x, y, false);
                scheduleQuickPoll();
                break;
            case MotionEvent.ACTION_CANCEL:
                rawEdge = false;
                rawEdgeBack = false;
                if (rawDown) {
                    rawDown = false;
                    sendRawTouch(rawX, rawY, false);
                }
                rawMulti = false;
                break;
        }
    }

    /** Sends the touch down at (x, y): the phone sees a press starting there. */
    private void beginRawTouch(float x, float y) {
        rawDown = true;
        rawEdge = false;
        rawX = x;
        rawY = y;
        rawDownAt = now();
        overlay.showTap(x, y);
        feedback(HapticFeedbackConstants.CLOCK_TICK);
        sendRawTouch(x, y, true);
    }

    /** Sends a finger move: coalesced, so only the newest position waits while one is in flight. */
    private void sendRawMove(float x, float y) {
        if (!canTouch()) return;
        float sx = screen.screenX(x), sy = screen.screenY(y);
        if (Float.isNaN(sx) || Float.isNaN(sy)) return;
        final float nx = Math.max(0f, Math.min(1f, sx / GridDetector.STREAM_W));
        final float ny = Math.max(0f, Math.min(1f, sy / GridDetector.STREAM_H));
        PhoneSession current = session;
        synchronized (moveLock) {
            pendingMoveAt = now();
            pendingMoveX = nx;
            pendingMoveY = ny;
            if (moveQueued) return;
            moveQueued = true;
            long generation = moveGeneration;
            commands.execute(() -> {
                float mx, my;
                long queuedAt;
                synchronized (moveLock) {
                    if (generation != moveGeneration) return;
                    queuedAt = pendingMoveAt;
                    mx = pendingMoveX;
                    my = pendingMoveY;
                    moveQueued = false;
                }
                CompanionClient.Status s = current.status;
                if (wsOpen && s != null && s.batchInput && current.acceptTouch(true, queuedAt, now())) {
                    WsClient ws = wsClient;
                    if (ws != null && ws.sendText(String.format(Locale.US,
                            "{\"t\":\"touch\",\"x\":%.4f,\"y\":%.4f,\"down\":1}", mx, my))) return;
                }
                try {
                    current.touch(mx, my, true, queuedAt);
                } catch (Exception e) {
                    main.post(() -> rawTouchFailed(current, e));
                }
            });
        }
    }

    private void sendRawTouch(float x, float y, boolean down) {
        // A lift contains the final position. Do not let an earlier queued
        // move consume a sample belonging to the following gesture.
        synchronized (moveLock) {
            moveGeneration++;
            moveQueued = false;
        }
        if (!canTouch()) return;
        float sx = screen.screenX(x), sy = screen.screenY(y);
        if (Float.isNaN(sx) || Float.isNaN(sy)) return;
        float nx = Math.max(0f, Math.min(1f, sx / GridDetector.STREAM_W));
        float ny = Math.max(0f, Math.min(1f, sy / GridDetector.STREAM_H));
        PhoneSession current = session;
        long queuedAt = now();
        commands.execute(() -> {
            CompanionClient.Status s = current.status;
            if (wsOpen && s != null && s.batchInput && current.acceptTouch(down, queuedAt, now())) {
                WsClient ws = wsClient;
                if (ws != null && ws.sendText(String.format(Locale.US,
                        "{\"t\":\"touch\",\"x\":%.4f,\"y\":%.4f,\"down\":%d}", nx, ny, down ? 1 : 0))) return;
            }
            try { current.touch(nx, ny, down, queuedAt); }
            catch (Exception e) { main.post(() -> rawTouchFailed(current, e)); }
        });
    }

    private void releaseRaw() {
        if (rawDown) {
            rawDown = false;
            sendRawTouch(rawX, rawY, false);
        }
        rawEdge = false;
        rawEdgeBack = false;
        rawMulti = false;
    }

    private void rawTouchFailed(PhoneSession current, Exception error) {
        if (current != session) return;
        if (!canTouch()) showStandby(errorMessage(error));
    }

    @Override public void onTap(float x, float y) {
        if (!canTouch() || !screen.contains(x, y)) return;
        float sx = screen.screenX(x), sy = screen.screenY(y);
        Bitmap bitmap = displayed.image;
        if (bitmap.getWidth() == GridDetector.STREAM_W && bitmap.getHeight() == GridDetector.STREAM_H) {
            GridDetector.RingResult ring = gridDetector.detect(bitmap);
            if (ring != null) {
                int col = GridDetector.nearestCol(sx), row = GridDetector.nearestRow(sy);
                float cx = GridDetector.GRID_COLS[col], cy = GridDetector.GRID_ROWS[row];
                if (Math.abs(sx-cx) > 51 || Math.abs(sy-cy) > 56 || !gridDetector.hasIcon(col,row)) return;
                overlay.showTargetRing(cx, cy, 45);
                navigate(col - GridDetector.nearestCol(ring.cx), row - GridDetector.nearestRow(ring.cy));
                return;
            }
            // In-app navigation bars place the back affordance in the upper left.
            if (sx < 74 && sy < 86) {
                onBack(x,y);
                return;
            }
        }
        overlay.showTap(x, y);
        send("A");
    }

    private void navigate(int dx, int dy) {
        List<String> keys = new ArrayList<>(7);
        // Go up before moving across a partially filled last row.
        if (dy < 0) keys.addAll(Collections.nCopies(-dy, "UP"));
        keys.addAll(Collections.nCopies(Math.abs(dx), dx > 0 ? "RIGHT" : "LEFT"));
        if (dy > 0) keys.addAll(Collections.nCopies(dy, "DOWN"));
        keys.add("A");
        // A second tap during the walk would be calculated from the old highlight.
        navigatingUntil = now() + keys.size()*100L + 80;
        dispatch(keys);
    }

    @Override public void onDirection(String key, int ms, float x, float y) {
        overlay.showSwipe(key, x, y);
        send(key);
    }

    @Override public void onBack(float x, float y) {
        overlay.showBadge("Back");
        send("B");
    }

    @Override public void onAction(float x, float y) {
        edgeBack = false;
        overlay.showBadge("X");
        send("X");
    }

    @Override public void onWake() { standby.performClick(); }

    private void send(String key) { dispatch(Collections.singletonList(key)); }

    private void dispatch(List<String> keys) {
        if (!canTouch()) return;
        feedback(keys.size() == 1 && "X".equals(keys.get(0))
                ? HapticFeedbackConstants.LONG_PRESS : HapticFeedbackConstants.CLOCK_TICK);
        PhoneSession current = session;
        long queuedAt = now();
        commands.execute(() -> {
            CompanionClient.Status s = current.status;
            if (wsOpen && s != null && s.batchInput && current.live(now()) && now() - queuedAt <= 500) {
                WsClient ws = wsClient;
                if (ws != null) {
                    String json;
                    if (keys.size() == 1) {
                        json = "{\"t\":\"input\",\"btn\":\"" + keys.get(0) + "\",\"ms\":55}";
                    } else {
                        StringBuilder sb = new StringBuilder("{\"t\":\"seq\",\"keys\":[");
                        for (int i = 0; i < keys.size(); i++) {
                            if (i > 0) sb.append(',');
                            sb.append('"').append(keys.get(i)).append('"');
                        }
                        sb.append("],\"ms\":55,\"replace\":1}");
                        json = sb.toString();
                    }
                    if (ws.sendText(json)) return;
                }
            }
            try { current.input(keys, queuedAt); }
            catch (Exception e) { main.post(() -> commandFailed(current, e)); }
        });
    }

    private void commandFailed(PhoneSession current, Exception error) {
        if (current != session) return;
        navigatingUntil = 0;
        if (!canTouch()) showStandby(errorMessage(error));
        else Toast.makeText(this, "Input missed · " + errorMessage(error), Toast.LENGTH_SHORT).show();
    }

    private void feedback(int effect) {
        if (hapticsEnabled) screen.performHapticFeedback(effect);
    }

    private String errorMessage(Exception error) {
        if (error instanceof CompanionClient.HttpException) {
            int code = ((CompanionClient.HttpException) error).code;
            if (code == 401 || code == 403) return "Check the token and PIN in Setup.";
            if (code == 503) return "Waiting for the game…";
            if (code == 429) return "Phone busy";
        }
        return "Check your PC address and connection.";
    }
}
