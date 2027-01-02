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
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.Spinner;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toast;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;
import java.util.function.Predicate;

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
    private View standby, handle, controls, sheet, captureToast;
    private static final int SHARE_NOTIFICATIONS = 809, SHARE_DISPLAY = 810, SCAN_QR = 911, CAMERA_PERMISSION = 912, VOICE_PERMISSION = 913;
    private static final int ONBOARD_NOTIF = 921, ONBOARD_FULLSCREEN = 922, ONBOARD_PROMOTED = 923, ONBOARD_CAMERA = 924;
    private java.util.ArrayDeque<PermissionOnboarding.Step> onboardingQueue;
    private int onboardingTotal, onboardingIndex;
    private AlertDialog onboardingDialog;
    private AlertDialog pairSaveDialog;
    private boolean fromQrScan;
    private boolean requestingShare;
    private View sharePanel;
    private Wallpaper standbyWallpaper;
    private GalleryOverlay galleryOverlay;
    private ControlCentre centre;
    private ModHub modHub;
    private GpsOverlay gpsOverlay;
    private final Runnable hideCaptureToast = this::hideToast;
    private StandbyNotices notices;
    private LiveNotice liveNotice;
    private PhonePreview preview;
    private PhoneAudio audio;
    private boolean standbyCapable;
    private Switch followGame;
    private TextView statusText, stats, setupMsg;
    private ScrollView setup;
    private EditText host, token, pin;
    private Switch natural, haptics, audioHaptics, sounds, storyCallPhone, storyCallSpeaker, hints, portrait, lanDiscoveryChk, usbTransportChk, forwardAvcChk, liveUpdatesChk, phoneWeaponChk, legacy;
    private Button liveChipPermBtn;
    private boolean pendingOpenGps;
    private volatile boolean usingUsb;
    private volatile boolean skipUsbOnce;
    private android.widget.LinearLayout nearbyPcsBox, nearbyPcsList;
    private final NsdDiscovery nsdDiscovery = new NsdDiscovery();
    private final LanReconnect lanReconnect = new LanReconnect();
    private int consecutivePollFailures;
    private android.widget.LinearLayout storyCallBar;
    private android.widget.TextView storyCallBarText;
    private android.widget.Button storyCallBarA, storyCallBarB, storyCallBarC;
    private final StoryCallController.Listener storyCallUiListener = this::renderStoryCallBar;
    private TextView gestureHint, viewOnlyLabel;
    private EditText phoneText;
    private EditText catalogText;
    private CompanionClient.Status catalogPage;
    private long fieldRoute;
    private long fieldBusyUntil;
    private long openingSince = -1;
    private Button connect;
    private boolean resumed, editing, sleeping, hapticsEnabled;
    private boolean restoredTicket;
    private int pairingAttempt;
    private boolean unpairing;
    private String pairingCode = "", pairingCert = "";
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
    private boolean controlsClosing;
    private float sheetDragY;
    private boolean sheetDragging;
    private static final float EDGE_BACK_DP = 24f;

    // Phone camera viewfinder: the mod streams the game frame's centre square and the app
    // draws its own buttons; gyro aiming sends rotation deltas to /api/look.
    private CameraBar cameraBar;
    private final VolumeShutter volumeKeys = new VolumeShutter();
    private Spinner cameraPacing;
    private Switch volumeShutter, volumeRecord, sourceCopy, longCopy;
    private boolean notifiedCopyLimit, notifiedWindow;
    private boolean copying, notifiedRetry;
    private TextView copyStatus;
    private boolean volumeRecordEnabled;
    private Button record, recoverDraft;
    private View review;
    private ClipPlayer playback;
    private CameraClip clip;
    private boolean preparing, saving, draftPending, checkingDraft = true;
    private CameraClip.Outcome draftNotice;
    private long recordingAt;
    // KeyEvent timestamps use uptime, unlike elapsedRealtime for clip duration.
    private long recordingKeyBarrier = -1;
    private boolean volumeShutterEnabled;
    private View camGyro, camGyroGear;
    private boolean cameraMode, gyroOn = true, gyroListening, haveOrientation;
    private boolean camTouching, camPinching;
    private boolean meterTap, adjustingExposure;
    private float camLastX, camLastY, camPinchSpan;
    private static final float CAM_TOUCH_PX = 1.6f;
    private static final float CAM_PINCH_STEP_DP = 28f;
    private static final int[] FPS_PRESETS = {60, 30, 15};
    private static final int[] QUALITY_PRESETS = {45, 62, 82};
    private SensorManager sensors;
    private Sensor rotationSensor, gyroSensor, linearAccelSensor;
    private float[] rotationMatrix;
    private float[] weaponMatrix, weaponAngles;
    private final PhoneWeaponSensor weaponSensor = new PhoneWeaponSensor();
    private boolean phoneWeaponPref = true;
    private volatile boolean weaponListening;
    private volatile long weaponRoute;
    private final SensorEventListener weaponListener = new SensorEventListener() {
        @Override public void onSensorChanged(SensorEvent ev) {
            if (!weaponListening || !hasWindowFocus() || cameraMode || editing) return;
            float[] v = ev.values;
            if (v == null || v.length < 3) return;
            long t = now();
            PhoneWeaponSensor.Sample sample = null;
            int type = ev.sensor.getType();
            if (type == Sensor.TYPE_GAME_ROTATION_VECTOR || type == Sensor.TYPE_ROTATION_VECTOR) {
                if (weaponMatrix == null) weaponMatrix = new float[9];
                if (weaponAngles == null) weaponAngles = new float[3];
                SensorManager.getRotationMatrixFromVector(weaponMatrix, v);
                SensorManager.getOrientation(weaponMatrix, weaponAngles);
                sample = weaponSensor.onOrientation(t, -weaponAngles[0], -weaponAngles[1], weaponAngles[2]);
            } else if (type == Sensor.TYPE_GYROSCOPE) {
                sample = weaponSensor.onGyro(t, v[0], v[1], v[2]);
            } else if (type == Sensor.TYPE_LINEAR_ACCELERATION) {
                weaponSensor.onLinearAccel(t, v[0], v[1], v[2]);
            }
            if (sample != null) sendWeaponMotion(sample);
        }
        @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}
    };
    private CameraTools cameraTools;
    private long lastSensor;
    private Switch handset, dashboard, gpsTeleport, cockpitSplitChk, voiceCommandsChk, smooth;
    private VoiceCommandController voiceCommands;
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
                lastSensor = ev.timestamp;
                cameraTools.motion.reset();
                return;
            }
            float dyaw = yaw - lastYaw;
            if (dyaw > Math.PI) dyaw -= (float)(2 * Math.PI);
            else if (dyaw < -Math.PI) dyaw += (float)(2 * Math.PI);
            float dpitch = pitch - lastPitch;
            lastYaw = yaw; lastPitch = pitch;
            float dt = (ev.timestamp - lastSensor) * 1e-9f;
            lastSensor = ev.timestamp;
            if (Math.abs(dyaw) > 0.7f || Math.abs(dpitch) > 0.7f || dt > .2f) {
                cameraTools.motion.reset();
                return;
            }
            cameraTools.motion.step(dyaw, dpitch, fz, dt);
            gyroDx -= cameraTools.motion.yaw * GYRO_PX_PER_RAD * gyroGain;
            gyroDy -= cameraTools.motion.pitch * GYRO_PX_PER_RAD * gyroGain;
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
        sharePanel = findViewById(R.id.sharePanel);
        findViewById(R.id.standbyShare).setOnClickListener(v -> confirmShare());
        findViewById(R.id.btnShare).setOnClickListener(v -> confirmShare());
        findViewById(R.id.stopSharing).setOnClickListener(v -> stopService(new Intent(this, ShareService.class)));
        findViewById(R.id.shareDetails).setOnClickListener(v -> showStreamReport());
        findViewById(R.id.shareHome).setOnClickListener(v -> moveTaskToBack(true));
        audio = new PhoneAudio(getWindow().getDecorView(), () ->
                hapticsEnabled && liveScreen() && !editing && !sleeping && !cameraMode
                        && HapticPlayer.feedback(screen, HapticFeedbackConstants.CLOCK_TICK));
        standbyWallpaper = findViewById(R.id.standbyWallpaper);
        captureToast = findViewById(R.id.captureToast);
        Bitmap cachedWall = GalleryOverlay.loadCachedWallpaper(this);
        if (cachedWall != null && standbyWallpaper != null) standbyWallpaper.setPhoto(cachedWall);
        galleryOverlay = new GalleryOverlay(this, (bitmap, name) -> {
            if (standbyWallpaper != null) standbyWallpaper.setPhoto(bitmap);
        });
        NoticeState noticeState = new NoticeState();
        gpsOverlay = new GpsOverlay(findViewById(android.R.id.content),
                findViewById(R.id.standbyGps), screen, standby, promptSender);
        notices = new StandbyNotices(standby, audio, promptSender, noticeState, gpsOverlay, origin -> {
            if (sleeping && !editing && hasWindowFocus() && !galleryOverlay.isOpen()) beginViewing(origin);
        });
        voiceCommands = new VoiceCommandController(this, new VoiceCommandController.Listener() {
            @Override public void onListeningChanged(boolean listening) {
                if (gpsOverlay != null) gpsOverlay.setVoiceListening(listening);
                if (listening) feedback(HapticFeedbackConstants.CLOCK_TICK);
            }
            @Override public Consumer<VoiceCommand.Result> captureCommandTarget() {
                StoryCallController.Snapshot story = StoryCallController.get().snapshot();
                boolean hasStory = Config.storyCallPhoneEnabled(MainActivity.this)
                        && story.call != null && story.matches(story.ticket);
                Predicate<VoiceCommand.Kind> prompt =
                        hasStory ? kind -> false : notices.captureVoiceCall();
                return command -> {
                    if (!voiceContextEligible()) return;
                    String msg = dispatchVoiceCommand(command, hasStory ? story : null, prompt);
                    feedback(command.kind == VoiceCommand.Kind.UNKNOWN
                            ? HapticFeedbackConstants.REJECT : HapticFeedbackConstants.CONTEXT_CLICK);
                    gpsOverlay.setVoiceStatus(msg);
                    Toast.makeText(MainActivity.this, msg, Toast.LENGTH_SHORT).show();
                };
            }
            @Override public void onFeedback(String message) {
                if (gpsOverlay != null) gpsOverlay.setVoiceStatus(message);
                Toast.makeText(MainActivity.this, message, Toast.LENGTH_SHORT).show();
            }
            @Override public void onPermissionRequired() {
                requestPermissions(new String[]{android.Manifest.permission.RECORD_AUDIO}, VOICE_PERMISSION);
            }
        });
        gpsOverlay.setCockpitCallbacks(
                () -> { if (voiceContextEligible()) voiceCommands.toggle(); },
                () -> voiceCommands.stop(),
                action -> { if (notices != null) notices.triggerPromptAction(action); },
                () -> renderStoryCallBar(StoryCallController.get().snapshot()));
        notices.setOnPromptChanged(() -> {
            if (gpsOverlay != null) {
                gpsOverlay.updateAlerts(StoryCallController.get().snapshot(), notices.activePrompt());
            }
        });
        centre = new ControlCentre(this, standby, notices, prefs,
                () -> resumed && !editing && standby.isShown() && !notices.prompting()
                        && !galleryOverlay.isOpen() && !gpsOverlay.isOpen(),
                () -> {
                    hapticsEnabled = Config.hapticsEnabled(this);
                    notices.setFeedback(hapticsEnabled);
                    audio.enable(Config.soundsEnabled(this));
                });
        modHub = new ModHub(this,gpsOverlay,notices);
        centre.gameApps = () -> modHub.show(activeOrSavedClient());
        liveNotice = new LiveNotice(getWindow().getDecorView(), noticeState);
        handle = findViewById(R.id.handle);
        controls = findViewById(R.id.controls);
        sheet = findViewById(R.id.sheet);
        preview = new PhonePreview(findViewById(android.R.id.content));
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
        audioHaptics = findViewById(R.id.chkAudioHaptics);
        haptics.setOnCheckedChangeListener((view, enabled) -> audioHaptics.setEnabled(enabled));
        sounds = findViewById(R.id.chkSounds);
        storyCallPhone = findViewById(R.id.chkStoryCallPhone);
        storyCallSpeaker = findViewById(R.id.chkStoryCallSpeaker);
        StoryCallController.get().init(this);
        initStoryCallBar();
        hints = findViewById(R.id.chkOverlay);
        portrait = findViewById(R.id.chkLockPortrait);
        followGame = findViewById(R.id.chkFollow);
        dashboard = findViewById(R.id.chkDashboard);
        gpsTeleport = findViewById(R.id.chkGpsTeleport);
        cockpitSplitChk = findViewById(R.id.chkCockpitSplit);
        voiceCommandsChk = findViewById(R.id.chkVoiceCommands);
        handset = findViewById(R.id.chkHandset);
        handset.setOnCheckedChangeListener((button, checked) -> callAccess());
        findViewById(R.id.btnCallScreen).setOnClickListener(v -> {
            if (android.os.Build.VERSION.SDK_INT >= 34) {
                try {
                    startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT,
                            android.net.Uri.parse("package:" + getPackageName())));
                } catch (android.content.ActivityNotFoundException | SecurityException missing) {
                    android.widget.Toast.makeText(this, "Open Settings → Special app access → Full screen alerts",
                            android.widget.Toast.LENGTH_LONG).show();
                }
            }
        });
        smooth = findViewById(R.id.chkSmooth);
        volumeShutter = findViewById(R.id.chkVolumeShutter);
        volumeRecord = findViewById(R.id.chkVolumeRecord);
        cameraPacing = findViewById(R.id.cameraPacing);
        android.widget.ArrayAdapter<CharSequence> pacingAdapter =
                android.widget.ArrayAdapter.createFromResource(
                        this, R.array.camera_pacing_modes, R.layout.fruit_spinner_item);
        pacingAdapter.setDropDownViewResource(R.layout.fruit_spinner_dropdown_item);
        cameraPacing.setAdapter(pacingAdapter);
        sourceCopy = findViewById(R.id.chkSourceCopy);
        longCopy = findViewById(R.id.chkLongCopy);
        sourceCopy.setOnCheckedChangeListener((button, enabled) ->
                longCopy.setVisibility(enabled ? View.VISIBLE : View.GONE));
        lanDiscoveryChk = findViewById(R.id.chkLanDiscovery);
        usbTransportChk = findViewById(R.id.chkUsbTransport);
        forwardAvcChk = findViewById(R.id.chkForwardAvc);
        liveUpdatesChk = findViewById(R.id.chkLiveUpdates);
        liveChipPermBtn = findViewById(R.id.btnLiveChipPerm);
        liveUpdatesChk.setOnCheckedChangeListener((btn, checked) -> updateLiveChipButton(checked));
        liveChipPermBtn.setOnClickListener(v -> {
            try {
                startActivity(LiveUpdatePublisher.promotionSettingsIntent(this));
            } catch (RuntimeException ignored) {}
        });
        nearbyPcsBox = findViewById(R.id.nearbyPcsBox);
        nearbyPcsList = findViewById(R.id.nearbyPcsList);
        phoneWeaponChk = findViewById(R.id.chkPhoneWeapon);
        connect = findViewById(R.id.connectBtn);
        density = getResources().getDisplayMetrics().density;
        viewOnlyLabel = new TextView(this, null, 0, R.style.Label);
        viewOnlyLabel.setText("View only");
        viewOnlyLabel.setTypeface(android.graphics.Typeface.create("sans-serif-medium", android.graphics.Typeface.NORMAL));
        viewOnlyLabel.setTextSize(12);
        viewOnlyLabel.setBackgroundResource(R.drawable.standby_glass);
        int hPad = Math.round(12 * density), vPad = Math.round(4 * density);
        viewOnlyLabel.setPadding(hPad, vPad, hPad, vPad);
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
                HapticPlayer.get(this).play(HapticPattern.Cue.UNLOCK_DETENT);
                if (session != null) endSession(false);
                beginViewing();
            }
        });
        findViewById(R.id.standbyUnlock).setOnClickListener(v -> standby.performClick());
        findViewById(R.id.standbySetup).setOnClickListener(v -> showSetup());
        findViewById(R.id.standbyGallery).setOnClickListener(v -> openGallery());
        findViewById(R.id.standbyMessages).setOnClickListener(v -> quickMessages());
        findViewById(R.id.btnGallery).setOnClickListener(v -> openGallery());
        findViewById(R.id.camGallery).setOnClickListener(v -> openGallery());
        findViewById(R.id.toastSave).setOnClickListener(v -> {
            hideToast();
            send("A");
        });
        findViewById(R.id.toastRetake).setOnClickListener(v -> {
            hideToast();
            send("B");
        });
        findViewById(R.id.btnPermissions).setOnClickListener(v -> startPermissionOnboarding(true));
        findViewById(R.id.btnResetWallpaper).setOnClickListener(v -> {
            GalleryOverlay.clearCachedWallpaper(this);
            if (standbyWallpaper != null) standbyWallpaper.setPhoto(null);
            Toast.makeText(this, "Standby wallpaper reset", Toast.LENGTH_SHORT).show();
        });
        findViewById(R.id.savedPcs).setOnClickListener(v -> showPcs());
        findViewById(R.id.btnUnpair).setOnClickListener(v -> confirmRemoval(true));
        findViewById(R.id.btnForget).setOnClickListener(v -> confirmRemoval(false));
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
        for (int id : new int[]{R.id.btnShare, R.id.btnGallery, R.id.closeControls,
                R.id.btnSetup, R.id.btnFps, R.id.btnQuality}) {
            FruitMotion.tactile(findViewById(id));
        }
        sheet.setOnTouchListener((v, e) -> {
            if (controlsClosing || !controlsOpen()) return false;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    sheetDragging = false;
                    if (v.getScrollY() == 0 && e.getY() <= 52 * density) {
                        sheetDragY = e.getRawY();
                    } else {
                        sheetDragY = Float.NaN;
                    }
                    return false;
                case MotionEvent.ACTION_MOVE:
                    if (!Float.isNaN(sheetDragY)) {
                        float dy = e.getRawY() - sheetDragY;
                        if (dy > 10 * density) sheetDragging = true;
                        if (sheetDragging) {
                            float clamped = Math.max(0f, dy);
                            v.setTranslationY(clamped);
                            controls.setAlpha(Math.max(0.35f, 1f - clamped / (280f * density)));
                            return true;
                        }
                    }
                    return false;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    if (sheetDragging) {
                        float dy = e.getRawY() - sheetDragY;
                        sheetDragging = false;
                        sheetDragY = Float.NaN;
                        if (e.getActionMasked() == MotionEvent.ACTION_UP && dy >= 56 * density) {
                            closeControls();
                        } else if (FruitMotion.enabled()) {
                            v.animate().translationY(0f).setDuration(240)
                                    .setInterpolator(FruitMotion.SPRING_POP).start();
                            controls.animate().alpha(1f).setDuration(180)
                                    .setInterpolator(FruitMotion.FLUID_OUT).start();
                        } else {
                            v.setTranslationY(0f);
                            controls.setAlpha(1f);
                        }
                        return true;
                    }
                    sheetDragY = Float.NaN;
                    return false;
                default:
                    return false;
            }
        });
        bindSheetAction(R.id.previewPrevious, () -> browsePreview(false));
        bindSheetAction(R.id.previewNext, () -> browsePreview(true));
        bindKey(R.id.btnBack, "B");
        bindKey(R.id.btnSelect, "A");
        bindKey(R.id.btnLb, "LB");
        bindKey(R.id.btnRb, "RB");
        bindKey(R.id.btnAction, "X");
        bindKey(R.id.btnY, "Y");
        catalogText = findViewById(R.id.catalogText);
        bindSheetAction(R.id.catalogClear, () -> applyCatalogSearch(true));
        bindSheetAction(R.id.catalogCancel, this::closeControls);
        bindSheetAction(R.id.catalogApply, () -> applyCatalogSearch(false));
        catalogText.setOnEditorActionListener((v, action, event) -> {
            if (action != android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH) return false;
            applyCatalogSearch(false);
            return true;
        });
        phoneText = findViewById(R.id.phoneText);
        // Immersive windows may draw behind the IME even with adjustResize.
        // Move only the controls, keeping the video and touch mapping fixed.
        controls.setOnApplyWindowInsetsListener((v, insets) -> {
            int keyboard = android.os.Build.VERSION.SDK_INT >= 30
                    ? insets.getInsets(android.view.WindowInsets.Type.ime()).bottom
                    : Math.max(0, insets.getSystemWindowInsetBottom() - insets.getStableInsetBottom());
            boolean typing = (fieldRoute != 0 || catalogPage != null) && keyboard > 0;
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
        host.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            public void onTextChanged(CharSequence s, int start, int before, int count) {}
            public void afterTextChanged(android.text.Editable s) { updatePairAction(); }
        });
        connect.setOnClickListener(v -> pair());
        findViewById(R.id.scanQrBtn).setOnClickListener(v -> startQrScan());
        findViewById(R.id.manualSetup).setOnClickListener(v -> showSetup());
        pin.setOnEditorActionListener((v, action, ev) -> {
            if (connect.isEnabled()) pair();
            return true;
        });
        cameraBar = findViewById(R.id.cameraBar);
        cameraTools = new CameraTools(this, prefs, screen, cameraBar, (right, up) -> {
            if (!resumed || !cameraMode || !canTouch() || !hasWindowFocus()) return;
            // A 20 cm lean gives the same input as about 0.1 rad of gyro pan.
            float scale = .5f * GYRO_PX_PER_RAD * gyroGain;
            enqueueLook(right * scale, prefs.getBoolean("camera_lock", false) ? 0 : -up * scale, now());
        });
        record = findViewById(R.id.camRecord);
        copyStatus = findViewById(R.id.camCopyStatus);
        review = findViewById(R.id.camReview);
        recoverDraft = findViewById(R.id.recoverDraft);
        recoverDraft.setOnClickListener(v -> offerRecovery());
        review.setOnClickListener(v -> reviewClip());
        bindCameraButton(R.id.camRecord, "record");
        updateRecorder();
        CameraClip.checkDraft(this, available -> {
            if (isDestroyed()) return;
            draftPending = available;
            checkingDraft = false;
            updateRecorder();
        });
        camGyro = findViewById(R.id.camGyro);
        camGyroGear = findViewById(R.id.camGyroGear);
        updateGyroGear();
        camGyroGear.setOnClickListener(v -> {
            feedback(HapticFeedbackConstants.CLOCK_TICK);
            showGyroGainDialog();
        });
        findViewById(R.id.camRatio).setOnClickListener(v -> {
            if (recordable(cameraRoute) && clip == null) screen.editPhoto();
        });
        bindCameraButton(R.id.camPhoto, "take");
        bindCameraButton(R.id.camSelfie, "selfie");
        bindCameraButton(R.id.camLight, "light");
        bindCameraButton(R.id.camZoomOut, "zoom_out");
        bindCameraButton(R.id.camZoomIn, "zoom_in");
        bindCameraButton(R.id.camExit, "exit");
        camGyro.setOnClickListener(v -> {
            gyroOn = !gyroOn;
            updateGyroGear();
            if (gyroOn) startGyro();
            else stopGyro();
            feedback(HapticFeedbackConstants.CLOCK_TICK);
        });
        sizePanels();
        requestingShare = saved != null && saved.getBoolean("requestingShare");
        if (requestingShare || ShareService.sharing()) {
            sleeping = true;
            showStandby("Slide to unlock");
            return;
        }
        Object retained = getLastNonConfigurationInstance();
        if (retained instanceof Config.Parsed) {
            Config.Parsed draft = (Config.Parsed) retained;
            showProposal(draft);
            fromQrScan = draft.fromQrScan;
        }
        else if (saved == null) {
            Intent launch = getIntent();
            applyExtras(launch);
            // An in-place update can recreate the QR-launched task with
            // CLEAR_TASK before Android delivers the normal launcher tap.
            restoredTicket = editing && !pairingCode.isEmpty() && Config.configured(this)
                    && (launch.getFlags() & (Intent.FLAG_ACTIVITY_CLEAR_TASK
                    | Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY)) != 0;
        } else if (saved.getBoolean("editing")) showSetup();
        else if (saved.getBoolean("sleeping")) {
            sleeping = true;
            standbyCapable = saved.getBoolean("standbyCapable");
            showStandby("Slide to unlock");
        }
        if (!editing && !Config.configured(this)) showSetup();
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putBoolean("editing", editing);
        out.putBoolean("requestingShare", requestingShare);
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
        draft.cert = pairingCert;
        draft.token = token.getText().toString();
        draft.pin = pin.getText().toString();
        draft.fromQrScan = fromQrScan;
        return draft;
    }

    private void sizePanels() {
        density = getResources().getDisplayMetrics().density;
        touch.setDensity(density);
        notices.resize();
        int width = getResources().getDisplayMetrics().widthPixels;
        int phonePanelWidth = width > 550 * density
                ? (int) (520 * density) : ViewGroup.LayoutParams.MATCH_PARENT;
        ViewGroup.LayoutParams sheetParams = sheet.getLayoutParams();
        sheetParams.width = phonePanelWidth;
        sheet.setLayoutParams(sheetParams);
    }

    @Override public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        noteAppDisplay(config.orientation, true);
        cancelGesture();
        sizePanels();
        if (gpsOverlay != null) gpsOverlay.applyCockpitLayout();
        immersive();
    }

    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        if (event.getActionMasked() == MotionEvent.ACTION_DOWN) restoredTicket = false;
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
        if (centre != null && centre.pull(event)) {
            event.setAction(MotionEvent.ACTION_CANCEL);
            super.dispatchTouchEvent(event);
            event.setAction(MotionEvent.ACTION_UP);
            findViewById(R.id.standbyCentre).performClick();
            return true;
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
                || controlsOpen() || standby.getVisibility() == View.VISIBLE
                || fingerDown || rawDown || rawEdge || now() - cancelledAt < 500) return;
        String key = orientation == Configuration.ORIENTATION_LANDSCAPE ? "APP_LANDSCAPE" : "APP_PORTRAIT";
        if (session.status.supportsAppKey(key)) send(key);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (unpairing || requestingShare || ShareService.sharing()) return;
        boolean restored = restoredTicket;
        restoredTicket = false;
        if (restored && editing && !pairingCode.isEmpty() && Config.configured(this)
                && intent.getData() == null && !intent.hasExtra("host")
                && (intent.getAction() == null || Intent.ACTION_MAIN.equals(intent.getAction()))) {
            // This may run either side of the first resume. Let the next
            // onResume reconnect with saved access without redeeming a code.
            setIntent(intent);
            pairingAttempt++;
            setTicket("");
            editing = false;
            setup.setVisibility(View.GONE);
            return;
        }
        applyExtras(intent);
    }

    // Links and explicit intents are equally untrusted. Only pair() persists a proposal.
    private void applyExtras(Intent intent) {
        if (intent == null) return;
        if (intent.getBooleanExtra("open_gps", false)) {
            pendingOpenGps = true;
        }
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
        reviewProposal(proposal);
    }

    private void reviewProposal(Config.Parsed proposal) {
        host.setText(proposal.host);
        token.setText(proposal.token);
        pin.setText(proposal.pin);
        legacy.setChecked(false);
        setTicket(proposal.code);
        pairingCert = proposal.cert;
        setupMsg.setText(pairingCode.isEmpty() ? "Review pairing details and tap Save and connect."
                : (pairingCert.isEmpty() ? "Web connection · Screen sharing unavailable."
                                         : "Encrypted Android connection.")
                        + " Check the address on your PC before pairing.");
        setupMsg.setVisibility(View.VISIBLE);
    }

    private void callAccess() {
        boolean needsAccess = handset.isChecked() && android.os.Build.VERSION.SDK_INT >= 34
                && !getSystemService(android.app.NotificationManager.class).canUseFullScreenIntent();
        findViewById(R.id.btnCallScreen).setVisibility(needsAccess ? View.VISIBLE : View.GONE);
        TextView hint = findViewById(R.id.handsetHint);
        String callHint;
        if (!handset.isChecked()) {
            callHint = "Enable background alerts to see incoming game calls on the lock screen.";
        } else if (needsAccess) {
            callHint = "Full-screen access is off. Calls can ring without waking the screen. Allow access below.";
        } else {
            callHint = "Full-screen access is on. Incoming game calls can wake the screen and show the caller.";
        }
        hint.setText(callHint + " Messages follow Android privacy settings. Stop alerts from the notification.");
    }

    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        centre.resume();
        showDraftNotice();
        callAccess();
        HandsetService.foreground = true;
        StoryCallController.get().addListener(storyCallUiListener);
        if (!requestingShare && !ShareService.sharing() && Config.handsetEnabled(this))
            HandsetService.connect(this);
        driveTick.run();
        applyPreferences();
        if (!editing && !sleeping) beginViewing();
        else if (!editing) listenOnStandby(null);
        immersive();
        if (!Config.onboardingComplete(this) && editing && pairingCode.isEmpty()
                && onboardingQueue == null && onboardingDialog == null) {
            startPermissionOnboarding(false);
        }
    }

    @Override protected void onPause() {
        nsdDiscovery.stop();
        modHub.close();
        centre.pause();
        notices.background();
        resumed = false;
        notices.alerts.stop();
        HandsetService.foreground = false;
        StoryCallController.get().removeListener(storyCallUiListener);
        main.removeCallbacks(driveTick);
        notices.interruptPromptTap();
        audio.release();
        if (voiceCommands != null) voiceCommands.stop();
        stopGyro();
        stopWeaponSensors();
        pairingAttempt++;
        setupBusy(unpairing);
        // A controller-opened phone belongs to the game. Backgrounding Android
        // must neither stow it now nor issue an unlock when we come back.
        if (requestingShare || ShareService.sharing()) {
            endSession(false);
        } else if (session != null && session.origin == PhoneSession.Origin.GAME) {
            // The first poll may still be in flight. The subscription that
            // triggered this session already proved standby is supported.
            sleeping = standbyCapable = true;
            endSession(false);
            showStandby("Slide to unlock");
        } else endSession(true);
        super.onPause();
    }

    @Override public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level >= TRIM_MEMORY_RUNNING_LOW) {
            if (galleryOverlay != null) galleryOverlay.trim();
            if (gpsOverlay != null) gpsOverlay.trim();
        }
    }

    @Override protected void onDestroy() {
        if (onboardingDialog != null) {
            onboardingDialog.dismiss();
            onboardingDialog = null;
        }
        if (pairSaveDialog != null) {
            pairSaveDialog.dismiss();
            pairSaveDialog = null;
        }
        nsdDiscovery.stop();
        main.removeCallbacksAndMessages(null);
        if (playback != null) playback.dismiss();
        if (galleryOverlay != null) galleryOverlay.destroy();
        lanReconnect.close();
        polls.shutdownNow();
        promptSender.shutdownNow();
        // Do not interrupt a pending stow when the activity is finishing.
        if (voiceCommands != null) voiceCommands.stop();
        if (gpsOverlay != null) gpsOverlay.shutdown();
        lookExecutor.shutdownNow();
        commands.shutdown();
        super.onDestroy();
    }

    @Override public void onBackPressed() {
        if (unpairing) return;
        if (ShareService.sharing()) {
            moveTaskToBack(true);
            return;
        }
        // A hardware Back can arrive without ACTION_CANCEL. Native pages
        // may share a route, so retire the finger and its hold timer first.
        // A raw cancellation runs ahead of B on the same command queue.
        cancelGesture();
        if (gpsOverlay != null && gpsOverlay.isSplit() && controlsOpen()) {
            closeControls();
            return;
        }
        if (gpsOverlay != null && gpsOverlay.isOpen()) {
            if (!gpsOverlay.dismissPlaces()) gpsOverlay.closeAnimated();
            return;
        }
        if (cameraMode && cameraTools.restore()) return;
        if (galleryOverlay != null && galleryOverlay.isOpen()) galleryOverlay.back();
        else if (controlsOpen()) closeControls();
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
        if (notices != null) notices.alerts.focus(focused);
        if (cameraTools != null) cameraTools.focus(focused);
        appGeneration++;
        if (focused) noteAppDisplay(getResources().getConfiguration().orientation, false);
        else appDisplay = -1;
        if (focused) {
            immersive();
            if (cameraMode) startGyro();
            updateWeaponSensors();
            refreshLiveNotice();
            showDraftNotice();
        } else {
            liveNotice.clear();
            notices.waiting(null, false);
            notices.interruptPromptTap();
            if (voiceCommands != null) voiceCommands.stop();
            audio.silence();
            cancelGesture();
            finishClip();
            // A dialog or system shade can take focus without pausing us.
            if (cameraMode) stopGyro();
            stopWeaponSensors();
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
        volumeShutterEnabled = prefs.getBoolean("volume_shutter", false);
        volumeRecordEnabled = prefs.getBoolean("volume_record", false);
        touch.setNaturalScroll(Config.naturalScroll(this));
        overlay.setOverlayEnabled(Config.showOverlay(this));
        hapticsEnabled = Config.hapticsEnabled(this);
        phoneWeaponPref = Config.phoneWeaponEnabled(this);
        audio.enable(Config.soundsEnabled(this));
        setRequestedOrientation(Config.lockPortrait(this) ? ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        if (!Config.voiceCommandsEnabled(this) && voiceCommands != null) {
            voiceCommands.stop();
        }
        if (gpsOverlay != null) gpsOverlay.applyCockpitLayout();
        updateWeaponSensors();
    }

    private void setTicket(String code) {
        pairingCode = code;
        pairingCert = "";
        boolean manual = code.isEmpty();
        if (manual) fromQrScan = false;
        host.setEnabled(manual);
        int manualVisibility = manual ? View.VISIBLE : View.GONE;
        findViewById(R.id.manualHint).setVisibility(manualVisibility);
        findViewById(R.id.scanQrBtn).setVisibility(View.VISIBLE);
        findViewById(R.id.portHint).setVisibility(manualVisibility);
        findViewById(R.id.credentials).setVisibility(manualVisibility);
        legacy.setVisibility(manualVisibility);
        findViewById(R.id.manualSetup).setVisibility(manual ? View.GONE : View.VISIBLE);
        updatePairAction();
    }

    private boolean pastedLink() {
        return pairingCode.isEmpty() && host.getText().toString().trim().regionMatches(true, 0, "ifruit://", 0, 9);
    }

    private void updatePairAction() {
        connect.setText(!pairingCode.isEmpty() ? "Pair this phone"
                : pastedLink() ? "Review pairing link" : "Save and connect");
    }

    private void showPcs() {
        List<Config.Pc> pcs = Config.Pc.list(prefs);
        String[] rows = new String[pcs.size()];
        for (int i = 0; i < rows.length; i++) {
            Config.Pc pc = pcs.get(i);
            rows[i] = (pc.active() ? "Current · " : "") + pc.title()
                    + (pc.name.isEmpty() ? "" : "\n" + pc.host);
        }
        new AlertDialog.Builder(this).setTitle("Saved PCs")
                .setItems(rows, (d, which) -> editPc(pcs.get(which)))
                .setPositiveButton("Add PC", (d, which) -> {
                    showSetup();
                    host.setText("");
                    token.setText("");
                    pin.setText("");
                    legacy.setChecked(false);
                    host.requestFocus();
                    setupMessage("Scan a new QR or paste a pairing link. Your current PC stays saved.");
                })
                .setNegativeButton("Close", null).show();
    }

    private void editPc(Config.Pc pc) {
        EditText name = new EditText(this, null, 0, R.style.Field);
        name.setSingleLine(true);
        name.setHint("Name this PC or game");
        name.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(40)});
        name.setText(pc.name);
        name.setSaveEnabled(false);
        FrameLayout wrap = new FrameLayout(this);
        int hPad = Math.round(20 * density);
        wrap.setPadding(hPad, Math.round(8 * density), hPad, 0);
        wrap.addView(name, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        AlertDialog.Builder builder = new AlertDialog.Builder(this)
                .setTitle(pc.active() ? "Current PC" : "Switch PC")
                .setMessage(pc.host + (pc.reference.isEmpty() ? "" : "\nDevice reference · " + pc.reference))
                .setView(wrap)
                .setNeutralButton("Rename", (d, w) -> {
                    pc.rename(prefs, name.getText().toString());
                    refreshPcs();
                    showPcs();
                })
                .setNegativeButton("Forget", (d, w) -> {
                    if (pc.active()) {
                        if (pc.current(prefs)) confirmRemoval(false);
                    } else {
                        new AlertDialog.Builder(this).setTitle("Forget " + pc.title() + "?")
                                .setMessage("Remove this pairing from this phone only.")
                                .setPositiveButton("Forget", (dialog, which) -> {
                                    pc.removeIfInactive(prefs);
                                    refreshPcs();
                                }).setNegativeButton("Cancel", null).show();
                    }
                });
        if (!pc.active()) builder.setPositiveButton("Connect", (d, w) -> {
            if (!pc.current(prefs) || !editing || unpairing) return;
            // Validate with this profile's certificate before changing anything.
            showSetup();
            connectPc(pc);
        });
        builder.show();
    }

    private void refreshPcs() {
        List<Config.Pc> pcs = Config.Pc.list(prefs);
        Button button = findViewById(R.id.savedPcs);
        button.setVisibility(pcs.isEmpty() ? View.GONE : View.VISIBLE);
        String suffix = !pcs.isEmpty() && pcs.get(0).active() ? " · " + pcs.get(0).title() : "";
        button.setText("Saved PCs (" + pcs.size() + ")" + suffix);
    }

    private void updateLiveChipButton(boolean checked) {
        boolean show = checked
                && LiveActivityState.supportsNativeLiveUpdates(android.os.Build.VERSION.SDK_INT)
                && !LiveUpdatePublisher.canPostPromoted(this);
        liveChipPermBtn.setVisibility(show ? View.VISIBLE : View.GONE);
    }

    private void showSetup() {
        if (pairSaveDialog != null) {
            pairSaveDialog.dismiss();
            pairSaveDialog = null;
        }
        restoredTicket = false;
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
        audioHaptics.setEnabled(haptics.isChecked());
        audioHaptics.setChecked(Config.audioHapticsEnabled(this));
        sounds.setChecked(Config.soundsEnabled(this));
        storyCallPhone.setChecked(Config.storyCallPhoneEnabled(this));
        storyCallSpeaker.setChecked(Config.storyCallSpeakerDefault(this));
        hints.setChecked(Config.showOverlay(this));
        portrait.setChecked(Config.lockPortrait(this));
        followGame.setChecked(prefs.getBoolean("follow_game", false));
        dashboard.setChecked(prefs.getBoolean("dashboard", true));
        gpsTeleport.setChecked(prefs.getBoolean("gps_teleport", false));
        cockpitSplitChk.setChecked(Config.cockpitSplitEnabled(this));
        voiceCommandsChk.setChecked(Config.voiceCommandsEnabled(this));
        handset.setChecked(Config.handsetEnabled(this));
        smooth.setChecked(prefs.getBoolean("smooth_camera", true));
        volumeShutter.setChecked(prefs.getBoolean("volume_shutter", false));
        volumeRecord.setChecked(prefs.getBoolean("volume_record", false));
        cameraPacing.setSelection(prefs.getInt("camera_pacing", 0));
        sourceCopy.setChecked(prefs.getBoolean("source_copy", false));
        longCopy.setVisibility(sourceCopy.isChecked() ? View.VISIBLE : View.GONE);
        longCopy.setChecked(prefs.getBoolean("long_copy", false));
        lanDiscoveryChk.setChecked(Config.lanDiscoveryEnabled(this));
        usbTransportChk.setChecked(Config.usbTransportEnabled(this));
        forwardAvcChk.setChecked(Config.forwardAvcEnabled(this));
        boolean liveOn = Config.liveUpdatesEnabled(this);
        liveUpdatesChk.setChecked(liveOn);
        updateLiveChipButton(liveOn);
        phoneWeaponChk.setChecked(Config.phoneWeaponEnabled(this));
        stopWeaponSensors();
        setupMsg.setVisibility(View.GONE);
        refreshPcs();
        renderNearbyPcs(java.util.Collections.emptyList());
        if (Config.lanDiscoveryEnabled(this)) {
            nsdDiscovery.start(this, hosts -> main.post(() -> {
                if (editing && resumed) renderNearbyPcs(hosts);
            }));
        } else {
            nsdDiscovery.stop();
        }
        int saved = Config.configured(this) ? View.VISIBLE : View.GONE;
        findViewById(R.id.btnUnpair).setVisibility(saved);
        findViewById(R.id.btnForget).setVisibility(saved);
        setupBusy(unpairing);
        setup.setVisibility(View.VISIBLE);
        setup.scrollTo(0, 0);
    }

    private void setupBusy(boolean busy) {
        connect.setEnabled(!busy);
        findViewById(R.id.scanQrBtn).setEnabled(!busy);
        findViewById(R.id.savedPcs).setEnabled(!busy);
        cameraPacing.setEnabled(!busy);
        findViewById(R.id.btnUnpair).setEnabled(!busy);
        findViewById(R.id.btnForget).setEnabled(!busy);
    }

    private void pair() {
        restoredTicket = false;
        if (unpairing) return;
        if (pastedLink()) {
            // Never combine a link with credentials prefilled for the saved PC.
            Config.Parsed proposal = Config.parseInput(host.getText().toString(), "", "");
            hideKeyboard();
            if (proposal.host.isEmpty() || (proposal.code.isEmpty()
                    && (proposal.token.isEmpty() || proposal.pin.isEmpty()))) {
                setupMessage("Incomplete pairing link. Scan a fresh code from your PC.");
                return;
            }
            reviewProposal(proposal);
            setup.scrollTo(0, 0);
            return;
        }
        connectPc(null);
    }

    private void connectPc(Config.Pc pc) {
        connectPc(pc, null);
    }

    private void connectPc(Config.Pc pc, LanDiscovery.Resolution nearby) {
        Config.Parsed p = pc == null ? Config.parseInput(host.getText().toString(),
                token.getText().toString(), pin.getText().toString()) : new Config.Parsed();
        if (pc != null) {
            p.host = nearby != null ? nearby.hostUrl : pc.host;
            p.token = pc.token;
            p.pin = pc.pin;
        }
        setupMsg.setVisibility(View.VISIBLE);
        String code = pc == null ? pairingCode : "";
        String cert = nearby != null ? nearby.leafCertSha256 : pc != null ? pc.cert
                : code.isEmpty() ? Config.certificate(this, p.host) : pairingCert;
        String key = nearby != null ? nearby.spkiSha256 : pc != null ? pc.spki : "";
        final boolean askSaveChoice = pc == null && fromQrScan;
        if (p.host.isEmpty() || (code.isEmpty() && (p.token.isEmpty() || p.pin.isEmpty()))) {
            setupMsg.setText("Enter a valid address, token and PIN.");
            return;
        }
        if (!CompanionClient.validCredential(p.token) || !CompanionClient.validCredential(p.pin)) {
            setupMsg.setText("Check the characters in your token and PIN.");
            return;
        }
        boolean legacyQuery = cert.isEmpty() && (pc != null ? pc.legacy : legacy.isChecked());
        setupMsg.setText("Connecting…");
        setupBusy(true);
        int attempt = ++pairingAttempt;
        hideKeyboard();
        // A previous session may still be completing stow and closing its sockets.
        commands.execute(() -> {
            HttpWire.beginPair(p.host, cert, key);
            try {
                if (!code.isEmpty()) {
                    org.json.JSONObject reply = CompanionClient.redeem(p.host, code);
                    String id = reply.optString("deviceID", "");
                    if (id.matches("[0-9a-f]{24}")) p.reference = id.substring(0, 6);
                    p.token = reply.getString("token");
                    p.pin = reply.getString("pin");
                    int port = reply.getInt("port");
                    if ((!cert.isEmpty() && !p.host.endsWith(":" + port))
                            || port < 1 || port > 65535 || p.token.length() < 16 || p.pin.isEmpty())
                        throw new java.io.IOException("Invalid pairing reply");
                    // Only the port may differ when an existing relay serves the game.
                    p.host = p.host.substring(0, p.host.lastIndexOf(':') + 1) + port;
                }
                new CompanionClient(p.host, p.token, p.pin, legacyQuery).confirmPairing();
                String observedSpki = HttpWire.lastVerifiedSpki(p.host);
                main.post(() -> {
                    if (attempt != pairingAttempt || !editing || !resumed) return;
                    if (nearby != null) {
                        if (!pc.activateRecovered(prefs, nearby, observedSpki)) {
                            setupBusy(false);
                            setupMessage("Saved PC changed. Select it again.");
                            refreshPcs();
                            return;
                        }
                    } else {
                        Config.save(this, p.host, p.token, p.pin, legacyQuery, cert, p.reference);
                        if (!cert.isEmpty() && !observedSpki.isEmpty()) {
                            Config.recordVerifiedSpki(this, p.host, observedSpki);
                        }
                    }
                    ShareService.clearReport();
                    Config.setLanDiscoveryEnabled(this, lanDiscoveryChk.isChecked());
                    Config.setUsbTransportEnabled(this, usbTransportChk.isChecked());
                    Config.setForwardAvcEnabled(this, forwardAvcChk.isChecked());
                    Config.setLiveUpdatesEnabled(this, liveUpdatesChk.isChecked());
                    Config.setCockpitSplitEnabled(this, cockpitSplitChk.isChecked());
                    Config.setVoiceCommandsEnabled(this, voiceCommandsChk.isChecked());
                    Config.savePrefs(this, natural.isChecked(), haptics.isChecked(), sounds.isChecked(),
                            hints.isChecked(), portrait.isChecked(), phoneWeaponChk.isChecked());
                    prefs.edit().putBoolean("smooth_camera", smooth.isChecked())
                            .putBoolean("volume_shutter", volumeShutter.isChecked())
                            .putBoolean("volume_record", volumeRecord.isChecked())
                            .putInt("camera_pacing", cameraPacing.getSelectedItemPosition())
                            .putBoolean("source_copy", sourceCopy.isChecked())
                            .putBoolean("long_copy", sourceCopy.isChecked() && longCopy.isChecked())
                            .putBoolean("follow_game", followGame.isChecked())
                            .putBoolean("dashboard", dashboard.isChecked())
                            .putBoolean("gps_teleport", gpsTeleport.isChecked())
                            .putBoolean(Config.AUDIO_HAPTICS, audioHaptics.isChecked())
                            .putBoolean("story_call_phone", storyCallPhone.isChecked())
                            .putBoolean("story_call_speaker_default", storyCallSpeaker.isChecked())
                            .putBoolean("handset", handset.isChecked()).apply();
                    StoryCallController.get().onPreferenceChanged();
                    stopService(new Intent(this, HandsetService.class));
                    if (handset.isChecked()) {
                        if (android.os.Build.VERSION.SDK_INT >= 33 && checkSelfPermission(
                                android.Manifest.permission.POST_NOTIFICATIONS) != 0)
                            requestPermissions(new String[]{android.Manifest.permission.POST_NOTIFICATIONS}, 808);
                        else HandsetService.connect(this);
                    }
                    applyPreferences();
                    fromQrScan = false;
                    refreshPcs();
                    if (askSaveChoice) {
                        setTicket("");
                        setupMsg.setVisibility(View.GONE);
                        setupBusy(false);
                        promptSavePairedSession(p.host, p.reference);
                    } else {
                        beginViewing();
                    }
                });
            } catch (Exception e) {
                main.post(() -> {
                    if (attempt != pairingAttempt || !editing) return;
                    setupBusy(false);
                    if (!code.isEmpty() && !cert.isEmpty() && e instanceof HttpWire.ConnectTimeout) {
                        int port = ((HttpWire.ConnectTimeout) e).port;
                        setupMsg.setText("Connection timed out on port " + port + ". Check the PC address and Wi-Fi. "
                                + "On the PC, open Android connection help in desktop setup, "
                                + "choose an allowed port and scan a new QR.");
                    } else {
                        setupMsg.setText(code.isEmpty() ? errorMessage(e)
                                : "Pairing failed. Check the network and request a new QR on your PC.");
                    }
                });
            } finally {
                HttpWire.endPair();
            }
        });
    }

    private void promptSavePairedSession(String pairedHost, String reference) {
        if (pairSaveDialog != null) {
            pairSaveDialog.dismiss();
            pairSaveDialog = null;
        }
        List<Config.Pc> pcs = Config.Pc.list(prefs);
        java.util.ArrayList<Config.Pc> others = new java.util.ArrayList<>();
        for (Config.Pc entry : pcs) {
            if (!entry.active()) others.add(entry);
        }
        int hPad = Math.round(20 * density);
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(hPad, Math.round(10 * density), hPad, Math.round(4 * density));

        EditText name = new EditText(this, null, 0, R.style.Field);
        name.setSingleLine(true);
        name.setHint(others.isEmpty() ? "Name this session (optional)" : "Session name (optional)");
        name.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(40)});
        name.setSaveEnabled(false);
        body.addView(name, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        android.widget.RadioGroup choices = null;
        if (!others.isEmpty()) {
            TextView choiceTitle = new TextView(this, null, 0, R.style.FruitHeadline);
            choiceTitle.setText("Save location");
            choiceTitle.setTextSize(14);
            choiceTitle.setPadding(0, Math.round(14 * density), 0, Math.round(4 * density));
            body.addView(choiceTitle);

            choices = new android.widget.RadioGroup(this);
            android.widget.RadioButton addNew = new android.widget.RadioButton(this);
            int addNewId = View.generateViewId();
            addNew.setId(addNewId);
            addNew.setText("Add as new session");
            addNew.setTag(null);
            choices.addView(addNew);
            for (Config.Pc existing : others) {
                android.widget.RadioButton opt = new android.widget.RadioButton(this);
                opt.setId(View.generateViewId());
                opt.setText("Replace " + existing.title()
                        + (existing.name.isEmpty() ? "" : " (" + existing.host + ")"));
                opt.setTag(existing);
                choices.addView(opt);
            }
            choices.check(addNewId);
            final String[] autoFilled = {""};
            final android.widget.RadioGroup group = choices;
            choices.setOnCheckedChangeListener((rg, checkedId) -> {
                View selected = group.findViewById(checkedId);
                Object tag = selected == null ? null : selected.getTag();
                String current = name.getText().toString();
                if (current.isEmpty() || current.equals(autoFilled[0])) {
                    String next = tag instanceof Config.Pc ? ((Config.Pc) tag).name : "";
                    name.setText(next);
                    name.setSelection(next.length());
                    autoFilled[0] = next;
                }
            });
            body.addView(choices, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        }

        android.widget.ScrollView scroll = new android.widget.ScrollView(this);
        scroll.addView(body);
        final android.widget.RadioGroup finalChoices = choices;
        AlertDialog dialog = new AlertDialog.Builder(this)
                .setTitle("Save paired session")
                .setMessage("Paired with " + pairedHost + (reference.isEmpty() ? "" : " · " + reference))
                .setView(scroll)
                .setPositiveButton("Save", (d, w) -> {
                    pairSaveDialog = null;
                    Config.Pc target = null;
                    if (finalChoices != null) {
                        View selected = finalChoices.findViewById(finalChoices.getCheckedRadioButtonId());
                        if (selected != null && selected.getTag() instanceof Config.Pc) {
                            target = (Config.Pc) selected.getTag();
                        }
                    }
                    Config.Pc.replaceInactive(prefs, target, name.getText().toString());
                    refreshPcs();
                    beginViewing();
                })
                .setNegativeButton("Skip", (d, w) -> {
                    pairSaveDialog = null;
                    refreshPcs();
                    beginViewing();
                })
                .setOnCancelListener(d -> {
                    pairSaveDialog = null;
                    refreshPcs();
                    beginViewing();
                })
                .create();
        pairSaveDialog = dialog;
        dialog.show();
    }

    private void showStreamReport() {
        ShareStats.Snapshot snapshot = ShareService.snapshot();
        if (snapshot == null) return;
        AlertDialog dialog = new AlertDialog.Builder(this)
                .setTitle(ShareService.sharing() ? "Stream snapshot" : "Last stream")
                .setMessage(snapshot.report())
                .setPositiveButton("Done", null)
                .create();
        // A dialog has its own window. Keep it out of whole-screen captures.
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.show();
    }

    private void confirmShare() {
        if (requestingShare || ShareService.sharing() || !resumed || editing) return;
        if (!ShareLink.ready(this)) {
            Toast.makeText(this, "Pair again using the secure QR code on your PC to share.",
                    Toast.LENGTH_LONG).show();
            return;
        }
        android.widget.CheckBox motion = new android.widget.CheckBox(this);
        motion.setText("Use hardware H.264 for motion");
        motion.setChecked(prefs.getBoolean("share_avc", true));
        android.widget.RadioGroup modes = new android.widget.RadioGroup(this);
        String[] labels = {"Auto (encrypted UDP with TCP fallback)", "TCP only", "Prefer encrypted UDP"};
        int selected = ShareLink.mode(prefs);
        for (int i = 0; i < labels.length; ++i) {
            android.widget.RadioButton option = new android.widget.RadioButton(this);
            option.setId(android.view.View.generateViewId());
            option.setText(labels[i]);
            option.setEnabled(motion.isChecked());
            modes.addView(option);
            if (i == selected) modes.check(option.getId());
        }
        motion.setOnCheckedChangeListener((button, checked) -> {
            for (int i = 0; i < modes.getChildCount(); ++i) modes.getChildAt(i).setEnabled(checked);
        });
        android.widget.LinearLayout options = new android.widget.LinearLayout(this);
        options.setOrientation(android.widget.LinearLayout.VERTICAL);
        int hPad = Math.round(20 * density);
        options.setPadding(hPad, Math.round(10 * density), hPad, Math.round(4 * density));
        options.addView(motion);
        android.widget.LinearLayout.LayoutParams modesLp = new android.widget.LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        modesLp.topMargin = Math.round(4 * density);
        options.addView(modes, modesLp);
        AlertDialog.Builder share = new AlertDialog.Builder(this)
                .setTitle("Share to game")
                .setView(options)
                .setMessage("Open Android on the in-game phone first. Choose one app if possible. "
                        + "Anyone watching or recording the game can see what you share. "
                        + "You keep control on this device. Sharing ends after 30 minutes or when you close the tile.")
                .setPositiveButton("Choose screen", (dialog, which) -> {
                    prefs.edit().putBoolean("share_avc", motion.isChecked())
                            .putInt("share_transport", modes.indexOfChild(
                                    modes.findViewById(modes.getCheckedRadioButtonId()))).apply();
                    requestShare();
                })
                .setNegativeButton("Cancel", null);
        if (ShareService.hasReport())
            share.setNeutralButton("Last stream", (dialog, which) -> showStreamReport());
        share.show();
    }

    private void requestShare() {
        if (!resumed || requestingShare || ShareService.sharing() || !ShareLink.ready(this)) return;
        // The system picker pauses the activity. Relinquish video first without
        // sending Back or Stow to the tile. Even a cancelled share stays asleep.
        requestingShare = sleeping = true;
        standbyCapable = false;
        endSession(false);
        notices.stop(false);
        stopService(new Intent(this, HandsetService.class));
        showStandby("Slide to unlock");
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        if (android.os.Build.VERSION.SDK_INT >= 33 && checkSelfPermission(
                android.Manifest.permission.POST_NOTIFICATIONS) != 0) {
            requestPermissions(new String[]{android.Manifest.permission.POST_NOTIFICATIONS}, SHARE_NOTIFICATIONS);
        } else chooseDisplay();
    }

    private void chooseDisplay() {
        if (!requestingShare) return;
        if (!getSystemService(android.app.NotificationManager.class).areNotificationsEnabled()) {
            Toast.makeText(this, "Enable iFruit notifications for the Stop sharing control.",
                    Toast.LENGTH_LONG).show();
            requestingShare = false;
            refreshSharePanel();
            return;
        }
        try {
            startActivityForResult(getSystemService(android.media.projection.MediaProjectionManager.class)
                    .createScreenCaptureIntent(), SHARE_DISPLAY);
        } catch (RuntimeException blocked) {
            requestingShare = false;
            refreshSharePanel();
            Toast.makeText(this, "Screen sharing is unavailable on this device.", Toast.LENGTH_LONG).show();
        }
    }

    private PermissionOnboarding.Status currentPermissionStatus() {
        android.app.NotificationManager nm = getSystemService(android.app.NotificationManager.class);
        boolean notifOk = android.os.Build.VERSION.SDK_INT < 33
                || checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                == android.content.pm.PackageManager.PERMISSION_GRANTED;
        boolean fsOk = android.os.Build.VERSION.SDK_INT < 34 || (nm != null && nm.canUseFullScreenIntent());
        boolean liveOk = !LiveActivityState.supportsNativeLiveUpdates(android.os.Build.VERSION.SDK_INT)
                || LiveUpdatePublisher.canPostPromoted(this);
        boolean hasCam = getPackageManager().hasSystemFeature(android.content.pm.PackageManager.FEATURE_CAMERA_ANY);
        boolean camOk = !hasCam || checkSelfPermission(android.Manifest.permission.CAMERA)
                == android.content.pm.PackageManager.PERMISSION_GRANTED;
        return new PermissionOnboarding.Status(
                android.os.Build.VERSION.SDK_INT, notifOk, fsOk, liveOk, hasCam, camOk);
    }

    private void startPermissionOnboarding(boolean manual) {
        if (onboardingDialog != null && onboardingDialog.isShowing()) return;
        java.util.List<PermissionOnboarding.Step> steps =
                PermissionOnboarding.pendingSteps(currentPermissionStatus());
        if (steps.isEmpty()) {
            Config.setOnboardingComplete(this, true);
            if (manual) {
                Toast.makeText(this, "All iFruit permissions are already enabled.", Toast.LENGTH_SHORT).show();
            }
            return;
        }
        onboardingQueue = new java.util.ArrayDeque<>(steps);
        onboardingTotal = steps.size();
        onboardingIndex = 0;
        showNextOnboardingStep();
    }

    private void showNextOnboardingStep() {
        if (onboardingDialog != null) {
            onboardingDialog.dismiss();
            onboardingDialog = null;
        }
        if (onboardingQueue == null || onboardingQueue.isEmpty()) {
            onboardingQueue = null;
            Config.setOnboardingComplete(this, true);
            callAccess();
            updateLiveChipButton(liveUpdatesChk.isChecked());
            return;
        }
        PermissionOnboarding.Step step = onboardingQueue.poll();
        onboardingIndex++;
        PermissionOnboarding.Copy copy = PermissionOnboarding.copyFor(step, onboardingIndex, onboardingTotal);
        onboardingDialog = new AlertDialog.Builder(this)
                .setTitle(copy.title)
                .setMessage(copy.message)
                .setCancelable(false)
                .setPositiveButton(copy.positiveLabel, (d, w) -> {
                    onboardingDialog = null;
                    triggerOnboardingStep(step);
                })
                .setNegativeButton(copy.negativeLabel, (d, w) -> {
                    onboardingDialog = null;
                    showNextOnboardingStep();
                })
                .setNeutralButton("Skip all", (d, w) -> {
                    onboardingDialog = null;
                    onboardingQueue = null;
                    Config.setOnboardingComplete(this, true);
                    callAccess();
                    updateLiveChipButton(liveUpdatesChk.isChecked());
                })
                .show();
    }

    private void triggerOnboardingStep(PermissionOnboarding.Step step) {
        try {
            switch (step) {
                case NOTIFICATIONS:
                    if (android.os.Build.VERSION.SDK_INT >= 33) {
                        requestPermissions(new String[]{android.Manifest.permission.POST_NOTIFICATIONS}, ONBOARD_NOTIF);
                        return;
                    }
                    break;
                case FULL_SCREEN_CALLS:
                    if (android.os.Build.VERSION.SDK_INT >= 34) {
                        startActivityForResult(new Intent(
                                android.provider.Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT,
                                android.net.Uri.parse("package:" + getPackageName())), ONBOARD_FULLSCREEN);
                        return;
                    }
                    break;
                case LIVE_UPDATES:
                    startActivityForResult(LiveUpdatePublisher.promotionSettingsIntent(this), ONBOARD_PROMOTED);
                    return;
                case CAMERA:
                    requestPermissions(new String[]{android.Manifest.permission.CAMERA}, ONBOARD_CAMERA);
                    return;
            }
        } catch (RuntimeException unavailable) {
            Toast.makeText(this, "Could not open that setting right now. You can enable it later in Setup.",
                    Toast.LENGTH_SHORT).show();
        }
        showNextOnboardingStep();
    }

    private void startQrScan() {
        if (unpairing) return;
        if (!getPackageManager().hasSystemFeature(android.content.pm.PackageManager.FEATURE_CAMERA_ANY)) {
            setupMessage("No camera detected. Paste the pairing link below instead.");
            return;
        }
        if (checkSelfPermission(android.Manifest.permission.CAMERA)
                != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{android.Manifest.permission.CAMERA}, CAMERA_PERMISSION);
            return;
        }
        try {
            startActivityForResult(new Intent(this, QrScannerActivity.class), SCAN_QR);
        } catch (RuntimeException blocked) {
            setupMessage("Could not open camera scanner. Paste the pairing link below instead.");
        }
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == SCAN_QR) {
            if (result == RESULT_OK && data != null) {
                String link = data.getStringExtra(QrScannerActivity.EXTRA_QR_LINK);
                Config.Parsed proposal = Config.parseInput(link, "", "");
                if (!proposal.host.isEmpty()) {
                    showProposal(proposal);
                    fromQrScan = true;
                    setup.scrollTo(0, 0);
                } else {
                    setupMessage("Invalid pairing QR. Scan a fresh code from your PC.");
                }
            }
            return;
        }
        if (request == ONBOARD_FULLSCREEN || request == ONBOARD_PROMOTED) {
            callAccess();
            updateLiveChipButton(liveUpdatesChk.isChecked());
            showNextOnboardingStep();
            return;
        }
        if (request != SHARE_DISPLAY || !requestingShare) return;
        requestingShare = false;
        if (result == RESULT_OK && data != null && ShareLink.ready(this)) {
            try {
                ShareService.start(this, data);
            } catch (RuntimeException denied) {
                Toast.makeText(this, "Android blocked screen sharing.", Toast.LENGTH_LONG).show();
            }
        }
        refreshSharePanel();
    }

    private void refreshSharePanel() {
        boolean active = ShareService.sharing();
        boolean wasActive = sharePanel.getVisibility() == View.VISIBLE;
        if (active) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            sharePanel.setVisibility(View.VISIBLE);
            if (gpsOverlay != null) gpsOverlay.setUiState(controls.getVisibility() == View.VISIBLE, true);
        } else if (!requestingShare) {
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
            sharePanel.setVisibility(View.GONE);
            if (gpsOverlay != null) gpsOverlay.setUiState(controls.getVisibility() == View.VISIBLE, false);
            if (wasActive && resumed && Config.handsetEnabled(this)) HandsetService.connect(this);
        }
    }

    private final Runnable driveTick = new Runnable() {
        public void run() {
            if (!resumed) return;
            if (ShareService.sharing() != (sharePanel.getVisibility() == View.VISIBLE)) refreshSharePanel();
            updateStats(); // Expire old HTTP timings even when only WebSocket status is active.
            if (sleeping && !editing && prefs.getBoolean("dashboard", true))
                notices.serviceDashboard(Config.handsetEnabled(MainActivity.this) ? HandsetService.directions() : null);
            main.postDelayed(this, 500);
        }
    };

    @Override public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(request, permissions, results);
        if (request == ONBOARD_NOTIF || request == ONBOARD_CAMERA) {
            callAccess();
            updateLiveChipButton(liveUpdatesChk.isChecked());
            showNextOnboardingStep();
            return;
        }
        if (request == CAMERA_PERMISSION) {
            if (results.length > 0 && results[0] == android.content.pm.PackageManager.PERMISSION_GRANTED) {
                startQrScan();
            } else {
                setupMessage("Camera permission denied. You can still paste the pairing link below.");
            }
            return;
        }
        if (request == VOICE_PERMISSION) {
            if (results.length > 0 && results[0] == android.content.pm.PackageManager.PERMISSION_GRANTED) {
                Toast.makeText(this, "Press push-to-talk to start listening.", Toast.LENGTH_SHORT).show();
            } else {
                Toast.makeText(this,
                        "Microphone permission is needed only for push-to-talk voice commands.",
                        Toast.LENGTH_LONG).show();
            }
            return;
        }
        if (request == SHARE_NOTIFICATIONS) {
            chooseDisplay();
            return;
        }
        if (request != 808) return;
        if (getSystemService(android.app.NotificationManager.class).areNotificationsEnabled()) {
            if (resumed && Config.handsetEnabled(this)) HandsetService.connect(this);
        } else {
            prefs.edit().putBoolean("handset", false).apply();
            android.widget.Toast.makeText(this, "Alerts off. Enable notifications in Android settings.",
                    android.widget.Toast.LENGTH_LONG).show();
        }
    }

    private void initStoryCallBar() {
        android.view.ViewGroup root = findViewById(android.R.id.content);
        storyCallBar = new android.widget.LinearLayout(this);
        storyCallBar.setOrientation(android.widget.LinearLayout.VERTICAL);
        storyCallBar.setVisibility(View.GONE);
        float d = getResources().getDisplayMetrics().density;
        int pad = Math.round(14 * d);
        storyCallBar.setPadding(pad, pad, pad, pad);
        storyCallBar.setBackgroundResource(R.drawable.notice);
        storyCallBar.setElevation(Math.round(12 * d));

        storyCallBarText = new android.widget.TextView(this, null, 0, R.style.FruitHeadline);
        storyCallBarText.setTextSize(16);
        storyCallBarText.setMaxLines(1);
        storyCallBarText.setEllipsize(android.text.TextUtils.TruncateAt.END);
        storyCallBar.addView(storyCallBarText);

        android.widget.LinearLayout row = new android.widget.LinearLayout(this);
        row.setOrientation(android.widget.LinearLayout.HORIZONTAL);
        row.setPadding(0, Math.round(10 * d), 0, 0);
        storyCallBarA = new android.widget.Button(this, null, 0, R.style.CallAction);
        storyCallBarB = new android.widget.Button(this, null, 0, R.style.CallAction);
        storyCallBarC = new android.widget.Button(this, null, 0, R.style.CallAction);
        for (android.widget.Button b : new android.widget.Button[]{storyCallBarA, storyCallBarB, storyCallBarC}) {
            b.setFilterTouchesWhenObscured(true);
            StandbyDock.tactile(b);
            android.widget.LinearLayout.LayoutParams bp = new android.widget.LinearLayout.LayoutParams(
                    0, Math.round(48 * d), 1f);
            bp.setMargins(Math.round(4 * d), 0, Math.round(4 * d), 0);
            row.addView(b, bp);
        }
        storyCallBar.addView(row);

        android.widget.FrameLayout.LayoutParams lp = new android.widget.FrameLayout.LayoutParams(
                android.view.ViewGroup.LayoutParams.MATCH_PARENT,
                android.view.ViewGroup.LayoutParams.WRAP_CONTENT,
                android.view.Gravity.TOP);
        int margin = Math.round(12 * d);
        lp.setMargins(margin, Math.round(38 * d), margin, 0);
        root.addView(storyCallBar, lp);
    }

    private void tintStoryCallButton(android.widget.Button button, int colorRes) {
        button.setBackgroundTintList(android.content.res.ColorStateList.valueOf(getColor(colorRes)));
    }

    private boolean voiceContextEligible() {
        return Config.voiceCommandsEnabled(this) && resumed && hasWindowFocus() && !editing && !cameraMode
                && (sleeping || gpsOverlay != null && gpsOverlay.isOpen());
    }

    private String dispatchVoiceCommand(VoiceCommand.Result command, StoryCallController.Snapshot story,
            Predicate<VoiceCommand.Kind> prompt) {
        if (command == null || command.kind == VoiceCommand.Kind.UNKNOWN) {
            return "Command unclear. Try again.";
        }
        switch (command.kind) {
            case NAVIGATE_FAVOURITE:
                return gpsOverlay != null ? gpsOverlay.executeVoiceNavigateFavourite(command.target)
                        : "Open GPS while connected to the game";
            case NAVIGATE_NEAREST:
                return gpsOverlay != null ? gpsOverlay.executeVoiceNavigateNearest(command.target)
                        : "Open GPS while connected to the game";
            case CLEAR_PIN:
                return gpsOverlay != null ? gpsOverlay.executeVoiceClearPin()
                        : "Open GPS while connected to the game";
            case CALL_ANSWER:
            case CALL_DECLINE:
            case CALL_HANGUP:
                return dispatchVoiceCall(command.kind, story, prompt);
            case STATION_NEXT:
                return gpsOverlay != null ? gpsOverlay.executeVoiceStationStep(1)
                        : "Station controls unavailable";
            case STATION_PREV:
                return gpsOverlay != null ? gpsOverlay.executeVoiceStationStep(-1)
                        : "Station controls unavailable";
            default:
                return "Command not recognized";
        }
    }

    private String dispatchVoiceCall(VoiceCommand.Kind kind, StoryCallController.Snapshot started,
            Predicate<VoiceCommand.Kind> prompt) {
        StoryCallController controller = StoryCallController.get();
        StoryCallController.Snapshot current = controller.snapshot();
        if (started == null) {
            if ((Config.storyCallPhoneEnabled(this) && current.call != null)
                    || !prompt.test(kind)) return "No matching active call";
            return kind == VoiceCommand.Kind.CALL_ANSWER ? "Answering call"
                    : kind == VoiceCommand.Kind.CALL_DECLINE ? "Declining call" : "Ending call";
        }
        if (!Config.storyCallPhoneEnabled(this) || !current.matches(started.ticket)
                || !current.call.phase.equals(started.call.phase) || current.busy) {
            return "Call changed. Try again.";
        }
        switch (kind) {
            case CALL_ANSWER:
                if (!current.mayAnswer()) return "Call cannot be answered";
                controller.answer(current.ticket, Config.storyCallSpeakerDefault(this));
                return "Answering " + current.call.name;
            case CALL_DECLINE:
                if (!current.call.ringing()) return "Call is no longer ringing";
                controller.end(current.ticket, true);
                return "Declining " + current.call.name;
            case CALL_HANGUP:
                if (!current.call.connected() || !current.call.canHangup) return "Call cannot be ended";
                controller.end(current.ticket, false);
                return "Ending call";
            default:
                return "Command unclear. Try again.";
        }
    }

    private void renderStoryCallBar(StoryCallController.Snapshot snap) {
        if (gpsOverlay != null) {
            gpsOverlay.updateAlerts(snap, notices != null ? notices.activePrompt() : null);
        }
        if (storyCallBar == null) return;
        CompanionClient.StoryCall sc = snap.call;
        if (sc == null || editing || !Config.storyCallPhoneEnabled(this)
                || (gpsOverlay != null && gpsOverlay.showsCockpitAlert())) {
            storyCallBar.setVisibility(View.GONE);
            return;
        }
        StoryCallController controller = StoryCallController.get();
        storyCallBar.setVisibility(View.VISIBLE);
        storyCallBarText.setText(sc.name + "  ·  " + snap.route);
        // Starting an activity pauses the viewer, which closes its own socket.
        // Only open the separate call window when the service owns the call.
        storyCallBarText.setOnClickListener(snap.service ? v -> openStoryCall(snap.ticket) : null);
        storyCallBarA.setEnabled(sc.ringing() ? snap.mayAnswer() : !snap.busy && snap.onPhone);
        storyCallBarB.setEnabled(sc.ringing() ? snap.mayAnswer() : snap.mayRoute());
        storyCallBarC.setEnabled(!snap.busy && (sc.ringing() || sc.canHangup));
        storyCallBarC.setOnClickListener(v -> {
            controller.end(snap.ticket, sc.ringing());
        });
        if (sc.ringing()) {
            storyCallBarA.setText("Speaker");
            tintStoryCallButton(storyCallBarA, R.color.callAnswer);
            storyCallBarA.setOnClickListener(v -> {
                controller.answer(snap.ticket, true);
                if (snap.service) openStoryCall(snap.ticket);
            });
            storyCallBarB.setText("Earpiece");
            tintStoryCallButton(storyCallBarB, R.color.callEarpiece);
            storyCallBarB.setOnClickListener(v -> {
                controller.answer(snap.ticket, false);
                if (snap.service) openStoryCall(snap.ticket);
            });
            storyCallBarC.setText("Decline");
            tintStoryCallButton(storyCallBarC, R.color.callDecline);
        } else {
            storyCallBarA.setText(snap.speaker ? "Earpiece" : "Speaker");
            tintStoryCallButton(storyCallBarA, snap.speaker ? R.color.callAnswer : R.color.callNeutral);
            storyCallBarA.setOnClickListener(v -> controller.toggleSpeaker(snap.ticket));
            storyCallBarB.setText(snap.onPhone ? "PC audio" : "Phone");
            tintStoryCallButton(storyCallBarB, snap.onPhone ? R.color.callNeutral : R.color.callRoute);
            storyCallBarB.setOnClickListener(v -> controller.togglePcAudio(snap.ticket));
            storyCallBarC.setText("End");
            tintStoryCallButton(storyCallBarC, R.color.callDecline);
        }
        for (android.widget.Button b : new android.widget.Button[]{storyCallBarA, storyCallBarB, storyCallBarC})
            b.setAlpha(b.isEnabled() ? 1f : .5f);
    }

    private void openStoryCall(String ticket) {
        if (StoryCallController.get().snapshot().matches(ticket))
            startActivity(new Intent(this, IncomingCallActivity.class)
                    .setData(android.net.Uri.parse("ifruit-call://story/" + ticket)));
    }

    private void hideKeyboard() {
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(host.getWindowToken(), 0);
    }

    private void renderNearbyPcs(List<LanDiscovery.DiscoveredHost> hosts) {
        if (nearbyPcsBox == null || nearbyPcsList == null) return;
        nearbyPcsList.removeAllViews();
        if (hosts == null || hosts.isEmpty()) {
            nearbyPcsBox.setVisibility(View.GONE);
            return;
        }
        nearbyPcsBox.setVisibility(View.VISIBLE);
        for (LanDiscovery.DiscoveredHost item : hosts) {
            String url = item.tlsPort > 0
                    ? "https://" + item.hostIp + ":" + item.tlsPort
                    : "http://" + item.hostIp + ":" + item.httpPort;
            String runnerLabel = "pengvin".equals(item.runner) ? "PengVIn"
                    : "vodka".equals(item.runner) ? "Vodka" : "PC";
            Button btn = new Button(this, null, 0, R.style.Action);
            btn.setAllCaps(false);
            btn.setPadding(Math.round(16 * density), 0, Math.round(16 * density), 0);
            StandbyDock.tactile(btn);
            btn.setText(runnerLabel + " · " + item.hostIp + ":"
                    + (item.tlsPort > 0 ? item.tlsPort : item.httpPort));
            btn.setOnClickListener(v -> {
                if (!editing || unpairing || !connect.isEnabled()) return;
                for (Config.Pc pc : Config.Pc.list(prefs)) {
                    if (!LanDiscovery.isLanAutoDiscoverable(pc.host)) continue;
                    LanDiscovery.Resolution match = LanDiscovery.resolve(
                            pc.identity(), Collections.singletonList(item));
                    if (match != null) {
                        // The advertisement is a hint. Verify the selected profile before swapping it in.
                        connectPc(pc, match);
                        return;
                    }
                }
                host.setText(url);
                token.setText("");
                pin.setText("");
                setTicket("");
                pairingCert = "";
                setupMessage("Selected " + item.hostIp
                        + ". Scan or paste the pairing link from your PC to pair.");
            });
            android.widget.LinearLayout.LayoutParams lp = new android.widget.LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            lp.bottomMargin = Math.round(8 * density);
            nearbyPcsList.addView(btn, lp);
        }
    }

    private void beginViewing() {
        beginViewing(PhoneSession.Origin.HANDSET);
    }

    private void beginViewing(PhoneSession.Origin origin) {
        if (!resumed || session != null || requestingShare || ShareService.sharing()) return;
        if (!CompanionClient.validCredential(Config.token(this)) || !CompanionClient.validCredential(Config.pin(this))) {
            showSetup();
            return;
        }
        nsdDiscovery.stop();
        editing = sleeping = false;
        notices.waking(origin != PhoneSession.Origin.HANDSET, prefs.getBoolean("dashboard", true));
        standbyCapable = false;
        hideKeyboard();
        setup.setVisibility(View.GONE);
        immersive();
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        showStandby("Connecting…");
        openedAt = now();
        String savedHost = Config.host(this);
        String savedToken = Config.token(this);
        String savedPin = Config.pin(this);
        boolean legacyMode = Config.legacyQuery(this);
        String savedCert = Config.certificate(this, savedHost);
        String savedSpki = Config.spki(this);
        boolean tryUsb = Config.usbTransportEnabled(this) && !legacyMode && !skipUsbOnce
                && LanDiscovery.isValidSha256Hex(savedCert);
        skipUsbOnce = false;
        String usbUrl = tryUsb
                ? UsbEndpoint.rewriteForUsbLoopback(savedHost, UsbEndpoint.extractPort(savedHost), true)
                : null;
        if (usbUrl == null || usbUrl.equals(savedHost)) {
            HttpWire.setUsbAlias("");
            usingUsb = false;
            startViewingSession(savedHost, savedToken, savedPin, legacyMode, origin);
            return;
        }
        String authHdr = CompanionClient.bearerHeader(savedToken, savedPin);
        int myAttempt = ++pairingAttempt;
        commands.execute(() -> {
            boolean useLoopback = HttpWire.probeUsb(usbUrl, savedCert, savedSpki, authHdr) != null;
            main.post(() -> {
                if (myAttempt != pairingAttempt || !resumed || editing || session != null) return;
                if (!savedHost.equals(Config.host(this)) || !savedToken.equals(Config.token(this))
                        || !savedCert.equals(Config.certificate(this, savedHost))) {
                    beginViewing(origin);
                    return;
                }
                if (useLoopback) {
                    HttpWire.setUsbAlias(usbUrl);
                    usingUsb = true;
                    android.util.Log.i("iFruitUsb", "Connected over USB loopback " + usbUrl);
                    startViewingSession(usbUrl, savedToken, savedPin, false, origin);
                } else {
                    HttpWire.setUsbAlias("");
                    usingUsb = false;
                    startViewingSession(savedHost, savedToken, savedPin, legacyMode, origin);
                }
            });
        });
    }

    private void failoverFromUsb() {
        android.util.Log.i("iFruitUsb", "USB tunnel lost; failing over to Wi-Fi");
        HttpWire.setUsbAlias("");
        usingUsb = false;
        skipUsbOnce = true;
        consecutivePollFailures = 0;
        endSession(false);
        beginViewing();
    }

    private void startViewingSession(String activeHost, String token, String pin,
            boolean legacyMode, PhoneSession.Origin origin) {
        if (!resumed || session != null || requestingShare || ShareService.sharing()) return;
        PhoneSession next = new PhoneSession(new CompanionClient(activeHost, token, pin, legacyMode), origin);
        session = next;
        consecutivePollFailures = 0;
        commands.execute(() -> main.post(() -> {
            if (next != session) return;
            MjpegStream reader = new MjpegStream(next.client, this,
                    prefs.getInt("camera_pacing", 0), Config.forwardAvcEnabled(this));
            if (cameraMode || clip != null) reader.setCameraMode(true);
            stream = reader;
            new Thread(reader, "ifruit-video").start();
            poll();
            checkFrame();
        }));
    }

    private void sleepPhone(boolean stow) {
        CompanionClient.Status last = session == null ? null : session.status;
        PhoneSession.Origin interrupted = !stow && last != null && last.callHandoff
                && session.lastFrame != 0 && hasWindowFocus() ? session.origin : null;
        standbyCapable = last != null && session.client.authHeader != null
                && (last.standbyNotices || last.phoneAlert || (last.followCapable && prefs.getBoolean("follow_game", false))
                    || (last.driveCapable && prefs.getBoolean("dashboard", true)));
        WsClient carry = standbyCapable && last.ws ? wsClient : null;
        if (carry != null) {
            wsClient = null;
            wsOpen = false;
        }
        sleeping = true;
        endSession(stow);
        showStandby("Slide to unlock");
        listenOnStandby(carry);
        if (carry != null && notices.owns(carry)) {
            notices.status(carry, last);
            if (interrupted != null && carry.currentStatus(last)) notices.yieldedVideo(interrupted);
        }
    }

    private void listenOnStandby(WsClient carry) {
        if (standbyCapable && resumed && sleeping && !editing && session == null
                && !Config.legacyQuery(this) && Config.configured(this)) {
            notices.start(new CompanionClient(Config.host(this), Config.token(this),
                    Config.pin(this), false), hapticsEnabled, carry, prefs.getBoolean("follow_game", false),
                    prefs.getBoolean("dashboard", true));
        }
        if (carry != null && !notices.owns(carry)) {
            audio.stop(carry);
            carry.stop();
        }
    }

    private void revealPhone() {
        // Draw the departing lock screen over the first frame without delaying
        // the live state or leaving an invisible touch target above the phone.
        if (resumed && !editing && standby.isShown() && standby.getHeight() > 0
                && android.animation.ValueAnimator.areAnimatorsEnabled()) {
            android.view.animation.AnimationSet lift = new android.view.animation.AnimationSet(true);
            lift.addAnimation(new android.view.animation.TranslateAnimation(
                    0, 0, 0, -.23f * standby.getHeight()));
            lift.addAnimation(new android.view.animation.AlphaAnimation(1f, 0f));
            lift.setDuration(360);
            lift.setInterpolator(new android.view.animation.PathInterpolator(.32f, 0f, .18f, 1f));
            standby.startAnimation(lift);

            android.view.animation.ScaleAnimation settle = new android.view.animation.ScaleAnimation(
                    1.12f, 1f, 1.12f, 1f, screen.getWidth() * .5f, screen.getHeight() * .5f);
            settle.setDuration(460);
            settle.setInterpolator(new android.view.animation.PathInterpolator(.2f, .78f, .22f, 1f));
            screen.startAnimation(settle);
        }
        standby.setVisibility(View.GONE);
    }

    private void showStandby(String text) {
        cancelUnlockWait();
        liveNotice.clear();
        if (session != null && session.useGamePhone(now())) text = "Use the in-game phone";
        applyCameraMode(false);
        if (standby.getVisibility() != View.VISIBLE) {
            closeControlsImmediate();
            cancelGesture();
            handle.setVisibility(View.GONE);
            standby.clearAnimation();
            screen.clearAnimation();
            standby.setVisibility(View.VISIBLE);
            if (gpsOverlay != null) gpsOverlay.updatePillVisibility();
        }
        if (!text.contentEquals(statusText.getText())) statusText.setText(text);
    }

    private void endSession(boolean stow) {
        if (clip != null) clip.cancelCopy();
        preview.clear();
        liveNotice.clear();
        notices.stop(sleeping && session != null);
        closeControlsImmediate();
        cancelGesture();
        finishClip();
        cameraMode = false;
        if (cameraTools != null) cameraTools.route(false);
        if (cameraBar != null) cameraBar.setVisibility(View.GONE);
        if (voiceCommands != null) voiceCommands.stop();
        stopGyro();
        stopWeaponSensors();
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
        cancelUnlockWait();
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
            @Override public void onPreview(WsClient owner, byte[] packet) {
                PhonePreview.Card card = PhonePreview.decode(packet);
                main.post(() -> {
                    if (owner != wsClient || current != session || !owner.isOpen()) return;
                    preview.receive(card, current, now());
                    updateControlFeedback(false);
                });
            }
            @Override public void onWeaponHit(WsClient owner, float strength) {
                main.post(() -> {
                    if (owner != wsClient || session != current || !hasWindowFocus()) return;
                    if (hapticsEnabled && screen != null) {
                        HapticPlayer.feedback(screen, HapticFeedbackConstants.LONG_PRESS);
                    }
                });
            }
            @Override public void onGps(WsClient owner, org.json.JSONObject map, long startedMs) {
                main.post(() -> {
                    if (gpsOverlay != null) gpsOverlay.receive(owner, map, startedMs);
                });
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
                    if (gpsOverlay != null) {
                        gpsOverlay.pair(current.client);
                        gpsOverlay.status(owner, s);
                        if (pendingOpenGps && !gpsOverlay.isOpen()) {
                            pendingOpenGps = false;
                            findViewById(R.id.standbyGps).performClick();
                        }
                    }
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
                        case "stale_map": if (gpsOverlay != null) gpsOverlay.stale(owner); return;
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
                    updateWeaponSensors();
                    if (!open) {
                        if (gpsOverlay != null) gpsOverlay.stop();
                        preview.clear();
                        closeCatalogSearch();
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
        if (live == null) {
            StoryCallController.get().watch(wsClient, current.client, false);
            new Thread(wsClient, "ifruit-ws").start();
        }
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
        preview.refresh(session, now());
        handle.setContentDescription(preview.visible() ? "Preview and phone controls" : phase.description);
        gestureHint.setText(phase == PhoneSession.ControlPhase.READY ? readyHint(s) : phase.hint);
        boolean loading = phase == PhoneSession.ControlPhase.LOADING;
        long delayMs = session.feedbackDelay();
        boolean delay = (loading || phase == PhoneSession.ControlPhase.VIEW_ONLY && s.frameRoutes)
                && !reveal && elapsed < delayMs && viewOnlyLabel.getVisibility() != View.VISIBLE;
        viewOnlyLabel.animate().cancel();
        viewOnlyLabel.setAlpha(1f);
        viewOnlyLabel.setText(phase.label);
        viewOnlyLabel.setVisibility(s.phoneVisible && !delay && phase != PhoneSession.ControlPhase.READY
                ? View.VISIBLE : View.GONE);
        if (openingSince < 0) return;
        if (delay) main.postDelayed(refreshFeedback, delayMs - elapsed);
        else if (loading && s.viewOnly && session.routePresented())
            main.postDelayed(refreshFeedback, PhoneSession.VIEW_ONLY_MS - elapsed);
    }

    private String readyHint(CompanionClient.Status s) {
        if (s.catalogSearch != null && wsOpen)
            return "Tap the search box to type on Android. Use OK in the game to finish.";
        if (s.gallery) return "Swipe left for the next photo or right for the previous one. Use Back to return.";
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
        CompanionClient.Status previous = current.status;
        boolean changed = current.updateStatus(s, now());
        if (clip != null && saving && !ClipPolicy.sameCamera(current.status, clip.route))
            clip.cancelCopy();
        if (preview.visible() && !current.showsPreview(preview.route(), now())) preview.clear();
        if (changed) {
            closeCatalogSearch();
            cancelGesture();
            fitPage(s, displayed);
            navigatingUntil = 0;
            refreshControls(current);
        } else if (previous != null && previous.gameControls != current.status.gameControls) {
            // A read-only hint can change without invalidating the route or input.
            updateControlFeedback(false);
        }
        if (openingFrame != null && s.phoneVisible && !s.stowing) {
            Frame opening = openingFrame;
            openingFrame = null;
            present(opening);
        }
        if (s.ws && wsClient == null && current.client.authHeader != null) startWs(current);
        else if (!s.ws) notices.stop();
        applyCameraMode(s.camera && canTouch() && standby.getVisibility() != View.VISIBLE);
        updateWeaponSensors();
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
        if (current.returnToDashboard(s, now()) && prefs.getBoolean("dashboard", true)) {
            sleepPhone(false);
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
        // Status authenticates the session. A buffered picture or WebSocket push
        // must not hide a rejection, and the watchdog must not invite a stale retry.
        if (error instanceof CompanionClient.HttpException) {
            int code = ((CompanionClient.HttpException) error).code;
            if (code == 403 && usingUsb) {
                failoverFromUsb();
                return;
            }
            if (code == 401 || code == 403) {
                standbyCapable = false;
                endSession(false);
                sleeping = true;
                showStandby("Pairing rejected. Open Setup or scan a new QR code.");
                return;
            }
        }
        // A push received during the request is newer than the pending snapshot.
        if (current.pushedStatus == revision) {
            if (error == null) {
                consecutivePollFailures = 0;
                String activeHost = current.client.base;
                String observedSpki = HttpWire.lastVerifiedSpki(activeHost);
                if (!observedSpki.isEmpty()) Config.recordVerifiedSpki(this, activeHost, observedSpki);
                if (!current.staleStatus(status)) applyStatus(current, wasLive, status);
            } else {
                consecutivePollFailures++;
                if (usingUsb && consecutivePollFailures >= 2) {
                    failoverFromUsb();
                    return;
                }
                if (consecutivePollFailures >= 2) {
                    lanReconnect.attempt(this, current.client,
                            () -> resumed && !editing && session == current && consecutivePollFailures >= 2,
                            () -> {
                                consecutivePollFailures = 0;
                                endSession(false);
                                beginViewing(current.origin);
                            });
                }
                if (session == current && !current.live(now())) showStandby(errorMessage(error));
            }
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
        if (clip != null) {
            // A new route can arrive ahead of status. A temporary loss of
            // controls on the same route must not abort an existing download.
            if (saving && displayed.route != clip.route) clip.cancelCopy();
            else if (!saving && !recordable(clip.route)) finishClip();
        }
        if (standby.getVisibility() != View.VISIBLE) return;
        if (current.status.camera || current.status.landscape || !current.status.frameRoutes) {
            finishUnlock();
            return;
        }
        // The first frame can be a cached, fully coloured home screen, followed
        // by the game's grey loading backdrop. Keep standby over both phases.
        if (unlockStarted < 0) {
            unlockStarted = now();
            main.postDelayed(checkUnlock, OpeningWallpaper.SETTLE_MS);
        } else if (now() - unlockStarted >= OpeningWallpaper.SETTLE_MS) {
            checkUnlockFrame();
        }
    }

    private long unlockStarted = -1;
    private final Runnable checkUnlock = this::checkUnlockFrame;

    private void cancelUnlockWait() {
        main.removeCallbacks(checkUnlock);
        unlockStarted = -1;
    }

    private void checkUnlockFrame() {
        if (unlockStarted < 0 || session == null || displayed == null || displayed.owner != stream
                || session.status == null || !session.status.phoneVisible || session.status.stowing
                || standby.getVisibility() != View.VISIBLE) {
            cancelUnlockWait();
            return;
        }
        Bitmap image = displayed.image;
        long delay = OpeningWallpaper.waitMillis(now() - unlockStarted,
                image.getWidth(), image.getHeight(), image::getPixel);
        if (delay == 0) finishUnlock();
        else if (!main.hasCallbacks(checkUnlock)) main.postDelayed(checkUnlock, delay);
    }

    private void finishUnlock() {
        cancelUnlockWait();
        revealPhone();
        if (gpsOverlay != null) gpsOverlay.updatePillVisibility();
        applyCameraMode(session.status.camera && canTouch());
        if (!cameraMode) handle.setVisibility(View.VISIBLE);
        refreshLiveNotice();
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
                preview.clear();
                closeCatalogSearch();
                cancelGesture();
                refreshControls(session);
                applyCameraMode(false);
            }
            if (!session.live(now()) && session.lastFrame != 0) showStandby("Reconnecting…");
        });
    }

    private boolean controlsOpen() {
        return controls.getVisibility() == View.VISIBLE && !controlsClosing;
    }

    private void setControlsBlur(boolean active) {
        FruitMotion.setBackdropBlur(findViewById(R.id.livePhonePane), active ? 10f : 0f);
        if (gpsOverlay != null && gpsOverlay.isSplit()) {
            FruitMotion.setBackdropBlur(findViewById(R.id.gpsSheet), active ? 10f : 0f);
        } else {
            FruitMotion.setBackdropBlur(findViewById(R.id.gpsSheet), 0f);
        }
    }

    private void openControls() {
        if (!liveScreen()) return;
        appGeneration++;
        cancelGesture();
        if (catalogPage == null) feedback(HapticFeedbackConstants.CONTEXT_CLICK);
        controlsClosing = false;
        sheetDragging = false;
        controls.animate().cancel();
        sheet.animate().cancel();
        controls.setClickable(true);
        controls.setVisibility(View.VISIBLE);
        if (gpsOverlay != null) gpsOverlay.setUiState(true, ShareService.sharing());
        controls.requestApplyInsets();
        liveNotice.position();
        updateStats();
        setControlsBlur(true);
        if (FruitMotion.enabled()) {
            controls.setAlpha(0f);
            controls.animate().alpha(1f).setDuration(200)
                    .setInterpolator(FruitMotion.FLUID_OUT).start();
            sheet.setAlpha(1f);
            sheet.setTranslationY(68 * density);
            sheet.setScaleX(0.96f);
            sheet.setScaleY(0.96f);
            sheet.animate().translationY(0f).scaleX(1f).scaleY(1f)
                    .setDuration(300).setInterpolator(FruitMotion.FLUID_OUT).start();
        } else {
            controls.setAlpha(1f);
            sheet.setAlpha(1f);
            sheet.setTranslationY(0f);
            sheet.setScaleX(1f);
            sheet.setScaleY(1f);
        }
        // Only an explicit opening on this rendered field can summon the IME.
        // A page change while the sheet is open must never steal focus.
        if (catalogPage != null) {
            CompanionClient.Status page = catalogPage;
            catalogText.post(() -> {
                if (page == catalogPage && catalogText.isShown() && hasWindowFocus()
                        && catalogReady(page) && catalogText.requestFocus())
                    getSystemService(InputMethodManager.class).showSoftInput(catalogText, 0);
            });
            return;
        }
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
        if (usingUsb) info = "USB · " + info;
        long http = session.client.recentHttpMs(System.nanoTime());
        if (http >= 0) info += " · HTTP " + http + " ms";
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
        clearDraft(phoneText);
    }

    private void clearDraft(EditText field) {
        if (field == null) return;
        if (field.hasFocus()) {
            getSystemService(InputMethodManager.class).hideSoftInputFromWindow(field.getWindowToken(), 0);
            field.clearFocus();
        }
        if (field.length() != 0) field.setText("");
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

    private void resetControlsState() {
        if (catalogPage != null) {
            catalogPage = null;
            clearDraft(catalogText);
            catalogText.setError(null);
            findViewById(R.id.catalogPanel).setVisibility(View.GONE);
            findViewById(R.id.regularPanel).setVisibility(View.VISIBLE);
            controls.requestApplyInsets();
        }
        clearDraft();
        setControlsBlur(false);
        if (gpsOverlay != null) gpsOverlay.setUiState(false, ShareService.sharing());
        liveNotice.position();
    }

    private void closeControlsImmediate() {
        controlsClosing = false;
        sheetDragging = false;
        controls.animate().cancel();
        sheet.animate().cancel();
        resetControlsState();
        controls.setVisibility(View.GONE);
        controls.setClickable(true);
        controls.setAlpha(1f);
        sheet.setAlpha(1f);
        sheet.setTranslationY(0f);
        sheet.setScaleX(1f);
        sheet.setScaleY(1f);
        liveNotice.position();
    }

    private void closeControls() {
        if (controls.getVisibility() != View.VISIBLE || controlsClosing) return;
        if (!FruitMotion.enabled()) {
            closeControlsImmediate();
            return;
        }
        controlsClosing = true;
        sheetDragging = false;
        controls.setClickable(false);
        controls.animate().cancel();
        sheet.animate().cancel();
        resetControlsState();
        controls.animate().alpha(0f).setDuration(185)
                .setInterpolator(FruitMotion.EXIT_EASE).start();
        sheet.animate().translationY(52 * density).scaleX(0.96f).scaleY(0.96f).alpha(0f)
                .setDuration(185).setInterpolator(FruitMotion.EXIT_EASE)
                .withEndAction(() -> {
                    if (!controlsClosing) return;
                    controlsClosing = false;
                    controls.setVisibility(View.GONE);
                    controls.setClickable(true);
                    controls.setAlpha(1f);
                    sheet.setAlpha(1f);
                    sheet.setTranslationY(0f);
                    sheet.setScaleX(1f);
                    sheet.setScaleY(1f);
                    liveNotice.position();
                }).start();
    }

    private void browsePreview(boolean next) {
        PhonePreview.Card card = preview.current();
        WsClient ws = wsClient;
        PhoneSession current = session;
        if (ws == null || !wsOpen || card == null || !preview.visible()
                || (card.directions & (next ? 2 : 1)) == 0 || !current.showsPreview(card.route, now())) return;
        CompanionClient.Status page = current.status;
        long started = now(), generation = appGeneration;
        commands.execute(() -> ws.sendPreviewStep(page, card.ticket, next, () ->
                ws == wsClient && current == session && generation == appGeneration
                        && preview.current() == card && now() - started <= 150
                        && current.showsPreview(card.route, now())));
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
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    v.setTag(new SheetPress(event.getDownTime(), appGeneration));
                    v.animate().cancel();
                    if (FruitMotion.enabled()) {
                        v.animate().scaleX(0.93f).scaleY(0.93f).alpha(0.84f)
                                .setDuration(85).setInterpolator(FruitMotion.PRESS_DOWN).start();
                    }
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    if (event.getActionMasked() == MotionEvent.ACTION_CANCEL) v.setTag(null);
                    v.animate().cancel();
                    if (FruitMotion.enabled()) {
                        v.animate().scaleX(1f).scaleY(1f).alpha(1f)
                                .setDuration(250).setInterpolator(FruitMotion.SPRING_POP).start();
                    } else {
                        v.setScaleX(1f);
                        v.setScaleY(1f);
                        v.setAlpha(1f);
                    }
                    break;
            }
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
                    || !controlsOpen()) return;
            // Accessibility clicks have no preceding touch or key event.
            if (down != null && (id == R.id.previewPrevious || id == R.id.previewNext)
                    && down.card != preview.current()) return;
            if (down != null && (down.generation != appGeneration
                    || !(field ? session.acceptsEdit(down.at) : session.acceptsGesture(down.at)))) return;
            action.run();
        });
    }

    private final class SheetPress {
        final PhonePreview.Card card = preview.current();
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
        cameraTools.updateHud(gyroOn, gyroGain);
        camGyroGear.setContentDescription(String.format(Locale.US,
                "Camera Pro settings, gyro sensitivity %.2f times", gyroGain));
        camGyroGear.setTooltipText("Camera Pro settings");
    }

    private boolean allowCleanView() {
        return cameraMode && clip == null && !preparing && !saving && !captureToast.isShown();
    }

    private void showGyroGainDialog() {
        int pad = (int) (20 * getResources().getDisplayMetrics().density);
        AlertDialog.Builder dialog = new AlertDialog.Builder(this, R.style.CameraSettings);
        LinearLayout box = new LinearLayout(dialog.getContext());
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(pad, pad / 2, pad, 0);
        TextView value = new TextView(box.getContext(), null, 0, R.style.FruitHeadline);
        value.setTextColor(getColor(R.color.cameraGold));
        value.setTextSize(16);
        value.setText(String.format(Locale.US, "Sensitivity: %.2f\u00d7", gyroGain));
        SeekBar slider = new SeekBar(box.getContext());
        slider.setMinimumHeight(Math.round(48 * density));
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
        MjpegStream current = stream;
        MjpegStream.Reader reader = current == null ? null : current.recordingSource();
        TextView pacing = new TextView(box.getContext(), null, 0, R.style.Hint);
        pacing.setPadding(0, pad / 2, 0, 0);
        pacing.setText(reader == null ? "Waiting for camera pacing" : reader.pacingLabel);
        box.addView(pacing);
        CameraTools.Options options = cameraTools.new Options(box, allowCleanView());
        dialog
                .setTitle("Camera Pro")
                .setView(options.scroll)
                .setPositiveButton("OK", (d, w) -> {
                    options.save(allowCleanView());
                    gyroGain = gyroGainFor(slider.getProgress());
                    prefs.edit().putFloat(PREF_GYRO_GAIN, gyroGain).apply();
                    updateGyroGear();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        int code = event.getKeyCode();
        if (code == KeyEvent.KEYCODE_HEADSETHOOK
                && event.getAction() == KeyEvent.ACTION_DOWN
                && event.getRepeatCount() == 0
                && voiceContextEligible()) {
            if (voiceCommands != null) voiceCommands.toggle();
            return true;
        }
        if (code != KeyEvent.KEYCODE_VOLUME_UP && code != KeyEvent.KEYCODE_VOLUME_DOWN)
            return super.dispatchKeyEvent(event);
        boolean video = code == KeyEvent.KEYCODE_VOLUME_DOWN && volumeRecordEnabled;
        boolean stopping = video && clip != null && !saving;
        long down = event.getDownTime();
        boolean focused = (volumeShutterEnabled || video) && !event.isCanceled() && cameraMode
                && resumed && hasWindowFocus() && !editing && !sleeping && displayed != null
                && cameraBar.isShown() && !standby.isShown() && !controls.isShown()
                && !galleryOverlay.isOpen();
        boolean ready = focused && (stopping
                ? VolumeShutter.readyToStop(session, clip.route, displayed.route, recordingKeyBarrier, down)
                : (!video || down > recordingKeyBarrier) && !captureToast.isShown()
                    && screen.acceptsContact(down) && VolumeShutter.ready(session, cameraRoute, down, now()));
        VolumeShutter.Result result = volumeKeys.key(code, event.getAction(), down,
                event.getRepeatCount(), ready);
        if (result == VolumeShutter.Result.TAKE) {
            if (stopping) finishClip(true);
            else if (video) toggleClip();
            else cameraAction("take");
        }
        return result != VolumeShutter.Result.PASS || super.dispatchKeyEvent(event);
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
            if (!v.isShown() || (started != null && !started.equals(gyroGeneration))) return;
            if ("record".equals(action) && copying && clip != null) {
                clip.cancelCopy();
                copying = false;
                updateRecorder();
            } else if ("record".equals(action)) toggleClip();
            else cameraAction(action);
        });
    }

    private boolean recordable(long route) {
        return cameraMode && hasWindowFocus() && !editing && !sleeping && canTouch()
                && cameraBar.isShown() && !controls.isShown() && !galleryOverlay.isOpen()
                && ClipPolicy.matches(session, route, displayed.route,
                    displayed.image.getWidth(), displayed.image.getHeight(), now());
    }

    private void offerRecovery() {
        if (saving || !draftPending) return;
        new AlertDialog.Builder(this)
                .setTitle("Interrupted recording")
                .setMessage("Save the complete frames in Movies/iFruit? The end may be missing. "
                        + "Choose Later to keep the recording private on this device.")
                .setPositiveButton("Save clip", (d, w) -> recoverClip(CameraClip.Recovery.SAVE))
                .setNeutralButton("Later", null)
                .setNegativeButton("Discard", (d, w) -> new AlertDialog.Builder(this)
                        .setTitle("Discard interrupted recording?")
                        .setMessage("This permanently removes the unfinished recording. Saved clips stay in Movies.")
                        .setNegativeButton("Keep", null)
                        .setPositiveButton("Discard", (dialog, which) -> recoverClip(CameraClip.Recovery.DISCARD)).show())
                .show();
    }

    private void toggleClip() {
        if (saving || checkingDraft) return;
        if (draftPending) {
            offerRecovery();
            return;
        }
        if (clip != null) {
            finishClip(true);
            return;
        }
        MjpegStream.Reader source = displayed == null ? null : displayed.owner.recordingSource();
        if (source == null || !recordable(displayed.route)) {
            if (displayed != null && displayed.owner.isAvcActive() && recordable(displayed.route)) {
                displayed.owner.setCameraMode(true);
                Toast.makeText(this, "Switching to camera recorder\u2026 tap again",
                        Toast.LENGTH_SHORT).show();
                return;
            }
            Toast.makeText(this, "Waiting for a verified camera frame \u00b7 check the game plugin",
                    Toast.LENGTH_LONG).show();
            return;
        }
        preparing = true;
        clip = new CameraClip(this, displayed.route, () -> {
            // Both callbacks come from the same worker in order. A stop can
            // arrive on the UI thread while the codec is still starting.
            if (saving || isDestroyed()) return;
            preparing = false;
            updateRecorder();
            record.announceForAccessibility("Recording video");
        }, this::recordingFinished);
        if (prefs.getBoolean("source_copy", false)) {
            notifiedCopyLimit = notifiedWindow = false;
            clip.requestCopy(session.client, source.viewer, prefs.getBoolean("long_copy", false), () -> {
                if (isDestroyed()) return;
                copying = true;
                notifiedRetry = false;
                main.postDelayed(clipTick, 250);
                updateRecorder();
                record.announceForAccessibility("Original saved. Getting PC copy. Tap to skip.");
            });
        }
        recordingAt = now();
        recordingKeyBarrier = SystemClock.uptimeMillis();
        clip.begin(displayed.image, source);
        feedback(HapticFeedbackConstants.VIRTUAL_KEY);
        updateRecorder();
        main.postDelayed(clipTick, 250);
    }

    private void recoverClip(CameraClip.Recovery action) {
        if (saving || !draftPending) return;
        saving = true;
        updateRecorder();
        CameraClip.recover(this, action, this::recordingFinished);
    }

    private void recordingFinished(CameraClip.Outcome outcome, boolean pending) {
        // A queued Stop must not start another recording after completion.
        recordingKeyBarrier = SystemClock.uptimeMillis();
        clip = null;
        copying = false;
        draftPending = pending;
        preparing = saving = false;
        MjpegStream activeStream = stream;
        if (activeStream != null) activeStream.setCameraMode(cameraMode);
        main.removeCallbacks(clipTick);
        if (!isDestroyed()) updateRecorder();
        showRecordingResult(outcome);
    }

    private void showDraftNotice() {
        // A fast retry can fail before the previous dialog has returned focus.
        if (draftNotice == null || !resumed || !hasWindowFocus() || isFinishing() || isDestroyed()) return;
        CameraClip.Outcome notice = draftNotice;
        draftNotice = null;
        if (!draftPending || saving) return;
        if (notice == CameraClip.Outcome.CHANGED) {
            new AlertDialog.Builder(this)
                    .setTitle("Recording changed")
                    .setMessage("The original video may have moved or been renamed. "
                            + "Save the draft as a new video in Movies/iFruit? "
                            + "Existing files will stay untouched.")
                    .setNegativeButton("Later", null)
                    .setPositiveButton("Save new copy", (d, w) -> recoverClip(CameraClip.Recovery.NEW_COPY))
                    .show();
            return;
        }
        new AlertDialog.Builder(this)
                .setTitle("Couldn’t save clip")
                .setMessage("Android blocked access to Movies. Your draft is still on this device. "
                        + "Try again now, or choose Later and tap Recover when you’re ready.")
                .setNegativeButton("Later", null)
                .setPositiveButton("Try again", (d, w) -> recoverClip(CameraClip.Recovery.SAVE))
                .show();
    }

    private void showRecordingResult(CameraClip.Outcome outcome) {
        boolean partial = outcome == CameraClip.Outcome.PARTIAL;
        boolean needsAction = outcome == CameraClip.Outcome.BLOCKED_DRAFT || outcome == CameraClip.Outcome.CHANGED;
        draftNotice = needsAction && resumed && !isFinishing() && !isDestroyed() ? outcome : null;
        if (draftNotice != null) {
            showDraftNotice();
        } else if ((partial || outcome == CameraClip.Outcome.NO_SPACE) && resumed && !isFinishing()
                && !isDestroyed() && hasWindowFocus() && cameraMode && cameraBar.isShown()) {
            String message = partial
                    ? "Saved the clip so far in Movies/iFruit. Storage is low."
                    : "No new clip was saved.";
            AlertDialog.Builder dialog = new AlertDialog.Builder(this)
                    .setTitle(partial ? "Recording stopped" : "Storage low")
                    .setMessage(message + " Free up space, then tap Record to start a new clip.")
                    .setPositiveButton("OK", null);
            if (partial) dialog.setNeutralButton("Last clip", (d, w) -> reviewClip());
            dialog.show();
        } else {
            Toast.makeText(getApplicationContext(), outcome.message, Toast.LENGTH_LONG).show();
        }
    }

    private final Runnable clipTick = new Runnable() {
        @Override public void run() {
            if (clip == null || isDestroyed()) return;
            if (saving) {
                if (copying) {
                    updateCopyStatus();
                    main.postDelayed(this, 250);
                }
                return;
            }
            if (!recordable(clip.route)) { finishClip(); return; }
            int window = clip.copyWindow();
            if (window != 0 && !notifiedWindow) {
                notifiedWindow = true;
                String label = window > 0 ? "PC copy available for up to " + window + " seconds"
                        : "Recording on phone only · check secure pairing and PC relay";
                copyStatus.announceForAccessibility(label);
            }
            if (!notifiedCopyLimit && SourceCopy.pastLimit(window, now() - recordingAt)) {
                notifiedCopyLimit = true;
                copyStatus.announceForAccessibility("PC copy limit reached. Still recording on phone.");
            }
            updateRecorder();
            main.postDelayed(this, 250);
        }
    };

    private void finishClip() { finishClip(false); }

    private void finishClip(boolean manual) {
        if (clip == null || saving) return;
        saving = true;
        main.removeCallbacks(clipTick);
        if (manual) clip.manualStop(now() - recordingAt);
        else clip.stop();
        updateRecorder();
        if (!preparing) record.announceForAccessibility("Recording stopped");
    }

    private void updateCopyStatus() {
        SourceCopy.Progress progress = clip == null ? null : clip.copyProgress();
        if (progress == null || (saving && !copying)) {
            copyStatus.setVisibility(View.GONE);
            return;
        }
        String text = copying ? "Original saved\n" + progress.label()
                : SourceCopy.recordingLabel(clip.copyWindow(), now() - recordingAt);
        if (!text.contentEquals(copyStatus.getText())) copyStatus.setText(text);
        copyStatus.setVisibility(View.VISIBLE);
        // Do not read out the changing counter four times per second.
        if (copying && !notifiedRetry && progress.retrying() && copyStatus.isShown()) {
            notifiedRetry = true;
            copyStatus.announceForAccessibility("Original saved. Reconnecting to PC.");
        }
    }

    private void updateRecorder() {
        if (clip != null || preparing || saving) cameraTools.restore();
        updateCopyStatus();
        boolean active = clip != null && !preparing && !saving;
        long seconds = (now() - recordingAt) / 1000;
        String label = copying ? "Skip copy" : saving ? "Saving…" : preparing ? "Starting…" : active
                ? String.format(Locale.US, "■ Stop %02d:%02d", seconds / 60, seconds % 60)
                : draftPending ? "Recover" : "● Record";
        if (!label.contentEquals(record.getText())) {
            record.setText(label);
            record.setContentDescription(copying ? "Original saved, skip PC copy" : saving ? "Saving video"
                    : preparing ? "Starting video, tap to stop" : active
                    ? "Stop recording, " + seconds + " seconds"
                    : draftPending ? "Recover interrupted recording" : "Record silent game video");
        }
        record.setActivated(active);
        cameraBar.recording(active ? String.format(Locale.US, "%02d:%02d", seconds / 60, seconds % 60) : "",
                active || preparing || saving, saving || preparing || draftPending);
        record.setEnabled((!saving || copying) && !checkingDraft);
        recoverDraft.setVisibility(draftPending ? View.VISIBLE : View.GONE);
        recoverDraft.setEnabled(!saving);
        review.setEnabled(!saving && clip == null && prefs.contains("last_clip"));
        review.setAlpha(review.isEnabled() ? 1f : .5f);
    }

    private void reviewClip() {
        String last = prefs.getString("last_clip", null);
        if (saving || clip != null || last == null) return;
        String details = prefs.getString("last_clip_details", null);
        String phone = prefs.getString("last_clip_phone", null);
        long gap = prefs.getLong(ClipStore.LAST_GAP, -1);
        long phoneGap = prefs.getLong(ClipStore.ORIGINAL_GAP, -1);
        if (phone == null || phone.equals(last)) {
            playClip("Last clip", last, details, gap);
            return;
        }

        // Keep the comparison open underneath playback so a missing file
        // never prevents the user from trying the other version.
        String original = prefs.getString("last_clip_phone_details", null);
        View versions = getLayoutInflater().inflate(R.layout.clip_versions, null);
        ((TextView) versions.findViewById(R.id.phoneTiming)).setText(original);
        ((TextView) versions.findViewById(R.id.copyTiming)).setText(details);
        versions.findViewById(R.id.playPhone).setOnClickListener(v ->
                playClip("Phone recording", phone, original, phoneGap));
        versions.findViewById(R.id.playCopy).setOnClickListener(v ->
                playClip("PC copy", last, details, gap));
        ClipComparison.bind(versions, prefs, phoneGap,
                at -> playClip("Phone recording", phone, original, phoneGap, at),
                at -> playClip("PC copy", last, details, gap, at));
        new AlertDialog.Builder(this).setTitle("Compare recordings")
                .setView(versions).setNegativeButton("Done", null).show();
    }

    private void playClip(String title, String uri, String details, long gapMs) {
        playClip(title, uri, details, gapMs, -1);
    }

    private void playClip(String title, String uri, String details, long gapMs, long matchMs) {
        if (playback != null) playback.dismiss();
        ClipPlayer next = new ClipPlayer(this, title, details, gapMs);
        playback = next;
        next.show(uri, matchMs, () -> {
            if (playback == next) playback = null;
        });
    }

    private void applyCameraMode(boolean on) {
        long route = on ? session.status.inputRoute() : 0L;
        if (cameraMode == on && cameraRoute == route) return;
        if (cameraMode) stopGyro();
        finishClip();
        cameraRoute = route;
        cameraMode = on;
        MjpegStream activeStream = stream;
        if (activeStream != null) activeStream.setCameraMode(on || clip != null);
        camTouching = camPinching = false;
        if (cameraBar == null) return;
        cameraTools.route(on);
        cameraBar.setVisibility(on ? View.VISIBLE : View.GONE);
        if (on) {
            handle.setVisibility(View.GONE);
            cancelGesture();
            stopWeaponSensors();
            startGyro();
        } else {
            hideToast();
            if (liveScreen()) handle.setVisibility(View.VISIBLE);
            updateWeaponSensors();
        }
    }

    private void showCaptureToast() {
        if (captureToast == null) return;
        cameraTools.restore();
        main.removeCallbacks(hideCaptureToast);
        captureToast.setVisibility(View.VISIBLE);
        main.postDelayed(hideCaptureToast, 5000);
    }

    private void hideToast() {
        main.removeCallbacks(hideCaptureToast);
        if (captureToast != null) captureToast.setVisibility(View.GONE);
    }

    private CompanionClient activeOrSavedClient() {
        if (session != null) return session.client;
        if (!Config.configured(this)) return null;
        return new CompanionClient(Config.host(this), Config.token(this),
                Config.pin(this), Config.legacyQuery(this));
    }

    private void openGallery() {
        CompanionClient client = activeOrSavedClient();
        if (client == null) {
            showSetup();
            return;
        }
        closeControls();
        finishClip();
        galleryOverlay.open(client);
    }

    private void quickMessages() {
        if (!Config.configured(this)) {
            showSetup();
            return;
        }
        feedback(HapticFeedbackConstants.VIRTUAL_KEY);
        CompanionClient client = activeOrSavedClient();
        commands.execute(() -> {
            try {
                if (client != null) client.quickMessages();
            } catch (Exception ignored) {}
        });
        if (sleeping || session == null) {
            if (session != null) endSession(false);
            beginViewing();
        }
    }

    private void confirmRemoval(boolean allDevices) {
        if (unpairing || !Config.configured(this)) return;
        // Always identify the saved PC, even when a new QR is awaiting review.
        CompanionClient saved = activeOrSavedClient();
        if (saved == null) return;
        new AlertDialog.Builder(this)
                .setTitle(allDevices ? "Unpair all devices?" : "Forget this PC?")
                .setMessage(saved.base + "\n\n" + (allDevices
                        ? "This changes the pairing on the PC and disconnects every device. The game must be running."
                        : "Remove this pairing from this phone only. Other devices will keep their access."))
                .setPositiveButton(allDevices ? "Unpair" : "Forget", (dialog, which) -> {
                    if (!samePairing(saved) || unpairing) return;
                    pairingAttempt++;
                    if (!allDevices) {
                        forgetPairing("Forgot this PC on this phone only.");
                        return;
                    }
                    unpairing = true;
                    setupBusy(true);
                    setupMessage("Waiting for the PC to confirm…");
                    commands.execute(() -> {
                        boolean confirmed;
                        try {
                            confirmed = saved.unpair();
                        } catch (Exception unavailable) {
                            confirmed = false;
                        }
                        final boolean rotated = confirmed;
                        runOnUiThread(() -> {
                            unpairing = false;
                            if (isDestroyed() || !samePairing(saved)) return;
                            setupBusy(false);
                            if (rotated) {
                                forgetPairing("All devices unpaired. Pair again to reconnect.");
                            } else {
                                setupMessage("Could not confirm unpairing. Other devices may still have access. "
                                        + "Check the game and network, then try again or unpair from the PC.");
                            }
                        });
                    });
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private boolean samePairing(CompanionClient saved) {
        return saved.base.equals(Config.host(this)) && saved.token.equals(Config.token(this))
                && saved.pin.equals(Config.pin(this));
    }

    private void setupMessage(String text) {
        setupMsg.setText(text);
        setupMsg.setVisibility(View.VISIBLE);
        setupMsg.post(() -> setupMsg.requestRectangleOnScreen(
                new android.graphics.Rect(0, 0, setupMsg.getWidth(), setupMsg.getHeight()), true));
    }

    private void forgetPairing(String message) {
        stopService(new Intent(this, HandsetService.class));
        ShareService.clearReport();
        Config.clearCredentials(this);
        endSession(false);
        showSetup();
        setupMessage(message);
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

    private void updateWeaponSensors() {
        PhoneSession current = session;
        CompanionClient.Status s = current == null ? null : current.status;
        boolean want = phoneWeaponPref && resumed && !editing && hasWindowFocus() && !cameraMode
                && wsOpen && s != null && s.phoneWeapon && s.phoneVisible && !s.stowing;
        if (!want) {
            stopWeaponSensors();
            return;
        }
        weaponRoute = s.inputRoute();
        if (weaponListening) return;
        if (sensors == null) sensors = getSystemService(SensorManager.class);
        if (sensors == null) return;
        if (rotationSensor == null) {
            rotationSensor = sensors.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR);
            if (rotationSensor == null) rotationSensor = sensors.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR);
        }
        if (gyroSensor == null) gyroSensor = sensors.getDefaultSensor(Sensor.TYPE_GYROSCOPE);
        if (linearAccelSensor == null) linearAccelSensor = sensors.getDefaultSensor(Sensor.TYPE_LINEAR_ACCELERATION);
        if (rotationSensor == null && gyroSensor == null) return;
        weaponSensor.reset(now());
        boolean any = false;
        if (rotationSensor != null)
            any |= sensors.registerListener(weaponListener, rotationSensor, SensorManager.SENSOR_DELAY_GAME, 0);
        if (gyroSensor != null)
            any |= sensors.registerListener(weaponListener, gyroSensor, SensorManager.SENSOR_DELAY_GAME, 0);
        if (linearAccelSensor != null)
            any |= sensors.registerListener(weaponListener, linearAccelSensor, SensorManager.SENSOR_DELAY_GAME, 0);
        weaponListening = any;
    }

    private void stopWeaponSensors() {
        if (weaponListening && sensors != null) {
            sensors.unregisterListener(weaponListener);
        }
        weaponListening = false;
        weaponRoute = 0L;
    }

    private void sendWeaponMotion(PhoneWeaponSensor.Sample sample) {
        if (!wsOpen) return;
        long route = weaponRoute;
        String json = sample.toJson(route);
        lookExecutor.execute(() -> {
            WsClient ws = wsClient;
            if (ws != null && weaponListening) ws.sendPhoneMotion(json);
        });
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
        if ("take".equals(action)) {
            HapticPlayer.get(this).play(HapticPattern.Cue.SHUTTER_CLICK);
            showCaptureToast();
        } else feedback(HapticFeedbackConstants.CLOCK_TICK);
        if (action.startsWith("zoom_") || "selfie".equals(action)) screen.photo.lens();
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
                || !session.acceptsEdit(event.getDownTime()) || controlsOpen()) {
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
            if (!canTouch() || controlsOpen()) {
                cancelGesture();
                return true;
            }
            onCameraTouch(event);
            return true;
        }
        if (!canTouch() || controlsOpen() || now() < navigatingUntil) {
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
        if (cameraTools.restoreTap(event)) {
            if (action == MotionEvent.ACTION_UP) camTouching = camPinching = false;
            return;
        }
        if (action == MotionEvent.ACTION_DOWN) {
            adjustingExposure = screen.photo.slider(event.getX(), event.getY());
            meterTap = !adjustingExposure;
        }
        if (adjustingExposure) {
            if (action == MotionEvent.ACTION_MOVE) screen.photo.slide(event.getY());
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) adjustingExposure = false;
            return;
        }
        switch (action) {
            case MotionEvent.ACTION_DOWN:
                camTouching = true;
                camPinching = false;
                camLastX = event.getX();
                camLastY = event.getY();
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                meterTap = false;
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
                    if (meterTap && Math.hypot(x-camLastX, y-camLastY) < 8*density) return;
                    meterTap = false;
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
                if (camTouching && meterTap) screen.meter(event.getX(), event.getY());
                camTouching = camPinching = false;
                break;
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
                        rawTouchFeedback();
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
                    rawTouchFeedback();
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
                if (lift == TouchController.RawLift.TAP && held == 0 && openCatalogSearch(x, y)) return;
                sendRawTouch(x, y, false, lift == TouchController.RawLift.CANCEL, held);
                scheduleQuickPoll();
                break;
            case MotionEvent.ACTION_CANCEL:
                releaseRaw();
                break;
        }
    }

    /** Sends the touch down at (x, y): the phone sees a press starting there. */
    private boolean insideSearch(CompanionClient.CatalogBox box, float x, float y) {
        return box.contains(screen.screenX(x, y) / GridDetector.STREAM_W,
                screen.screenY(x, y) / GridDetector.STREAM_H);
    }

    private void closeCatalogSearch() {
        if (catalogPage != null) closeControls();
    }

    private boolean catalogReady(CompanionClient.Status page) {
        return page != null && wsClient != null && wsOpen && wsClient.currentStatus(page)
                && canTouch() && session.canSearch(page.routeId, now());
    }

    private boolean openCatalogSearch(float x, float y) {
        CompanionClient.Status page = session.status;
        if (page.catalogSearch == null || rawRoute != page.routeId || !catalogReady(page)
                || !insideSearch(page.catalogSearch, rawStartX, rawStartY)
                || !insideSearch(page.catalogSearch, x, y)) return false;
        // Keep the activity window focused so a text can chime above the keyboard.
        sendRawTouch(x, y, false, true);
        catalogPage = page;
        findViewById(R.id.regularPanel).setVisibility(View.GONE);
        findViewById(R.id.catalogPanel).setVisibility(View.VISIBLE);
        openControls();
        return true;
    }

    private void applyCatalogSearch(boolean clear) {
        CompanionClient.Status page = catalogPage;
        if (!hasWindowFocus() || !catalogText.isShown() || !catalogReady(page)) return;
        String query = clear ? "" : catalogText.getText().toString();
        if (!clear && (query.trim().isEmpty() || !PhoneSession.validSearch(query))) {
            catalogText.setError("Use 1–20 characters (A–Z, 0–9, space or hyphen)");
            return;
        }
        PhoneSession current = session;
        WsClient ws = wsClient;
        closeControls();
        long at = now();
        commands.execute(() -> {
            if (!ws.sendSearch(page, query, () -> ws == wsClient && current.canSearch(page.routeId, now())
                    && now() - at < 250)) {
                main.post(() -> {
                    if (session == current) Toast.makeText(this,
                            "Check the current filter before trying again", Toast.LENGTH_SHORT).show();
                });
            }
        });
    }

    private void rawTouchFeedback() {
        // The picture reacts immediately. Receipt-capable menus tick on the
        // accepted action, so a blank row or cancelled gesture stays quiet.
        if (!(session.status.confirmTouch && wsOpen && wsClient != null))
            feedback(HapticFeedbackConstants.CLOCK_TICK);
    }

    private void beginRawTouch(float x, float y) {
        rawDown = true;
        rawEdge = false;
        rawX = x;
        rawY = y;
        overlay.showTap(x, y);
        rawTouchFeedback();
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
        if (hapticsEnabled) HapticPlayer.feedback(screen, effect);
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
