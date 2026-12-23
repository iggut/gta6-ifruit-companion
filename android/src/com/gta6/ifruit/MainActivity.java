package com.gta6.ifruit;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Bitmap;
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
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** An immersive viewer. Only the active session may publish frames or receive touches. */
public final class MainActivity extends Activity implements MjpegStream.Listener, TouchController.Callbacks {
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService polls = Executors.newSingleThreadExecutor();
    // Wake, gestures, and stow share ordering. The next session waits for the previous lock.
    private final ExecutorService commands = Executors.newSingleThreadExecutor();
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
    private int fps;
    private long openedAt, navigatingUntil;
    private TouchController touch;
    private VelocityTracker velocity;
    private float density, firstX, firstY, secondX, secondY, handleY;
    private boolean edgeBack, multiTouch;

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
        connect.setOnClickListener(v -> pair());
        pin.setOnEditorActionListener((v, action, ev) -> {
            if (connect.isEnabled()) pair();
            return true;
        });
        sizePanels();
        if (saved == null) applyExtras(getIntent());
        if (!Config.configured(this)) showSetup();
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
        if (intent == null || !intent.hasExtra("host")) return false;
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
        pairingAttempt++;
        connect.setEnabled(true);
        endSession(true);
        super.onPause();
    }

    @Override protected void onDestroy() {
        main.removeCallbacksAndMessages(null);
        polls.shutdownNow();
        // Do not interrupt a pending stow when the activity is finishing.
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
        main.removeCallbacks(pollRunnable);
        main.removeCallbacks(watchdog);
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

    // There is at most one poll in flight. Queued status replies belong to their original session.
    private void poll() {
        PhoneSession current = session;
        if (current == null) return;
        boolean wasLive = current.lastFrame != 0;
        polls.execute(() -> {
            try {
                CompanionClient.Status s = current.poll();
                main.post(() -> {
                    if (session != current) return;
                    current.status = s;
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
                        else if (s.batchInput && !s.gameHooked) showStandby("Waiting for the game…");
                        else showStandby(now() - openedAt > 3500 ? "Tap to reconnect" : "Waking up…");
                    }
                    updateStats();
                    main.postDelayed(pollRunnable, current.lastFrame == 0 ? 500 : 1100);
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
        if (next.owner != stream || session == null) {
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
            handle.setVisibility(View.VISIBLE);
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
        if (session.status != null && session.status.thirdPersonPhone) info += "  ·  3P";
        stats.setText(info);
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
        main.removeCallbacks(longPress);
        if (touch != null) touch.onCancel();
        if (velocity != null) velocity.recycle();
        velocity = null;
        edgeBack = multiTouch = false;
    }

    private boolean onStreamTouch(MotionEvent event) {
        int action = event.getActionMasked();
        float x = event.getX(), y = event.getY();
        if (!canTouch() || controls.getVisibility() == View.VISIBLE || now() < navigatingUntil) {
            cancelGesture();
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
