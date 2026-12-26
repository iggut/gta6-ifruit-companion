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
import android.view.Display;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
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
    private final ExecutorService promptSender = Executors.newSingleThreadExecutor();
    // Wake, gestures, and stow share ordering. The next session waits for the previous lock.
    private final ExecutorService commands = Executors.newSingleThreadExecutor();
    // Dedicated executor for coalesced gyro look so aiming never blocks buttons, touch, or stow.
    private final ExecutorService lookExecutor = Executors.newSingleThreadExecutor();
    private final GridDetector gridDetector = new GridDetector();
    private final Runnable pollRunnable = this::poll;
    private final Runnable staleTouchPoll = () -> poll();
    private final Runnable watchdog = this::checkFrame;
    private final Runnable longPress = this::hold;
    private PhoneScreen screen;
    private TouchOverlayView overlay;
    private View standby, handle, controls, sheet;
    private StandbyNotices notices;
    private LiveNotice liveNotice;
    private PhoneAudio audio;
    private boolean standbyCapable;
    private TextView statusText, stats, setupMsg;
    private ScrollView setup;
    private EditText host, token, pin;
    private CheckBox natural, haptics, sounds, hints, portrait, legacy;
    private TextView gestureHint, viewOnlyLabel;
    private EditText phoneText;
    private long fieldRoute;
    private long fieldBusyUntil;
    private long openingSince = -1;
    private Button connect;
    private boolean resumed, editing, sleeping, hapticsEnabled;
    private int pairingAttempt;
    private String pairingCode = "";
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
    private float density, handleY;
    private int firstPointerId;
    private int appDisplay = -1, appRotation, appOrientation;
    private boolean fingerDown;
    private long cancelledAt = -1000;
    private volatile long appGeneration;
    private boolean rawDown;
    private long rawRoute;
    private final Object moveLock = new Object();
    private float pendingMoveX, pendingMoveY;
    private boolean moveQueued;
    private long moveGeneration, pendingMoveAt;
    private boolean rawEdge;
    private float rawX, rawY, rawStartX, rawStartY;
    private static final float EDGE_BACK_DP = 24f;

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
    private volatile long gyroGeneration;
    private long cameraRoute, pendingGyroAt;
    private Runnable idleLook;
    private static final float GYRO_PX_PER_RAD = 900f;
    /** Gyro aiming speed against the 1:1 base mapping; the gear on the Gyro button sets it. */
    private static final float GYRO_GAIN_DEFAULT = 2.0f;
    private static final String PREF_GYRO_GAIN = "gyro_gain";
    private float gyroGain = GYRO_GAIN_DEFAULT;
    private SharedPreferences prefs;
    private final SensorEventListener rotationListener = new SensorEventListener() {
        @Override public void onSensorChanged(SensorEvent ev) {
            if (!cameraMode || !gyroOn || !gyroListening || !hasWindowFocus()) return;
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
        final long route;
        Frame(MjpegStream owner, Bitmap image, int slot, int fps, long route) {
            this.route = route;
            this.owner = owner;
            this.image = image;
            this.slot = slot;
            this.fps = fps;
        }
        void release() { owner.releaseSlot(slot); }
    }
    private Frame pending; // guarded by this
    private Frame displayed, openingFrame; // UI thread only

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        setContentView(R.layout.activity_main);
        prefs = getSharedPreferences("ifruit", MODE_PRIVATE);
        gyroGain = prefs.getFloat(PREF_GYRO_GAIN, GYRO_GAIN_DEFAULT);
        screen = findViewById(R.id.stream);
        overlay = findViewById(R.id.touchOverlay);
        standby = findViewById(R.id.standby);
        audio = new PhoneAudio(getWindow().getDecorView());
        NoticeState noticeState = new NoticeState();
        notices = new StandbyNotices(standby, audio, promptSender, noticeState, () -> {
            if (sleeping && !editing && hasWindowFocus()) beginViewing(true);
        });
        liveNotice = new LiveNotice(getWindow().getDecorView(), noticeState);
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
        legacy = findViewById(R.id.chkLegacy);
        gestureHint = findViewById(R.id.gestureHint);
        natural = findViewById(R.id.chkNaturalScroll);
        haptics = findViewById(R.id.chkHaptics);
        sounds = findViewById(R.id.chkSounds);
        hints = findViewById(R.id.chkOverlay);
        portrait = findViewById(R.id.chkLockPortrait);
        connect = findViewById(R.id.connectBtn);
        density = getResources().getDisplayMetrics().density;
        viewOnlyLabel = new TextView(this);
        viewOnlyLabel.setText("View only");
        viewOnlyLabel.setTextSize(12);
        viewOnlyLabel.setTextColor(0xFFFFFFFF);
        viewOnlyLabel.setBackgroundResource(R.drawable.sheet);
        int pad = Math.round(10 * density);
        viewOnlyLabel.setPadding(pad, pad / 5, pad, pad / 5);
        viewOnlyLabel.setVisibility(View.GONE);
        viewOnlyLabel.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        ((FrameLayout) handle).addView(viewOnlyLabel, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.CENTER_HORIZONTAL));
        touch = new TouchController(this, density);
        screen.addOnLayoutChangeListener((v, l, t, r, b, oldL, oldT, oldR, oldB) -> {
            if (r - l != oldR - oldL || b - t != oldB - oldT) {
                cancelGesture();
                positionHandle();
                if (session != null && session.status != null && session.status.swipePages)
                    updateControlFeedback(false);
                liveNotice.position();
            }
        });
        screen.setOnTouchListener((v, ev) -> onStreamTouch(ev));
        standby.setOnClickListener(v -> {
            if (notices.hasCall()) return;
            if (session != null && session.useGamePhone(now())) return;
            if (sleeping || (session != null && now() - openedAt > 3500)) {
                feedback(HapticFeedbackConstants.VIRTUAL_KEY);
                if (session != null) endSession(false);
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
        phoneText = findViewById(R.id.phoneText);
        // Immersive windows may draw behind the IME even with adjustResize.
        // Move only the controls, keeping the video and touch mapping fixed.
        controls.setOnApplyWindowInsetsListener((v, insets) -> {
            int keyboard = android.os.Build.VERSION.SDK_INT >= 30
                    ? insets.getInsets(android.view.WindowInsets.Type.ime()).bottom
                    : Math.max(0, insets.getSystemWindowInsetBottom() - insets.getStableInsetBottom());
            boolean typing = fieldRoute != 0 && keyboard > 0;
            v.setPadding(0, 0, 0, typing ? keyboard : 0);
            int tools = typing ? View.GONE : View.VISIBLE;
            findViewById(R.id.btnSetup).setVisibility(tools);
            findViewById(R.id.btnFps).setVisibility(tools);
            findViewById(R.id.btnQuality).setVisibility(tools);
            // Preserve the weighted spacer before the close button.
            stats.setVisibility(typing ? View.INVISIBLE : View.VISIBLE);
            return insets;
        });
        phoneText.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            public void onTextChanged(CharSequence s, int start, int before, int count) {}
            public void afterTextChanged(android.text.Editable s) { updateFieldButtons(); }
        });
        bindSheetAction(R.id.btnInsert, true, () -> editField("insert"));
        bindSheetAction(R.id.btnClearSearch, true, () -> editField("clear"));
        bindSheetAction(R.id.btnAccept, true, () -> editField("accept"));
        bindSheetAction(R.id.btnEditBack, true, () -> editField("back"));
        bindAppKey(R.id.btnAppFirst, "APP_FIRST");
        bindAppKey(R.id.btnAppSecond, "APP_SECOND");
        bindAppKey(R.id.btnAppWheelUp, "APP_WHEEL_UP");
        bindAppKey(R.id.btnAppWheelDown, "APP_WHEEL_DOWN");
        bindAppKey(R.id.btnAppRotate, null);
        bindSheetAction(R.id.btnLock, () -> {
            if (!session.status.nativeControls()) return;
            feedback(HapticFeedbackConstants.LONG_PRESS);
            sleepPhone(true);
        });
        findViewById(R.id.btnSetup).setOnClickListener(v -> showSetup());
        btnFps = findViewById(R.id.btnFps);
        btnQuality = findViewById(R.id.btnQuality);
        btnFps.setOnClickListener(v -> cycleFps());
        btnQuality.setOnClickListener(v -> cycleQuality());
        connect.setOnClickListener(v -> pair());
        findViewById(R.id.manualSetup).setOnClickListener(v -> showSetup());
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
        bindCameraButton(R.id.camPhoto, "take");
        bindCameraButton(R.id.camSelfie, "selfie");
        bindCameraButton(R.id.camLight, "light");
        bindCameraButton(R.id.camZoomOut, "zoom_out");
        bindCameraButton(R.id.camZoomIn, "zoom_in");
        bindCameraButton(R.id.camExit, "exit");
        camGyro.setOnClickListener(v -> {
            gyroOn = !gyroOn;
            camGyro.setText(gyroOn ? "Gyro on" : "Gyro off");
            if (gyroOn) startGyro();
            else stopGyro();
            feedback(HapticFeedbackConstants.CLOCK_TICK);
        });
        sizePanels();
        Object retained = getLastNonConfigurationInstance();
        if (retained instanceof Config.Parsed) showProposal((Config.Parsed) retained);
        else if (saved == null) applyExtras(getIntent());
        else if (saved.getBoolean("editing")) showSetup();
        else if (saved.getBoolean("sleeping")) {
            sleeping = true;
            standbyCapable = saved.getBoolean("standbyCapable");
            showStandby("Tap to wake");
        }
        if (!editing && !Config.configured(this)) showSetup();
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putBoolean("editing", editing);
        out.putBoolean("sleeping", sleeping);
        out.putBoolean("standbyCapable", standbyCapable);
    }

    // Keep drafts in memory across Android display/overlay relaunches. The password
    // fields deliberately opt out of saved view state. Never put them in a Bundle.
    @Override public Object onRetainNonConfigurationInstance() {
        if (!editing) return null;
        Config.Parsed draft = new Config.Parsed();
        draft.host = host.getText().toString();
        draft.code = pairingCode;
        draft.token = token.getText().toString();
        draft.pin = pin.getText().toString();
        return draft;
    }

    private void sizePanels() {
        density = getResources().getDisplayMetrics().density;
        touch.setDensity(density);
        notices.resize();
        int width = getResources().getDisplayMetrics().widthPixels;
        for (View panel : new View[]{sheet, findViewById(R.id.form)}) {
            ViewGroup.LayoutParams params = panel.getLayoutParams();
            params.width = width > 550*density ? (int)(520*density) : ViewGroup.LayoutParams.MATCH_PARENT;
            panel.setLayoutParams(params);
        }
    }

    @Override public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        noteAppDisplay(config.orientation, true);
        cancelGesture();
        sizePanels();
        immersive();
    }

    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                fingerDown = true;
                appGeneration++;
                break;
            case MotionEvent.ACTION_CANCEL:
                // Android may cancel the contact just before reporting the turn.
                cancelledAt = now();
                fingerDown = false;
                break;
            case MotionEvent.ACTION_UP:
                fingerDown = false;
                break;
        }
        return super.dispatchTouchEvent(event);
    }

    // Establish a baseline on each page and focus handoff. Resizing the
    // window, starting the app sideways or receiving another frame does
    // not constitute a user turn. A turn during a gesture is discarded.
    private void noteAppDisplay(int orientation, boolean configChange) {
        int oldDisplay = appDisplay, oldRotation = appRotation, oldOrientation = appOrientation;
        appDisplay = -1;
        if (!canTouch() || !hasWindowFocus() || editing || sleeping || cameraMode
                || (session.status.appControls & CompanionClient.Status.APP_ROTATE) == 0
                || Config.lockPortrait(this) || isInMultiWindowMode() || isInPictureInPictureMode()
                || !(orientation == Configuration.ORIENTATION_LANDSCAPE
                        || orientation == Configuration.ORIENTATION_PORTRAIT)) return;
        Display display = screen.getDisplay();
        if (display == null) return;
        appDisplay = display.getDisplayId();
        appRotation = display.getRotation();
        appOrientation = orientation;
        if (!configChange || appDisplay != oldDisplay || oldOrientation == orientation
                || ((appRotation ^ oldRotation) & 1) == 0
                || controls.getVisibility() == View.VISIBLE || standby.getVisibility() == View.VISIBLE
                || fingerDown || rawDown || rawEdge || now() - cancelledAt < 500) return;
        String key = orientation == Configuration.ORIENTATION_LANDSCAPE ? "APP_LANDSCAPE" : "APP_PORTRAIT";
        if (session.status.supportsAppKey(key)) send(key);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        applyExtras(intent);
    }

    // Links and explicit intents are equally untrusted. Only pair() persists a proposal.
    private void applyExtras(Intent intent) {
        if (intent == null) return;
        Uri data = intent.getData();
        Config.Parsed proposal;
        if (data != null && "ifruit".equalsIgnoreCase(data.getScheme())) {
            proposal = Config.parseInput(data.toString(), "", "");
        } else if (intent.hasExtra("host")) {
            proposal = Config.parseInput(intent.getStringExtra("host"),
                    intent.getStringExtra("token"), intent.getStringExtra("pin"));
        } else return;
        if (!proposal.host.isEmpty()) showProposal(proposal);
    }

    private void showProposal(Config.Parsed proposal) {
        showSetup();
        host.setText(proposal.host);
        token.setText(proposal.token);
        pin.setText(proposal.pin);
        legacy.setChecked(false);
        setTicket(proposal.code);
        setupMsg.setText(pairingCode.isEmpty() ? "Review pairing details and tap Save and connect."
                : "Check the address on your PC, then confirm this one-time pairing.");
        setupMsg.setVisibility(View.VISIBLE);
    }

    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        applyPreferences();
        if (!editing && !sleeping) beginViewing();
        else if (!editing) listenOnStandby(null);
        immersive();
    }

    @Override protected void onPause() {
        resumed = false;
        notices.interruptPromptTap();
        audio.release();
        stopGyro();
        pairingAttempt++;
        connect.setEnabled(true);
        endSession(true);
        super.onPause();
    }

    @Override protected void onDestroy() {
        main.removeCallbacksAndMessages(null);
        polls.shutdownNow();
        promptSender.shutdownNow();
        // Do not interrupt a pending stow when the activity is finishing.
        lookExecutor.shutdownNow();
        commands.shutdown();
        super.onDestroy();
    }

    @Override public void onBackPressed() {
        // A hardware Back can arrive without ACTION_CANCEL. Native pages
        // may share a route, so retire the finger and its hold timer first.
        // A raw cancellation runs ahead of B on the same command queue.
        cancelGesture();
        if (controls.getVisibility() == View.VISIBLE) closeControls();
        else if (editing && Config.configured(this)) {
            pairingAttempt++;
            beginViewing();
        } else if (session != null && session.useGamePhone(now())) {
            // The app owns Back in the game. Stay connected for its return.
            return;
        } else if (session != null && session.status != null && session.status.frameRoutes
                && session.lastFrame != 0 && (!session.routePresented()
                || (session.viewOnly() && now() - openingSince < PhoneSession.VIEW_ONLY_MS))) {
            // Back during a transition must not open the controls sheet
            // on top of the incoming page or go to the previous app.
            showOpeningFeedback();
        } else if (session != null && session.viewOnly()) openControls();
        else if (canTouch()) onBack(0, 0);
        else super.onBackPressed();
    }

    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        appGeneration++;
        if (focused) noteAppDisplay(getResources().getConfiguration().orientation, false);
        else appDisplay = -1;
        if (focused) {
            immersive();
            if (cameraMode) startGyro();
            refreshLiveNotice();
        } else {
            liveNotice.clear();
            notices.waiting(null, false);
            notices.interruptPromptTap();
            audio.silence();
            cancelGesture();
            // A dialog or system shade can take focus without pausing us.
            if (cameraMode) stopGyro();
        }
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
        audio.enable(Config.soundsEnabled(this));
        setRequestedOrientation(Config.lockPortrait(this) ? ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
    }

    private void setTicket(String code) {
        pairingCode = code;
        boolean manual = code.isEmpty();
        host.setEnabled(manual);
        int manualVisibility = manual ? View.VISIBLE : View.GONE;
        findViewById(R.id.manualHint).setVisibility(manualVisibility);
        findViewById(R.id.portHint).setVisibility(manualVisibility);
        findViewById(R.id.credentials).setVisibility(manualVisibility);
        legacy.setVisibility(manualVisibility);
        findViewById(R.id.manualSetup).setVisibility(manual ? View.GONE : View.VISIBLE);
        connect.setText(manual ? "Save and connect" : "Pair this phone");
    }

    private void showSetup() {
        setTicket("");
        pairingAttempt++;
        legacy.setChecked(Config.legacyQuery(this));
        editing = true;
        audio.silence();
        endSession(true);
        immersive();
        host.setText(Config.host(this));
        token.setText(Config.token(this));
        pin.setText(Config.pin(this));
        natural.setChecked(Config.naturalScroll(this));
        haptics.setChecked(Config.hapticsEnabled(this));
        sounds.setChecked(Config.soundsEnabled(this));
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
        String code = pairingCode;
        if (p.host.isEmpty() || (code.isEmpty() && (p.token.isEmpty() || p.pin.isEmpty()))) {
            setupMsg.setText("Enter a valid address, token and PIN.");
            return;
        }
        if (!CompanionClient.validCredential(p.token) || !CompanionClient.validCredential(p.pin)) {
            setupMsg.setText("Check the characters in your token and PIN.");
            return;
        }
        boolean legacyQuery = legacy.isChecked();
        setupMsg.setText("Connecting…");
        connect.setEnabled(false);
        int attempt = ++pairingAttempt;
        hideKeyboard();
        // A previous session may still be completing stow and closing its sockets.
        commands.execute(() -> {
            try {
                if (!code.isEmpty()) {
                    org.json.JSONObject reply = CompanionClient.redeem(p.host, code);
                    p.token = reply.getString("token");
                    p.pin = reply.getString("pin");
                    int port = reply.getInt("port");
                    if (port < 1 || port > 65535 || p.token.length() < 16 || p.pin.isEmpty())
                        throw new java.io.IOException("Invalid pairing reply");
                    // Only the port may differ when an existing relay serves the game.
                    p.host = p.host.substring(0, p.host.lastIndexOf(':') + 1) + port;
                }
                new CompanionClient(p.host, p.token, p.pin, legacyQuery).status();
                main.post(() -> {
                    if (attempt != pairingAttempt || !editing || !resumed) return;
                    Config.save(this, p.host, p.token, p.pin, legacyQuery);
                    Config.savePrefs(this, natural.isChecked(), haptics.isChecked(), sounds.isChecked(),
                            hints.isChecked(), portrait.isChecked());
                    applyPreferences();
                    beginViewing();
                });
            } catch (Exception e) {
                main.post(() -> {
                    if (attempt != pairingAttempt || !editing) return;
                    connect.setEnabled(true);
                    setupMsg.setText(code.isEmpty() ? errorMessage(e)
                            : "Pairing failed. Check the network and request a new QR on your PC.");
                });
            }
        });
    }

    private void hideKeyboard() {
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(host.getWindowToken(), 0);
    }

    private void beginViewing() {
        beginViewing(false);
    }

    private void beginViewing(boolean returningFromCall) {
        if (!resumed || session != null) return;
        if (!CompanionClient.validCredential(Config.token(this)) || !CompanionClient.validCredential(Config.pin(this))) {
            showSetup();
            return;
        }
        editing = sleeping = false;
        notices.waking(returningFromCall);
        standbyCapable = false;
        hideKeyboard();
        setup.setVisibility(View.GONE);
        immersive();
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        showStandby("Connecting…");
        openedAt = now();
        PhoneSession next = new PhoneSession(new CompanionClient(Config.host(this), Config.token(this),
                Config.pin(this), Config.legacyQuery(this)), returningFromCall);
        session = next;
        commands.execute(() -> main.post(() -> {
            if (next != session) return;
            MjpegStream reader = new MjpegStream(next.client, this);
            stream = reader;
            new Thread(reader, "ifruit-video").start();
            poll();
            checkFrame();
        }));
    }

    private void sleepPhone(boolean stow) {
        CompanionClient.Status last = session == null ? null : session.status;
        boolean interrupted = !stow && last != null && last.callHandoff
                && session.lastFrame != 0 && hasWindowFocus();
        standbyCapable = last != null && last.standbyNotices && session.client.authHeader != null;
        WsClient carry = standbyCapable && last.ws ? wsClient : null;
        if (carry != null) {
            wsClient = null;
            wsOpen = false;
        }
        sleeping = true;
        endSession(stow);
        showStandby("Tap to wake");
        listenOnStandby(carry);
        if (carry != null && notices.owns(carry)) {
            notices.status(carry, last);
            if (interrupted && carry.currentStatus(last)) notices.yieldedVideo();
        }
    }

    private void listenOnStandby(WsClient carry) {
        if (standbyCapable && resumed && sleeping && !editing && session == null
                && !Config.legacyQuery(this) && Config.configured(this)) {
            notices.start(new CompanionClient(Config.host(this), Config.token(this),
                    Config.pin(this), false), hapticsEnabled, carry);
        }
        if (carry != null && !notices.owns(carry)) {
            audio.stop(carry);
            carry.stop();
        }
    }

    private void showStandby(String text) {
        liveNotice.clear();
        if (session != null && session.useGamePhone(now())) text = "Use the in-game phone";
        applyCameraMode(false);
        if (standby.getVisibility() != View.VISIBLE) {
            closeControls();
            cancelGesture();
            handle.setVisibility(View.GONE);
            standby.setVisibility(View.VISIBLE);
        }
        if (!text.contentEquals(statusText.getText())) statusText.setText(text);
    }

    private void endSession(boolean stow) {
        liveNotice.clear();
        notices.stop(sleeping && session != null);
        closeControls();
        cancelGesture();
        cameraMode = false;
        if (cameraBar != null) cameraBar.setVisibility(View.GONE);
        stopGyro();
        main.removeCallbacks(pollRunnable);
        main.removeCallbacks(staleTouchPoll);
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
        main.removeCallbacks(refreshFeedback);
        main.removeCallbacks(framePoll);
        openingSince = -1;
        viewOnlyLabel.setVisibility(View.GONE);
        if (openingFrame != null) openingFrame.release();
        openingFrame = null;
        screen.setFrame(null, null);
        if (displayed != null) displayed.release();
        displayed = null;
        navigatingUntil = fps = 0;
        handle.setVisibility(View.GONE);
        commands.execute(() -> {
            try {
                old.cancelSocketTouch();
                old.cancelHttpTouch();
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
        WsClient.Listener listener = new WsClient.Listener() {
            @Override public void onSound(WsClient owner, PhoneSound sound) {
                audio.receive(owner, sound);
            }
            @Override public void onStatus(WsClient owner, CompanionClient.Status s) {
                main.post(() -> {
                    // A close can transfer this socket while the push is queued.
                    // Deliver it in place, ahead of subsequent standby pushes.
                    if (notices.owns(owner)) {
                        notices.status(owner, s);
                        return;
                    }
                    if (owner != wsClient || session != current || !owner.currentStatus(s)
                            || current.staleStatus(s)) return;
                    current.pushedStatus++;
                    // The initial WS snapshot can predate a newer frame. Confirm
                    // a close or call handoff before giving up the video stream.
                    if (s.callHandoff || (s.batchInput && !s.phoneVisible && current.phoneWasOpen())) {
                        if (current.polling) current.refreshPending = true;
                        else poll();
                        return;
                    }
                    applyStatus(current, current.phoneWasOpen(), s);
                });
            }
            @Override public void onStaleTouch(WsClient owner) {
                main.post(() -> {
                    if (owner != wsClient || session != current) return;
                    // Repeated MOVE rejections must not postpone the first
                    // refresh or the ordinary heartbeat until the finger lifts.
                    if (current.polling) current.refreshPending = true;
                    else if (!main.hasCallbacks(staleTouchPoll)) main.postDelayed(staleTouchPoll, 120);
                });
            }
            @Override public void onError(WsClient owner, String reason) {
                main.post(() -> {
                    if (owner != wsClient || session != current) return;
                    navigatingUntil = 0;
                    String message;
                    switch (reason) {
                        case "delivery_unknown": message = "Delivery uncertain · Check the game before retrying"; break;
                        case "busy": message = "Input queue full · Try again"; break;
                        case "loading": message = "Game still loading"; break;
                        case "unfocused": message = "Bring the game into focus"; break;
                        case "stale_route": message = "Phone app changed. Input cancelled."; break;
                        case "field_unavailable": message = "The text field changed. Check the phone."; break;
                        case "camera_inactive": message = "Open the phone camera first"; break;
                        case "uinput_unavailable": message = "Camera input unavailable on the PC"; break;
                        default: message = "Game declined the command";
                    }
                    Toast.makeText(MainActivity.this, message, Toast.LENGTH_SHORT).show();
                });
            }
            @Override public void onState(WsClient owner, boolean open) {
                main.post(() -> {
                    if (owner != wsClient || session != current) return;
                    wsOpen = open;
                    if (!open) {
                        clearDraft();
                        audio.silence();
                        liveNotice.clear();
                        notices.waiting(null, false);
                        cancelGesture();
                        scheduleQuickPoll();
                    }
                    updateStats();
                });
            }
        };
        WsClient live = notices.take(current.client, listener);
        wsClient = live != null ? live : new WsClient(current.client.base, current.client.token,
                current.client.pin, listener);
        audio.listen(wsClient, false);
        wsOpen = wsClient.isOpen();
        if (live == null) new Thread(wsClient, "ifruit-ws").start();
    }

    private void stopWs() {
        WsClient ws = wsClient;
        audio.stop(ws);
        wsClient = null;
        wsOpen = false;
        if (ws != null) ws.stop();
    }

    private final Runnable refreshFeedback = () -> updateControlFeedback(false);
    private long lastFeedbackPulse;

    private void showOpeningFeedback() {
        if (openingSince < 0) return;
        if (viewOnlyLabel.getVisibility() != View.VISIBLE) {
            updateControlFeedback(true);
        } else if (now() - lastFeedbackPulse >= 450) {
            // A blocked touch only acknowledges the existing label.
            lastFeedbackPulse = now();
            viewOnlyLabel.setAlpha(.68f);
            viewOnlyLabel.animate().alpha(1f).setDuration(160).start();
        }
    }

    // This timer only updates the label, accessibility text and sheet.
    // Never change input barriers or retry a gesture when a message changes.
    private void updateControlFeedback(boolean reveal) {
        main.removeCallbacks(refreshFeedback);
        if (session == null || session.status == null) return;
        CompanionClient.Status s = session.status;
        long elapsed = openingSince < 0 ? 0 : now() - openingSince;
        PhoneSession.ControlPhase phase = session.controlPhase(elapsed);
        handle.setContentDescription(phase.description);
        gestureHint.setText(phase == PhoneSession.ControlPhase.READY ? readyHint(s) : phase.hint);
        boolean loading = phase == PhoneSession.ControlPhase.LOADING;
        boolean delay = loading && !reveal && elapsed < 220 && viewOnlyLabel.getVisibility() != View.VISIBLE;
        viewOnlyLabel.animate().cancel();
        viewOnlyLabel.setAlpha(1f);
        viewOnlyLabel.setText(phase.label);
        viewOnlyLabel.setVisibility(s.phoneVisible && !delay && phase != PhoneSession.ControlPhase.READY
                ? View.VISIBLE : View.GONE);
        if (openingSince < 0) return;
        if (delay) main.postDelayed(refreshFeedback, 220 - elapsed);
        else if (loading && s.viewOnly && session.routePresented())
            main.postDelayed(refreshFeedback, PhoneSession.VIEW_ONLY_MS - elapsed);
    }

    private String readyHint(CompanionClient.Status s) {
        if (s.swipePages) {
            // When held upright, a wide page is packed clockwise in the stream.
            String swipe = s.landscape && !screen.turned()
                    ? "Swipe up for the next page or down for the previous one."
                    : "Swipe left for the next page or right for the previous one.";
            String select = s.tapSelect ? " Tap anywhere to select the highlight." : "";
            return swipe + " To cancel, return to the starting point before lifting."
                    + select + " Tap with two fingers to go back.";
        }
        if (s.directional()) return "Swipe to move the highlight. Tap anywhere to select. Tap with two fingers to go back.";
        if (s.menuTouch) return "Tap a menu item to select it. Swipe to scroll or adjust a setting. Tap with two fingers to go back.";
        if (s.touch) return "Touch the screen directly. Use X above. Tap with two fingers to go back.";
        return "Drag to move. Hold for X. Tap with two fingers to go back.";
    }

    private void refreshControls(PhoneSession current) {
        CompanionClient.Status s = current.status;
        appGeneration++;
        noteAppDisplay(getResources().getConfiguration().orientation, false);
        current.controlsChanged(SystemClock.uptimeMillis());
        boolean waiting = !current.routePresented();
        if (s.phoneVisible && (waiting || s.backOnly || (s.viewOnly && s.frameRoutes))) {
            if (openingSince < 0) openingSince = now();
        } else openingSince = -1;
        updateControlFeedback(false);
        long nextField = !waiting && s.textInput ? s.routeId : 0;
        if (fieldRoute != nextField) {
            fieldRoute = nextField;
            fieldBusyUntil = 0;
            clearDraft();
            controls.requestApplyInsets();
        }
        if (fieldRoute != 0) updateFieldButtons();
        for (int id : new int[]{R.id.phoneText, R.id.btnEditBack, R.id.btnInsert, R.id.btnAccept, R.id.btnClearSearch}) {
            View item = findViewById(id);
            item.cancelPendingInputEvents();
            item.setPressed(false);
            boolean show = nextField != 0 && (id != R.id.btnClearSearch || s.textClear);
            item.setVisibility(show ? View.VISIBLE : View.GONE);
        }
        for (int id : new int[]{R.id.btnBack, R.id.btnSelect, R.id.btnAction, R.id.btnY,
                R.id.btnLb, R.id.btnRb, R.id.btnLock}) {
            Button button = findViewById(id);
            button.cancelPendingInputEvents();
            button.setPressed(false);
            if (id == R.id.btnLb || id == R.id.btnRb) {
                boolean pages = !waiting && s.swipePages && !s.directional();
                boolean prev = id == R.id.btnLb;
                button.setText(pages ? (prev ? "Previous" : "Next") : (prev ? "LB" : "RB"));
                button.setContentDescription(pages ? (prev ? "Previous page" : "Next page") : null);
            }
            boolean hide = (s.menuTouch || s.managedApp)
                    && (id == R.id.btnAction || id == R.id.btnY || id == R.id.btnLock);
            if ((s.directional() || s.appControls != 0) && (id == R.id.btnLb || id == R.id.btnRb)) hide = true;
            if (s.textInput || (s.backOnly && id != R.id.btnBack)) hide = true;
            button.setVisibility(hide ? View.GONE : View.VISIBLE);
            button.setEnabled(!waiting && !s.viewOnly && !hide);
            button.setAlpha(waiting || s.viewOnly ? 0.45f : 1f);
        }
        int mask = waiting ? 0 : s.appControls;
        showAppButton(R.id.btnAppFirst, mask, CompanionClient.Status.APP_BUTTONS);
        showAppButton(R.id.btnAppSecond, mask, CompanionClient.Status.APP_BUTTONS);
        showAppButton(R.id.btnAppWheelUp, mask, CompanionClient.Status.APP_WHEEL);
        showAppButton(R.id.btnAppWheelDown, mask, CompanionClient.Status.APP_WHEEL);
        showAppButton(R.id.btnAppRotate, mask, CompanionClient.Status.APP_ROTATE);
    }

    // Keep the controls handle off the bottom row of a wide app when
    // there is space for it in the right-hand margin.
    private void positionHandle() {
        FrameLayout.LayoutParams params = (FrameLayout.LayoutParams) handle.getLayoutParams();
        boolean side = screen.turned() && screen.leftEdge() >= 40 * density;
        int thickness = Math.round(44 * density);
        if (side) thickness = Math.min(thickness, (int) screen.leftEdge());
        int gravity = side ? Gravity.RIGHT | Gravity.CENTER_VERTICAL : Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL;
        if (params.gravity == gravity && params.height == thickness) return;
        params.height = thickness;
        params.gravity = gravity;
        handle.setRotation(side ? -90 : 0);
        handle.setTranslationX(side ? (params.width - params.height) / 2f : 0);
        handle.setLayoutParams(params);
    }

    private void fitPage(CompanionClient.Status s, Frame frame) {
        // Video and status can arrive in either order. Never turn a frame
        // according to metadata from the previous or next app.
        if (s != null && frame != null && (!s.frameRoutes || s.routeId == frame.route)) {
            screen.setLandscape(s.landscape);
            positionHandle();
        }
    }

    private void refreshLiveNotice() {
        CompanionClient.Status s = session == null ? null : session.status;
        boolean connected = !editing && !sleeping && !cameraMode && hasWindowFocus()
                && s != null && wsClient != null && wsClient.currentStatus(s);
        boolean waiting = standby.getVisibility() == View.VISIBLE;
        notices.waiting(connected && waiting && session.lastFrame == 0 ? s : null, hapticsEnabled);
        liveNotice.update(connected && !waiting && canTouch() ? s : null, hapticsEnabled);
    }

    private void applyStatus(PhoneSession current, boolean wasLive, CompanionClient.Status s) {
        if (current.updateStatus(s, now())) {
            cancelGesture();
            fitPage(s, displayed);
            navigatingUntil = 0;
            refreshControls(current);
        }
        if (openingFrame != null && s.phoneVisible && !s.stowing) {
            Frame opening = openingFrame;
            openingFrame = null;
            present(opening);
        }
        if (s.ws && wsClient == null && current.client.authHeader != null) startWs(current);
        else if (!s.ws) notices.stop();
        applyCameraMode(s.camera && canTouch() && standby.getVisibility() != View.VISIBLE);
        updateConfigButtons(s);
        if (s.callHandoff && wsClient != null && wsClient.currentStatus(s)) {
            // Yield only the video. The host requires a fresh standby prompt
            // on the authenticated socket before it will accept a call action.
            sleepPhone(false);
            return;
        }
        if (wasLive && !s.phoneVisible && (s.batchInput || !current.live(now()))) {
            sleepPhone(false); // closed from the game, leave it closed
            return;
        }
        refreshLiveNotice();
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
        if (session.polling) {
            session.refreshPending = true;
            return;
        }
        main.removeCallbacks(pollRunnable);
        long delay = now() - lastPollAt >= 180 ? 120 : 180;
        main.postDelayed(pollRunnable, delay);
    }

    // A JPEG can reach the glass ahead of its WebSocket status. Give the
    // push a few frames, then ask once for that route instead of waiting
    // for the two-second heartbeat. Never repeat the user's gesture.
    private final Runnable framePoll = () -> {
        if (session == null || !session.awaitingStatus()) return;
        if (session.polling) session.refreshPending = true;
        else poll();
    };

    private void poll() {
        PhoneSession current = session;
        if (current == null || current.polling) return;
        main.removeCallbacks(staleTouchPoll);
        current.polling = true;
        lastPollAt = now();
        boolean wasLive = current.phoneWasOpen();
        long revision = current.pushedStatus;
        polls.execute(() -> {
            try {
                CompanionClient.Status s = current.poll();
                main.post(() -> finishPoll(current, revision, wasLive, s, null));
            } catch (Exception e) {
                main.post(() -> finishPoll(current, revision, wasLive, null, e));
            }
        });
    }

    private void finishPoll(PhoneSession current, long revision, boolean wasLive,
                            CompanionClient.Status status, Exception error) {
        if (session != current) return;
        // A push received during the request is newer than the pending snapshot.
        if (current.pushedStatus == revision) {
            if (error == null) {
                if (!current.staleStatus(status)) applyStatus(current, wasLive, status);
            }
            else if (!current.live(now())) showStandby(errorMessage(error));
        }
        current.polling = false;
        if (session != current) return;
        boolean quick = current.refreshPending;
        current.refreshPending = false;
        main.removeCallbacks(pollRunnable);
        main.postDelayed(pollRunnable, quick ? 120 : wsOpen ? 2000 : error == null ? 500 : 1500);
    }

    private void checkFrame() {
        if (session == null) return;
        long at = now();
        if ((session.lastFrame != 0 && !session.live(at)) || session.useGamePhone(at)) {
            showStandby("Stream paused · Tap to reconnect");
        }
        main.postDelayed(watchdog, 450);
    }

    @Override public synchronized void onFrame(MjpegStream owner, Bitmap frame, int slot, int frameRate, long routeId) {
        if (owner != stream) {
            owner.releaseSlot(slot);
            return;
        }
        if (pending == null) main.post(this::showFrame);
        else pending.release();
        pending = new Frame(owner, frame, slot, frameRate, routeId);
    }

    private void showFrame() {
        Frame next;
        synchronized (this) {
            next = pending;
            pending = null;
        }
        if (next == null) return;
        // A static opening image can arrive before the visibility event.
        // Hold only the newest stamped frame. Never display it while hidden.
        if (next.owner == stream && session != null && session.lastFrame == 0 && next.route != 0
                && (session.status == null || !session.status.phoneVisible)) {
            if (openingFrame != null) openingFrame.release();
            openingFrame = next;
            return;
        }
        present(next);
    }

    private void present(Frame next) {
        PhoneSession current = session;
        boolean ready = current != null && current.routePresented();
        if (next.owner != stream || current == null || !current.stageFrame(next.route, now())) {
            next.release();
            return;
        }
        if (next.fps >= 0) fps = next.fps;
        if (current.requestFramePoll() && !main.hasCallbacks(framePoll)) {
            main.postDelayed(framePoll, 48);
        }
        if (ready && !current.routePresented()) {
            liveNotice.clear();
            cancelGesture();
            refreshControls(current);
            applyCameraMode(false);
        }
        screen.setFrame(next.image, current.routePresented() ? null : () -> {
            if (session != current || displayed == null || displayed.route != next.route) return;
            boolean wasReady = current.routePresented();
            current.presented(next.route, now());
            if (!wasReady && current.routePresented()) {
                refreshControls(current);
                applyCameraMode(current.status.camera && canTouch());
                refreshLiveNotice();
            }
        });
        fitPage(current.status, next);
        if (displayed != null) displayed.release();
        displayed = next;
        if (standby.getVisibility() == View.VISIBLE) {
            standby.setVisibility(View.GONE);
            applyCameraMode(current.status.camera && canTouch());
            if (!cameraMode) handle.setVisibility(View.VISIBLE);
            refreshLiveNotice();
        }
    }

    @Override public void onState(MjpegStream owner, String message, boolean live) {
        main.post(() -> {
            if (owner != stream || session == null) return;
            if (!live && openingFrame != null) {
                openingFrame.release();
                openingFrame = null;
            }
            if (!live && session.status != null && session.status.frameRoutes) {
                liveNotice.clear();
                session.videoLost(now());
                cancelGesture();
                refreshControls(session);
                applyCameraMode(false);
            }
            if (!session.live(now()) && session.lastFrame != 0) showStandby("Reconnecting…");
        });
    }

    private void openControls() {
        if (!liveScreen()) return;
        appGeneration++;
        cancelGesture();
        feedback(HapticFeedbackConstants.CONTEXT_CLICK);
        controls.setVisibility(View.VISIBLE);
        controls.requestApplyInsets();
        liveNotice.position();
        updateStats();
        sheet.setTranslationY(60*density);
        sheet.animate().translationY(0).setDuration(170).start();
        // Only an explicit opening on this rendered field can summon the IME.
        // A page change while the sheet is open must never steal focus.
        long route = fieldRoute;
        PhoneSession current = session;
        if (route != 0 && current.canEdit(route, now())) {
            phoneText.post(() -> {
                if (session != current || fieldRoute != route || !current.canEdit(route, now())
                        || !phoneText.isShown() || !hasWindowFocus() || !wsOpen) return;
                if (phoneText.requestFocus()) {
                    getSystemService(InputMethodManager.class).showSoftInput(phoneText, 0);
                }
            });
        }
    }

    private void updateStats() {
        if (controls.getVisibility() != View.VISIBLE || session == null) return;
        String info = fps > 0 ? fps + " fps" : "Live";
        long rtt = CompanionClient.lastRttMs();
        if (rtt >= 0) info += " · " + rtt + " ms";
        if (wsOpen) info += " · WS";
        if (session.status != null && session.status.jpegQuality > 0)
            info += " · Q" + session.status.jpegQuality;
        if (session.status != null && session.status.thirdPersonPhone) info += " · 3P";
        if (!info.contentEquals(stats.getText())) stats.setText(info);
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
        String fpsLabel = desiredFps + " FPS";
        String quality = qualityLabel(desiredQuality);
        if (!fpsLabel.contentEquals(btnFps.getText())) btnFps.setText(fpsLabel);
        if (!quality.contentEquals(btnQuality.getText())) btnQuality.setText(quality);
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
            if (!current.active) return;
            WsClient ws = wsClient;
            if (wsOpen && ws != null) {
                StringBuilder json = new StringBuilder("{\"t\":\"config\"");
                if (fpsVal != null) json.append(",\"fps\":").append(fpsVal);
                if (qualityVal != null) json.append(",\"quality\":").append(qualityVal);
                json.append('}');
                if (ws.dispatch(json.toString())) return;
            }
            try {
                current.client.config(fpsVal, qualityVal);
                main.post(this::scheduleQuickPoll);
            } catch (Exception e) {
                main.post(() -> commandFailed(current, e));
            }
        });
    }

    private void clearDraft() {
        if (phoneText == null) return;
        if (phoneText.hasFocus()) {
            getSystemService(InputMethodManager.class).hideSoftInputFromWindow(phoneText.getWindowToken(), 0);
            phoneText.clearFocus();
        }
        if (phoneText.length() != 0) phoneText.setText("");
    }

    private void updateFieldButtons() {
        String draft = phoneText.getText().toString();
        boolean ready = now() >= fieldBusyUntil;
        boolean valid = ready && PhoneSession.validInsert(draft);
        boolean empty = draft.isEmpty();
        boolean canFinish = ready && empty;
        View insert = findViewById(R.id.btnInsert), accept = findViewById(R.id.btnAccept);
        insert.setEnabled(valid);
        insert.setAlpha(valid ? 1f : .45f);
        accept.setEnabled(canFinish);
        accept.setAlpha(canFinish ? 1f : .45f);
        View clear = findViewById(R.id.btnClearSearch);
        clear.setEnabled(canFinish);
        clear.setAlpha(canFinish ? 1f : .45f);
        findViewById(R.id.btnEditBack).setEnabled(ready);
        if (fieldRoute != 0) gestureHint.setText(!ready ? "Check the search box above." : empty ? PhoneSession.ControlPhase.TEXT.hint
                : valid ? "Insert adds text without submitting."
                : "Use up to 64 characters on one line.");
    }

    private void editField(String action) {
        PhoneSession current = session;
        WsClient ws = wsClient;
        long route = fieldRoute, at = now();
        if (at < fieldBusyUntil || current == null || !current.canEdit(route, at) || ws == null || !wsOpen) return;
        CompanionClient.Status page = current.status;
        String draft = phoneText.getText().toString();
        if ("insert".equals(action) && !PhoneSession.validInsert(draft)) return;
        if ("accept".equals(action) && !draft.isEmpty()) return;
        if ("clear".equals(action) && (!draft.isEmpty() || !page.textClear)) return;
        String text = "insert".equals(action) ? ",\"text\":" + org.json.JSONObject.quote(draft) : "";
        String message = "{\"t\":\"phone_text\",\"action\":\"" + action
                + "\",\"route_id\":" + route + text + "}";
        // Search stays visible above the keyboard. Keep the same editor
        // open for review, without reopening the IME on a replacement page.
        if (page.textClear && ("clear".equals(action) || "insert".equals(action))) {
            // Suppress overlapping taps for the lifetime of the request.
            // This is not an acknowledgement. Confirm is always explicit.
            fieldBusyUntil = at + 250;
            if (!draft.isEmpty()) phoneText.setText("");
            updateFieldButtons();
            main.postDelayed(() -> {
                if (session == current && fieldRoute == route) updateFieldButtons();
            }, 250);
        } else {
            closeControls();
        }
        commands.execute(() -> {
            if (!ws.sendEdit(route, page, message, () -> current.canEdit(route, now())
                    && (!"clear".equals(action) || current.status.textClear)
                    && now() - at < 250 && wsClient == ws)) {
                main.post(() -> {
                    if (session == current) Toast.makeText(this,
                            "Check the phone before retrying", Toast.LENGTH_SHORT).show();
                });
            }
        });
    }

    private void closeControls() {
        clearDraft();
        controls.setVisibility(View.GONE);
        liveNotice.position();
    }

    private void bindKey(int id, String key) {
        bindSheetAction(id, () -> {
            closeControls();
            send(key);
        });
    }

    private void showAppButton(int id, int mask, int bit) {
        View button = findViewById(id);
        button.cancelPendingInputEvents();
        button.setPressed(false);
        button.setVisibility((mask & bit) != 0 ? View.VISIBLE : View.GONE);
    }

    // The sheet stays open through page changes. Check where a press began
    // before closing the sheet, stowing, or resolving a button's command.
    private void bindSheetAction(int id, Runnable action) {
        bindSheetAction(id, false, action);
    }

    private void bindSheetAction(int id, boolean field, Runnable action) {
        View button = findViewById(id);
        button.setSoundEffectsEnabled(false);
        button.setOnTouchListener((v, event) -> {
            if (event.getActionMasked() == MotionEvent.ACTION_DOWN)
                v.setTag(new SheetPress(event.getDownTime(), appGeneration));
            else if (event.getActionMasked() == MotionEvent.ACTION_CANCEL) v.setTag(null);
            return false;
        });
        button.setOnKeyListener((v, code, event) -> {
            if (code == KeyEvent.KEYCODE_ENTER || code == KeyEvent.KEYCODE_NUMPAD_ENTER
                    || code == KeyEvent.KEYCODE_DPAD_CENTER || code == KeyEvent.KEYCODE_SPACE) {
                if (event.getAction() == KeyEvent.ACTION_DOWN && event.getRepeatCount() == 0)
                    v.setTag(new SheetPress(event.getDownTime(), appGeneration));
                if (event.isCanceled()) v.setTag(null);
            }
            return false;
        });
        button.setOnClickListener(v -> {
            SheetPress down = (SheetPress) v.getTag();
            v.setTag(null);
            boolean allowed = field ? liveScreen() && session.canEdit(fieldRoute, now()) : canTouch();
            if (!allowed || !hasWindowFocus() || !v.isShown() || !v.isEnabled()
                    || controls.getVisibility() != View.VISIBLE) return;
            // Accessibility clicks have no preceding touch or key event.
            if (down != null && (down.generation != appGeneration
                    || !(field ? session.acceptsEdit(down.at) : session.acceptsGesture(down.at)))) return;
            action.run();
        });
    }

    private static final class SheetPress {
        final long at, generation;
        SheetPress(long at, long generation) {
            this.at = at;
            this.generation = generation;
        }
    }

    private void bindAppKey(int id, String key) {
        bindSheetAction(id, () -> {
            String command = key != null ? key : session.status.landscape ? "APP_PORTRAIT" : "APP_LANDSCAPE";
            if (!session.status.supportsAppKey(command)) return;
            closeControls();
            send(command);
        });
    }

    private static long now() { return SystemClock.elapsedRealtime(); }
    private boolean canTouch() { return liveScreen() && session.routePresented() && !session.viewOnly(); }

    private boolean liveScreen() {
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

    // A shutter button held across a close and reopen belongs to the old viewfinder.
    private void bindCameraButton(int id, String action) {
        View button = findViewById(id);
        button.setSoundEffectsEnabled(false);
        button.setOnTouchListener((v, event) -> {
            if (event.getActionMasked() == MotionEvent.ACTION_DOWN) v.setTag(gyroGeneration);
            return false;
        });
        button.setOnClickListener(v -> {
            Object started = v.getTag();
            v.setTag(null);
            if (v.isShown() && (started == null || started.equals(gyroGeneration))) cameraAction(action);
        });
    }

    private void applyCameraMode(boolean on) {
        long route = on ? session.status.inputRoute() : 0L;
        if (cameraMode == on && cameraRoute == route) return;
        if (cameraMode) stopGyro();
        cameraRoute = route;
        cameraMode = on;
        camTouching = camPinching = false;
        if (cameraBar == null) return;
        cameraBar.setVisibility(on ? View.VISIBLE : View.GONE);
        if (on) {
            handle.setVisibility(View.GONE);
            cancelGesture();
            startGyro();
        } else if (liveScreen()) handle.setVisibility(View.VISIBLE);
    }

    private void startGyro() {
        if (!cameraMode || !gyroOn || !hasWindowFocus() || !canTouch()) return;
        if (sensors == null) sensors = getSystemService(SensorManager.class);
        if (rotationSensor == null && sensors != null) {
            rotationSensor = sensors.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR);
            if (rotationSensor == null) rotationSensor = sensors.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR);
        }
        if (!gyroListening && sensors != null && rotationSensor != null) {
            gyroListening = sensors.registerListener(rotationListener, rotationSensor, SensorManager.SENSOR_DELAY_GAME, 0);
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
        if (!cameraMode || !hasWindowFocus() || (Math.abs(dx) < 0.05f && Math.abs(dy) < 0.05f)) return;
        PhoneSession current = session;
        if (current == null) return;
        long route = cameraRoute;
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
                if (generation != gyroGeneration || !current.allowsCamera(route, queuedAt, now(), 600)) return;
                if (wsOpen && s != null && s.batchInput) {
                    WsClient ws = wsClient;
                    if (ws != null && ws.dispatch(CompanionClient.lookJson(lx, ly, route))) return;
                }
                if (generation != gyroGeneration) return;
                try { current.look(lx, ly, queuedAt, route); } catch (Exception ignored) {}
            });
        }
        if (current.status != null && !current.status.batchInput) {
            if (idleLook != null) main.removeCallbacks(idleLook);
            idleLook = () -> lookExecutor.execute(current::stopLook);
            main.postDelayed(idleLook, 75);
        }
    }

    private void cameraAction(String action) {
        if (!cameraMode || !hasWindowFocus() || !canTouch()) return;
        feedback(HapticFeedbackConstants.CLOCK_TICK);
        PhoneSession current = session;
        long queuedAt = now(), route = cameraRoute, generation = gyroGeneration;
        commands.execute(() -> {
            CompanionClient.Status s = current.status;
            if (generation != gyroGeneration || !current.allowsCamera(route, queuedAt, now(), 1200)) return;
            if (wsOpen && s != null && s.batchInput) {
                WsClient ws = wsClient;
                if (ws != null && ws.dispatch(CompanionClient.cameraJson(action, route))) return;
            }
            if (generation != gyroGeneration) return;
            try { current.cameraAction(action, queuedAt, route); }
            catch (Exception e) { main.post(() -> commandFailed(current, e)); }
        });
        scheduleQuickPoll();
    }

    private boolean rawTouchMode() {
        PhoneSession current = session;
        return current != null && current.status != null && current.status.touch;
    }

    private void onEditorTouch(MotionEvent event) {
        int action = event.getActionMasked();
        float x = event.getX(), y = event.getY();
        if (action == MotionEvent.ACTION_CANCEL || event.getPointerCount() != 1
                || !screen.contains(x, y) || !screen.acceptsContact(event.getDownTime())
                || !liveScreen() || !hasWindowFocus() || !wsOpen || !session.canEdit(fieldRoute, now())
                || !session.acceptsEdit(event.getDownTime()) || controls.isShown()) {
            cancelGesture();
            return;
        }
        if (action == MotionEvent.ACTION_DOWN) {
            cancelGesture();
            touch.onDown(x, y, event.getDownTime());
            return;
        }
        for (int i = 0; i < event.getHistorySize(); i++)
            touch.trackFirst(event.getHistoricalX(i), event.getHistoricalY(i));
        if (action == MotionEvent.ACTION_MOVE) touch.trackFirst(x, y);
        if (action == MotionEvent.ACTION_UP && touch.finishLocalTap(x, y, event.getEventTime()))
            openControls();
    }

    /** True while the stream view is shown and interactive. */
    private boolean onStreamTouch(MotionEvent event) {
        int action = event.getActionMasked();
        float x = event.getX(), y = event.getY();
        // Reject the whole gesture at its start, including camera drag and pinch.
        // A drag that started inside still needs its final lift outside the frame.
        if (action == MotionEvent.ACTION_DOWN && !screen.contains(x, y)) return false;
        if (fieldRoute != 0) {
            onEditorTouch(event);
            return true;
        }
        if (session == null || !screen.acceptsContact(event.getDownTime())
                || !session.acceptsGesture(event.getDownTime())) {
            if (action == MotionEvent.ACTION_DOWN && liveScreen()) showOpeningFeedback();
            cancelGesture();
            return true;
        }
        if (action == MotionEvent.ACTION_POINTER_DOWN) {
            int i = event.getActionIndex();
            if (!screen.contains(event.getX(i), event.getY(i))) {
                cancelGesture();
                return true;
            }
        }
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
        if (action == MotionEvent.ACTION_DOWN) {
            cancelGesture();
            firstPointerId = event.getPointerId(0);
            touch.setSideways(session.status.managedApp && session.status.landscape && !screen.turned());
            touch.onDown(x, y, event.getEventTime(), !rawTouchMode() && x - screen.leftEdge() < 22*density);
        } else if (event.getPointerCount() > 1) {
            handleTwoFingers(event);
            return true;
        }
        if (rawTouchMode()) {
            // Deliver moves as they arrive. The command queue coalesces them if the link is busy.
            if (action == MotionEvent.ACTION_DOWN) screen.requestUnbufferedDispatch(event);
            for (int i = 0; i < event.getHistorySize(); i++) {
                float hx = event.getHistoricalX(i), hy = event.getHistoricalY(i);
                touch.trackFirst(hx, hy);
                // A turn after crossing the Back threshold can arrive in
                // one batch. Remember the crossing without replaying moves.
                if (rawEdge && action != MotionEvent.ACTION_CANCEL) trackRawEdge(hx, hy);
            }
            if (action == MotionEvent.ACTION_MOVE) touch.trackFirst(x, y);
            onRawTouch(event);
            if (action == MotionEvent.ACTION_CANCEL || action == MotionEvent.ACTION_UP) touch.onCancel();
            return true;
        }
        if (action == MotionEvent.ACTION_DOWN) {
            velocity = VelocityTracker.obtain();
            if (!session.status.managedApp) main.postDelayed(longPress, TouchController.LONG_PRESS_MS);
        }
        if (velocity == null) return true;
        velocity.addMovement(event);
        switch (action) {
            case MotionEvent.ACTION_MOVE:
                if (touch.onMove(x, y, true)) {
                    main.removeCallbacks(longPress);
                }
                break;
            case MotionEvent.ACTION_UP:
                velocity.computeCurrentVelocity(1000);
                touch.onUp(x, y, event.getEventTime(), velocity.getXVelocity(), velocity.getYVelocity(), true);
                cancelGesture();
                break;
            case MotionEvent.ACTION_CANCEL:
                cancelGesture();
                break;
        }
        return true;
    }

    private void handleTwoFingers(MotionEvent event) {
        int action = event.getActionMasked();
        int first = event.findPointerIndex(firstPointerId);
        if (event.getPointerCount() != 2 || first < 0 || action == MotionEvent.ACTION_CANCEL) {
            cancelGesture();
            return;
        }
        float x = event.getX(first), y = event.getY(first);
        float x2 = event.getX(1-first), y2 = event.getY(1-first);
        if (action == MotionEvent.ACTION_POINTER_DOWN) {
            main.removeCallbacks(longPress);
            // Cancel before Back. A normal lift would select the item underneath.
            releaseRaw();
            touch.onSecondDown(x, y, x2, y2, event.getEventTime());
        } else {
            boolean lifting = action == MotionEvent.ACTION_POINTER_UP;
            touch.onTwoFingers(x, y, x2, y2, event.getEventTime(), lifting);
            if (lifting) cancelGesture();
        }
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

    private TouchController.RawEdge trackRawEdge(float x, float y) {
        TouchController.RawEdge motion = touch.rawEdgeMove(x, y);
        if (motion == TouchController.RawEdge.ARM) {
            // Wait for the lift. Android may cancel and issue system Back.
            overlay.showBadge("Back");
            feedback(HapticFeedbackConstants.LONG_PRESS);
        }
        return motion;
    }

    private void onRawTouch(MotionEvent event) {
        int action = event.getActionMasked();
        float x = event.getX(), y = event.getY();
        switch (action) {
            case MotionEvent.ACTION_DOWN:
                rawRoute = session.status.inputRoute();
                rawStartX = x;
                rawStartY = y;
                rawX = x;
                rawY = y;
                rawDown = false;
                rawEdge = false;
                if (session.status.backOnly) showOpeningFeedback();
                if (x - screen.leftEdge() < EDGE_BACK_DP * density) {
                    // Starts in the back strip: hold it until it is a swipe or a tap.
                    rawEdge = true;
                } else if (!session.status.backOnly) {
                    beginRawTouch(x, y);
                }
                break;
            case MotionEvent.ACTION_MOVE:
                if (rawEdge) {
                    if (trackRawEdge(x, y) == TouchController.RawEdge.SCROLL) {
                        if (session.status.backOnly) {
                            rawEdge = false;
                            return;
                        }
                        // Not a back swipe: it is a touch that began at the edge; replay it from there.
                        float sx = rawStartX, sy = rawStartY;
                        rawEdge = false;
                        rawDown = true;
                        rawX = x;
                        rawY = y;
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
            case MotionEvent.ACTION_UP:
                TouchController.RawLift lift = touch.rawLift(x, y, screen.gestureSpan(), session.status.menuTouch,
                        event.getEventTime(), rawEdge);
                if (rawEdge) {
                    rawEdge = false;
                    if (lift == TouchController.RawLift.CANCEL) return;
                    if (lift == TouchController.RawLift.BACK) {
                        onBack(x, y);
                        return;
                    }
                    // Only a tap may become a synthetic press at the edge.
                    // Android can deliver a vertical swipe entirely on UP.
                    if (session.status.backOnly) return;
                    boolean drag = lift == TouchController.RawLift.DRAG;
                    if (drag && Math.abs(y - rawStartY) <= Math.abs(x - rawStartX)) return;
                    final float fx = rawStartX, fy = rawStartY;
                    rawX = fx;
                    rawY = fy;
                    overlay.showTap(fx, fy);
                    feedback(HapticFeedbackConstants.CLOCK_TICK);
                    sendRawTouch(fx, fy, true);
                    sendRawTouch(drag ? x : fx, drag ? y : fy, false);
                    scheduleQuickPoll();
                    return;
                }
                if (!rawDown) return;
                rawDown = false;
                rawX = x;
                rawY = y;
                long held = lift == TouchController.RawLift.TAP
                        ? touch.menuHoldMs(x, y, event.getEventTime(), session.status.menuTouch) : 0;
                sendRawTouch(x, y, false, lift == TouchController.RawLift.CANCEL, held);
                scheduleQuickPoll();
                break;
            case MotionEvent.ACTION_CANCEL:
                releaseRaw();
                break;
        }
    }

    /** Sends the touch down at (x, y): the phone sees a press starting there. */
    private void beginRawTouch(float x, float y) {
        rawDown = true;
        rawEdge = false;
        rawX = x;
        rawY = y;
        overlay.showTap(x, y);
        feedback(HapticFeedbackConstants.CLOCK_TICK);
        sendRawTouch(x, y, true);
    }

    /** Sends a finger move: coalesced, so only the newest position waits while one is in flight. */
    private void sendRawMove(float x, float y) {
        if (!canTouch()) return;
        float sx = screen.screenX(x, y), sy = screen.screenY(x, y);
        if (Float.isNaN(sx) || Float.isNaN(sy)) return;
        final float nx = Math.max(0f, Math.min(1f, sx / GridDetector.STREAM_W));
        final float ny = Math.max(0f, Math.min(1f, sy / GridDetector.STREAM_H));
        PhoneSession current = session;
        long route = rawRoute;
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
                deliverTouch(current, mx, my, true, false, queuedAt, 0, route, true);
            });
        }
    }

    private void sendRawTouch(float x, float y, boolean down) {
        sendRawTouch(x, y, down, false);
    }

    private void sendRawTouch(float x, float y, boolean down, boolean cancel) {
        sendRawTouch(x, y, down, cancel, 0);
    }

    private void sendRawTouch(float x, float y, boolean down, boolean cancel, long heldMs) {
        // A lift contains the final position. Do not let an earlier queued
        // move consume a sample belonging to the following gesture.
        synchronized (moveLock) {
            moveGeneration++;
            moveQueued = false;
        }
        if (session == null || displayed == null || (down && !canTouch())) return;
        float sx = screen.screenX(x, y), sy = screen.screenY(x, y);
        if (Float.isNaN(sx) || Float.isNaN(sy)) return;
        float nx = Math.max(0f, Math.min(1f, sx / GridDetector.STREAM_W));
        float ny = Math.max(0f, Math.min(1f, sy / GridDetector.STREAM_H));
        PhoneSession current = session;
        long queuedAt = now();
        long route = rawRoute;
        commands.execute(() -> deliverTouch(current, nx, ny, down, cancel, queuedAt, heldMs, route, false));
    }

    private void deliverTouch(PhoneSession current, float x, float y, boolean down, boolean cancel,
                              long queuedAt, long heldMs, long route, boolean move) {
        boolean initial = !current.touching();
        if (initial && move) return;
        if (!current.acceptTouch(down, queuedAt, now(), route)) return;
        // Only cancel the old contact. A normal lift could select a hidden icon.
        if (!down && current.cancelLift(queuedAt, now())) cancel = true;
        CompanionClient.Status s = current.status;
        if (heldMs > 0 && (s == null || !s.menuTouch)) cancel = true;
        WsClient ws = wsOpen && s != null && s.batchInput ? wsClient : null;
        try { current.deliverTouch(ws, initial, x, y, down, cancel, heldMs); }
        catch (Exception e) { main.post(() -> rawTouchFailed(current, e)); }
    }

    private void releaseRaw() {
        if (rawDown) {
            rawDown = false;
            sendRawTouch(rawX, rawY, false, true);
        }
        rawEdge = false;
    }

    private void rawTouchFailed(PhoneSession current, Exception error) {
        if (current != session) return;
        if (!liveScreen()) showStandby(errorMessage(error));
    }

    @Override public void onTap(float x, float y) {
        if (!canTouch() || !screen.contains(x, y)) return;
        float sx = screen.screenX(x, y), sy = screen.screenY(x, y);
        Bitmap bitmap = displayed.image;
        // Managed apps accept the highlighted item. Their artwork can resemble a home grid.
        if (!session.status.managedApp && bitmap.getWidth() == GridDetector.STREAM_W
                && bitmap.getHeight() == GridDetector.STREAM_H) {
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
        overlay.showSwipe(touch.displayDirection(key), x, y);
        send(key);
    }

    @Override public void onBack(float x, float y) {
        overlay.showBadge("Back");
        send("B");
    }

    @Override public void onAction(float x, float y) {
        overlay.showBadge("X");
        send("X");
    }

    @Override public void onWake() { standby.performClick(); }

    private void send(String key) { dispatch(Collections.singletonList(key)); }

    private void dispatch(List<String> keys) {
        if (!canTouch()) return;
        // A hardware Back or another menu action interrupts a held contact.
        if (session.status.menuTouch && (rawDown || rawEdge)) cancelGesture();
        feedback(keys.size() == 1 && "X".equals(keys.get(0))
                ? HapticFeedbackConstants.LONG_PRESS : HapticFeedbackConstants.CLOCK_TICK);
        PhoneSession current = session;
        // Keep the owner the user saw, even across a delayed HTTP fallback.
        long expectedRoute = current.status.inputRoute();
        long queuedAt = now();
        boolean appKey = keys.size() == 1 && keys.get(0).startsWith("APP_");
        long generation = appGeneration;
        commands.execute(() -> {
            CompanionClient.Status s = current.status;
            if (appKey && generation != appGeneration) return;
            if (!current.allowsKeys(keys, queuedAt, expectedRoute)) return;
            if (wsOpen && s != null && s.batchInput && current.live(now()) && now() - queuedAt <= 500) {
                WsClient ws = wsClient;
                if (ws != null) {
                    String json = keys.size() == 1
                            ? CompanionClient.inputJson(keys.get(0), 55, expectedRoute)
                            : CompanionClient.inputSeqJson(keys, 55, true, expectedRoute);
                    if (ws.dispatch(json) || appKey) return;
                }
            }
            try { current.input(keys, queuedAt, expectedRoute); }
            catch (Exception e) { main.post(() -> commandFailed(current, e)); }
        });
    }

    private void commandFailed(PhoneSession current, Exception error) {
        if (current != session) return;
        navigatingUntil = 0;
        if (!liveScreen()) showStandby(errorMessage(error));
        else Toast.makeText(this, "Input missed · " + errorMessage(error), Toast.LENGTH_SHORT).show();
    }

    private void feedback(int effect) {
        if (hapticsEnabled) screen.performHapticFeedback(effect);
    }

    private String errorMessage(Exception error) {
        if (error instanceof CompanionClient.HttpException) {
            int code = ((CompanionClient.HttpException) error).code;
            if (code == 409) return "The phone screen changed. Input cancelled.";
            if (code == 401 || code == 403) return "Check the token and PIN in Setup.";
            if (code == 503) return "Waiting for the game…";
            if (code == 429) return "Phone busy";
        }
        return "Check your PC address and connection.";
    }
}
