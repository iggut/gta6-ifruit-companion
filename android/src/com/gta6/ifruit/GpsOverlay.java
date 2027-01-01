package com.gta6.ifruit;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.app.AlertDialog;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Canvas;
import android.graphics.DashPathEffect;
import android.graphics.Outline;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.HapticFeedbackConstants;
import android.view.LayoutInflater;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.view.animation.PathInterpolator;
import android.widget.ArrayAdapter;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.concurrent.Executor;

/**
 * Integrated, animated iFruit GPS overlay for both Standby and live iFruit screens.
 * Morphs cleanly from the compact nav pill without interfering with in-game phone touch.
 * Teleporting is strictly opt-in (Settings toggle, OFF by default) behind a confirmation popup.
 */
final class GpsOverlay {
    private static final String PREF_TELEPORT = "gps_teleport";
    private static final long MORPH_MS = 280L;
    private static final long LONG_PRESS_MS = 450L;
    private static final PathInterpolator MORPH_EASE = new PathInterpolator(0.22f, 1f, 0.36f, 1f);

    private final View root, link, standbyPill, livePill, sheet, recenterBtn;
    private final TextView standbyPillText, livePillText, instruction, worldLabel;
    private final PhoneScreen phoneScreen;
    private final Executor sender;
    private final Context context;
    private final SharedPreferences prefs;
    private final GpsBackground background;
    private final GpsTiles tiles;
    private final GpsIcons icons;
    private final Runnable expire = this::lost;
    private final Runnable staleDirections = () -> showDirections(null);
    private final float density;
    private final RectF frameTmp = new RectF();
    private final Rect sourceRect = new Rect();
    private final Rect targetRect = new Rect();
    private final Rect morphRect = new Rect();
    private float morphCorner;
    private ValueAnimator morphAnim;
    private boolean open, closing, liveMode, controlsOpen, reverseSharing;
    private boolean hasInteractiveGps;
    private View lastSourcePill;
    private AlertDialog alert;
    private Runnable refreshResults;
    private MapView map;
    private GpsRoads roads;
    private final GpsPlan.PinTracker pinTracker = new GpsPlan.PinTracker();
    private boolean pinResetPending;
    private volatile WsClient active;
    private WsClient sessionSocket;
    private Handset.Drive reading;
    private boolean miles;
    private GpsVoice voice;
    private String lastTpState = "";
    private int savedStandbyA11y = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO;
    private int savedStreamA11y = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO;
    private final View standbyRoot;

    GpsOverlay(View root, View link, PhoneScreen phoneScreen, View standbyRoot, Executor sender) {
        this.root = root;
        this.link = link;
        this.phoneScreen = phoneScreen;
        this.standbyRoot = standbyRoot;
        this.sender = sender;
        this.context = root.getContext();
        this.prefs = context.getSharedPreferences("ifruit", Context.MODE_PRIVATE);
        this.density = context.getResources().getDisplayMetrics().density;

        standbyPill = root.findViewById(R.id.standbyNavPill);
        standbyPillText = root.findViewById(R.id.standbyNavText);
        livePill = root.findViewById(R.id.liveNavPill);
        livePillText = root.findViewById(R.id.liveNavText);
        sheet = root.findViewById(R.id.gpsSheet);
        instruction = sheet.findViewById(R.id.gpsInstruction);
        worldLabel = sheet.findViewById(R.id.gpsWorld);
        recenterBtn = sheet.findViewById(R.id.gpsRecenter);

        background = new GpsBackground(link, () -> { if (map != null) map.fitMap(); },
                (c, scale) -> { if (map != null) map.drawAlignment(c, scale); });
        tiles = new GpsTiles(() -> { if (map != null) map.invalidate(); });
        icons = new GpsIcons(() -> {
            if (map != null) map.invalidate();
            if (refreshResults != null) refreshResults.run();
        });

        sheet.setOutlineProvider(new ViewOutlineProvider() {
            @Override public void getOutline(View view, Outline outline) {
                if (morphRect.isEmpty()) {
                    outline.setRect(0, 0, view.getWidth(), view.getHeight());
                } else {
                    outline.setRoundRect(morphRect, morphCorner);
                }
            }
        });
        sheet.setClipToOutline(true);

        link.setOnClickListener(v -> openFrom(v));
        if (standbyPill != null) standbyPill.setOnClickListener(v -> openFrom(v));
        if (livePill != null) livePill.setOnClickListener(v -> openFrom(v));

        sheet.findViewById(R.id.gpsDone).setOnClickListener(v -> closeAnimated());
        sheet.findViewById(R.id.gpsMap).setOnClickListener(v -> background.show());
        sheet.findViewById(R.id.gpsOut).setOnClickListener(v -> { if (map != null) map.zoom(2f); });
        sheet.findViewById(R.id.gpsIn).setOnClickListener(v -> { if (map != null) map.zoom(0.5f); });
        sheet.findViewById(R.id.gpsPlaces).setOnClickListener(v -> places());
        sheet.findViewById(R.id.gpsClear).setOnClickListener(v -> {
            if (map != null && map.fresh() && map.pin) confirm(map.plan.clear(PhoneSound.nowMs()), "");
        });
        recenterBtn.setOnClickListener(v -> { if (map != null) map.recenter(); });
        ((CheckBox) sheet.findViewById(R.id.gpsVoice)).setOnCheckedChangeListener((v, on) -> voice(on));

        phoneScreen.setOnFrameRectChanged(this::updatePillVisibility);
    }

    boolean isOpen() { return open; }

    void pair(CompanionClient connection) {
        background.pair(connection);
        tiles.pair(connection);
        icons.pair(connection);
    }

    void setUiState(boolean controlsOpen, boolean reverseSharing) {
        this.controlsOpen = controlsOpen;
        this.reverseSharing = reverseSharing;
        updatePillVisibility();
        if (reverseSharing && open) closeImmediate();
    }

    void handoffSocket(WsClient next) {
        if (next == null) return;
        sessionSocket = next;
        if (open) active = next;
    }

    void status(WsClient socket, CompanionClient.Status status) {
        if (!status.interactiveGps || status.stowing || status.camera
                || status.callHandoff || status.promptPresent || status.gameCall != null
                || (status.notice != null && status.notice.call) || reverseSharing) {
            stop();
            return;
        }
        if (sessionSocket != socket) {
            if (roads == null) roads = new GpsRoads();
            sessionSocket = socket;
            if (open) active = socket;
        }
        hasInteractiveGps = true;
        liveMode = status.phoneVisible && !status.landscape
                && !status.managedApp && !status.textInput && !status.keyCapture;
        miles = prefs.getBoolean("drive_miles", false);
        updatePillVisibility();

        long left = status.driveDeadline() - android.os.SystemClock.elapsedRealtime();
        link.removeCallbacks(staleDirections);
        showDirections(left > 0 ? status.drive : null);
        if (left > 0) link.postDelayed(staleDirections, left);
    }

    void stop() {
        hasInteractiveGps = false;
        sessionSocket = null;
        roads = null;
        updatePillVisibility();
        closeImmediate();
        reading = null;
        link.removeCallbacks(staleDirections);
    }

    void shutdown() {
        stop();
        tiles.shutdown();
        icons.shutdown();
    }

    void updatePillVisibility() {
        boolean showStandby = hasInteractiveGps && !liveMode && !reverseSharing;
        link.setVisibility(showStandby ? View.VISIBLE : View.GONE);
        if (standbyPill != null) standbyPill.setVisibility(showStandby ? View.VISIBLE : View.GONE);
        if (livePill != null) {
            boolean standbyGone = standbyRoot == null || standbyRoot.getVisibility() != View.VISIBLE;
            phoneScreen.frameRect(frameTmp);
            boolean frameReady = !frameTmp.isEmpty() && frameTmp.width() >= 80 * density;
            boolean showLive = hasInteractiveGps && liveMode && standbyGone
                    && frameReady && !controlsOpen && !reverseSharing && !open;
            livePill.setVisibility(showLive ? View.VISIBLE : View.GONE);
            if (showLive) positionLivePill();
        }
    }

    void positionLivePill() {
        if (livePill == null || livePill.getVisibility() != View.VISIBLE) return;
        phoneScreen.frameRect(frameTmp);
        if (frameTmp.isEmpty() || frameTmp.width() < 80 * density) {
            livePill.setVisibility(View.GONE);
            return;
        }
        float maxW = Math.min(frameTmp.width() * 0.36f, 136f * density);
        int pillH = Math.round(Math.max(26f * density, Math.min(32f * density, frameTmp.height() * 0.046f)));
        ViewGroup.LayoutParams lp = livePill.getLayoutParams();
        if (lp instanceof FrameLayout.LayoutParams) {
            FrameLayout.LayoutParams flp = (FrameLayout.LayoutParams) lp;
            flp.width = ViewGroup.LayoutParams.WRAP_CONTENT;
            flp.height = pillH;
            livePill.setLayoutParams(flp);
        }
        livePill.setMinimumWidth(Math.round(58f * density));
        livePill.measure(
                View.MeasureSpec.makeMeasureSpec(Math.round(maxW), View.MeasureSpec.AT_MOST),
                View.MeasureSpec.makeMeasureSpec(pillH, View.MeasureSpec.EXACTLY));
        int w = Math.min(livePill.getMeasuredWidth(), Math.round(maxW));
        float cx = phoneScreen.getLeft() + frameTmp.centerX();
        float cy = phoneScreen.getTop() + frameTmp.top + frameTmp.height() * 0.056f;
        livePill.setX(cx - w / 2f);
        livePill.setY(Math.max(0f, cy - pillH / 2f));
    }

    private void updatePillLabels(Handset.Drive current) {
        String standbyText = "Navigation";
        String liveText = "GPS";
        if (current != null) {
            Handset.Drive.Display d = new Handset.Drive.Display(current, miles);
            if (d.symbol != Handset.Drive.Display.Symbol.PIN && d.heading != null && !d.heading.isEmpty()) {
                standbyText = d.heading + (d.distance.isEmpty() ? "" : " · " + d.distance);
                liveText = d.distance.isEmpty() ? "Nav" : d.distance;
            }
        } else if (map != null && map.fresh() && map.pin) {
            standbyText = "Route active";
            liveText = "Nav";
        }
        if (standbyPillText != null && !standbyText.contentEquals(standbyPillText.getText())) {
            standbyPillText.setText(standbyText);
        }
        if (livePillText != null && !liveText.contentEquals(livePillText.getText())) {
            livePillText.setText(liveText);
            if (livePill != null && livePill.getVisibility() == View.VISIBLE) positionLivePill();
        }
    }

    private final Runnable poll = new Runnable() {
        public void run() {
            WsClient owner = active;
            if (!open || owner == null || !owner.isOpen() || map == null) return;
            String request = roads.request(map.world, map.fresh() && !background.hasImage() && !tiles.hasTiles());
            sender.execute(() -> {
                if (owner == active) owner.sendText(request);
            });
            link.postDelayed(this, 500);
        }
    };

    private void captureRect(View view, Rect out) {
        if (view == null || view.getWidth() == 0 || view.getHeight() == 0 || view.getVisibility() != View.VISIBLE) {
            out.set(root.getWidth() / 2 - 40, root.getHeight() / 2 - 20,
                    root.getWidth() / 2 + 40, root.getHeight() / 2 + 20);
            return;
        }
        int[] rLoc = new int[2];
        int[] vLoc = new int[2];
        root.getLocationOnScreen(rLoc);
        view.getLocationOnScreen(vLoc);
        int left = vLoc[0] - rLoc[0];
        int top = vLoc[1] - rLoc[1];
        out.set(left, top, left + view.getWidth(), top + view.getHeight());
    }

    private void computeTargetRect(Rect out) {
        int rw = Math.max(1, root.getWidth());
        int rh = Math.max(1, root.getHeight());
        out.set(0, 0, rw, rh);
    }

    private void openFrom(View sourcePill) {
        if (sessionSocket == null || !sessionSocket.isOpen() || open) return;
        if (roads == null) roads = new GpsRoads();
        active = sessionSocket;
        lastSourcePill = sourcePill;
        miles = prefs.getBoolean("drive_miles", false);
        open = true;
        closing = false;

        FrameLayout canvasHost = sheet.findViewById(R.id.gpsCanvas);
        if (map != null) canvasHost.removeView(map);
        map = new MapView(context);
        canvasHost.addView(map, 0);
        ((CheckBox) sheet.findViewById(R.id.gpsVoice)).setChecked(false);
        recenterBtn.setVisibility(View.GONE);
        lastTpState = "";

        if (standbyRoot != null) {
            savedStandbyA11y = standbyRoot.getImportantForAccessibility();
            standbyRoot.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        }
        savedStreamA11y = phoneScreen.getImportantForAccessibility();
        phoneScreen.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);

        if (livePill != null) livePill.setVisibility(View.GONE);
        lost();

        captureRect(sourcePill, sourceRect);
        computeTargetRect(targetRect);
        sheet.setVisibility(View.VISIBLE);
        animateMorph(sourceRect, sourceRect.height() / 2f, targetRect, 0f, false);
        poll.run();
    }

    void closeAnimated() {
        if (!open || closing) return;
        closing = true;
        View pill = lastSourcePill != null && lastSourcePill.getVisibility() == View.VISIBLE
                ? lastSourcePill : (liveMode ? livePill : standbyPill);
        if (pill == null || pill.getWidth() == 0) {
            closeImmediate();
            return;
        }
        captureRect(pill, sourceRect);
        computeTargetRect(targetRect);
        animateMorph(targetRect, 0f, sourceRect, sourceRect.height() / 2f, true);
    }

    private void animateMorph(Rect from, float fromR, Rect to, float toR, boolean collapse) {
        if (morphAnim != null) morphAnim.cancel();
        View content = ((ViewGroup) sheet).getChildAt(0);
        morphAnim = ValueAnimator.ofFloat(0f, 1f);
        morphAnim.setDuration(MORPH_MS);
        morphAnim.setInterpolator(MORPH_EASE);
        morphAnim.addUpdateListener(anim -> {
            float t = (float) anim.getAnimatedValue();
            morphRect.set(
                    Math.round(from.left + (to.left - from.left) * t),
                    Math.round(from.top + (to.top - from.top) * t),
                    Math.round(from.right + (to.right - from.right) * t),
                    Math.round(from.bottom + (to.bottom - from.bottom) * t));
            morphCorner = fromR + (toR - fromR) * t;
            if (content != null) {
                float alpha = collapse ? Math.max(0f, 1f - t * 1.45f)
                        : Math.max(0f, Math.min(1f, (t - 0.15f) / 0.70f));
                content.setAlpha(alpha);
            }
            sheet.invalidateOutline();
        });
        morphAnim.addListener(new AnimatorListenerAdapter() {
            private boolean cancelled;
            @Override public void onAnimationCancel(Animator animation) { cancelled = true; }
            @Override public void onAnimationEnd(Animator animation) {
                if (cancelled) return;
                morphRect.setEmpty();
                morphCorner = 0f;
                if (content != null) content.setAlpha(1f);
                sheet.invalidateOutline();
                if (collapse) closeImmediate();
            }
        });
        morphAnim.start();
    }

    private void closeImmediate() {
        if (morphAnim != null) {
            morphAnim.cancel();
            morphAnim = null;
        }
        if (roads != null) roads.pause();
        background.pause();
        active = null;
        open = false;
        closing = false;
        link.removeCallbacks(poll);
        link.removeCallbacks(expire);
        if (alert != null) alert.dismiss();
        alert = null;
        refreshResults = null;
        if (map != null) {
            map.cancelLongPress();
            FrameLayout canvasHost = sheet.findViewById(R.id.gpsCanvas);
            canvasHost.removeView(map);
            map = null;
        }
        sheet.setVisibility(View.GONE);
        morphRect.setEmpty();
        sheet.invalidateOutline();
        if (standbyRoot != null) standbyRoot.setImportantForAccessibility(savedStandbyA11y);
        phoneScreen.setImportantForAccessibility(savedStreamA11y);
        pinTracker.clear();
        pinResetPending = false;
        voice(false);
        updatePillVisibility();
    }

    private void voice(boolean enabled) {
        if (voice != null) voice.close();
        pinTracker.clear();
        pinResetPending = false;
        voice = enabled ? new GpsVoice(context, miles) : null;
        if (enabled) message("Voice on · Drive toward a turn for directions");
    }

    private void showDirections(Handset.Drive current) {
        reading = current;
        updatePillLabels(current);
        if (!open || map == null) return;
        if ("loading".equals(lastTpState)) {
            instruction.setText("Teleporting · Loading terrain…");
            return;
        }
        boolean fresh = map.fresh();
        boolean reset = fresh && (!map.pin || pinResetPending);
        if (fresh) pinResetPending = false;
        if (voice != null) voice.update(fresh && map.pin ? current : null, reset);
        if (!fresh) {
            instruction.setText(liveMode ? "Waiting for the game…" : "Waiting for the game… Keep iFruit stowed.");
            return;
        }
        if (current == null) {
            instruction.setText(map.pin ? "Game waypoint active"
                    : (teleportAllowed() ? "Tap to pin · Long-press to teleport" : "Tap the map or choose a nearby place."));
            return;
        }
        Handset.Drive.Display d = new Handset.Drive.Display(current, miles);
        instruction.setText(d.symbol == Handset.Drive.Display.Symbol.PIN
                ? (teleportAllowed() ? "Tap to pin · Long-press to teleport" : "Tap the map to set a waypoint.") : d.notice);
    }

    private boolean teleportAllowed() {
        return prefs.getBoolean(PREF_TELEPORT, false);
    }

    void receive(WsClient owner, JSONObject value, long started) {
        if (!open || active != owner || !owner.isOpen() || map == null) return;
        long left = value.optLong("ttl_ms", 0) - (PhoneSound.nowMs() - started);
        if (left <= 0 || left > 1600 || value.optLong("revision", 0) == 0) {
            lost();
            return;
        }
        String tpState = value.optString("teleport_state", "");
        if (!tpState.equals(lastTpState)) {
            lastTpState = tpState;
            if ("done".equals(tpState)) message("Teleported");
            else if ("cancelled".equals(tpState)) message("Teleport cancelled");
        }
        map.update(value, started);
        if (refreshResults != null) refreshResults.run();
        link.removeCallbacks(expire);
        link.postDelayed(expire, left);
        sheet.findViewById(R.id.gpsClear).setEnabled(map.pin);
        sheet.findViewById(R.id.gpsPlaces).setEnabled(!map.items.isEmpty());
        showDirections(reading);
    }

    private void lost() {
        if (map == null) return;
        background.pause();
        if (alert != null) alert.dismiss();
        sheet.findViewById(R.id.gpsClear).setEnabled(false);
        sheet.findViewById(R.id.gpsPlaces).setEnabled(false);
        map.plan = null;
        map.position(null);
        map.invalidate();
        showDirections(reading);
    }

    private void message(String text) {
        Toast.makeText(context, text, Toast.LENGTH_SHORT).show();
    }

    void stale(WsClient owner) {
        if (owner == active) message("Map changed. Select your destination again.");
    }

    private void sendChange(GpsPlan.Change change, boolean isTeleport) {
        WsClient owner = active;
        if (owner == null || map == null || !map.fresh()) {
            stale(owner);
            return;
        }
        if (isTeleport && !teleportAllowed()) return;
        if (isTeleport) {
            lastTpState = "loading";
            instruction.setText("Teleporting · Loading terrain…");
        }
        sender.execute(() -> {
            String json = change.json(PhoneSound.nowMs());
            if (owner != active) return;
            if (json == null || owner.sendText(json) != WsClient.Delivery.SENT) {
                link.post(() -> stale(owner));
            }
        });
    }

    private void confirm(GpsPlan.Change change, String title) {
        if (change == null || map == null || !map.fresh()) { stale(active); return; }
        String distance = Handset.Drive.range(Math.hypot(change.x, change.y), miles);
        String question = change.clear ? "Remove the game waypoint?"
                : (map.pin ? "Replace the game waypoint?" : "Set a game waypoint?");
        AlertDialog dialog = new AlertDialog.Builder(context)
                .setTitle(question)
                .setMessage(change.clear ? "This also clears the pin on the game map."
                        : title + " · " + Handset.direction(Math.toDegrees(Math.atan2(change.x, change.y)))
                                + " " + distance + " away")
                .setNegativeButton("Cancel", null)
                .setPositiveButton(change.clear ? "Clear pin" : "Set pin", (d, which) -> sendChange(change, false))
                .show();
        alert = dialog;
        link.postDelayed(() -> {
            if (dialog.isShowing() && change.json(PhoneSound.nowMs()) == null) {
                dialog.dismiss();
                stale(active);
            }
        }, 4000);
    }

    private void confirmTeleport(GpsPlan originPlan, int x, int y, String title) {
        if (!teleportAllowed() || originPlan == null || map == null || !map.fresh()) return;
        GpsPlan.Change tpChange = originPlan.teleport(x, y, PhoneSound.nowMs());
        GpsPlan.Change pinChange = originPlan.select(x, y, PhoneSound.nowMs());
        if (tpChange == null || pinChange == null) { stale(active); return; }
        String distance = Handset.Drive.range(Math.hypot(x, y), miles);
        String dir = Handset.direction(Math.toDegrees(Math.atan2(x, y)));
        AlertDialog dialog = new AlertDialog.Builder(context)
                .setTitle(title)
                .setMessage(dir + " · " + distance + " away\nTeleport your character (or current vehicle) here?")
                .setPositiveButton("Teleport", (d, w) -> sendChange(tpChange, true))
                .setNeutralButton("Set waypoint", (d, w) -> sendChange(pinChange, false))
                .setNegativeButton("Cancel", null)
                .show();
        alert = dialog;
        link.postDelayed(() -> {
            if (dialog.isShowing() && tpChange.json(PhoneSound.nowMs()) == null) {
                dialog.dismiss();
                stale(active);
            }
        }, 5500);
    }

    private final class Place {
        final GpsPlan origin;
        final String title, sprite;
        final int x, y, plateColor, glyphColor, shape, layer;
        final float scale, smallBelow, hiddenBelow;

        Place(String title, int x, int y, String sprite, int plateColor, int glyphColor,
              int shape, int layer, float scale, float smallBelow, float hiddenBelow) {
            this.origin = map.plan;
            this.title = title;
            this.x = x;
            this.y = y;
            this.sprite = sprite;
            this.plateColor = plateColor;
            this.glyphColor = glyphColor;
            this.shape = shape;
            this.layer = layer;
            this.scale = scale;
            this.smallBelow = smallBelow;
            this.hiddenBelow = hiddenBelow;
        }

        String subtitle() {
            String dir = Handset.direction(Math.toDegrees(Math.atan2(x, y)));
            return dir + " · " + Handset.Drive.range(Math.hypot(x, y), miles);
        }

        @Override public String toString() {
            return title + "   " + subtitle();
        }
    }

    private void places() {
        if (map == null || !map.fresh()) return;
        EditText search = new EditText(context);
        search.setSingleLine();
        search.setHint("Search nearby places");
        search.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        int iconPx = Math.round(30 * density);
        ArrayAdapter<Place> list = new ArrayAdapter<Place>(context, android.R.layout.simple_list_item_2,
                android.R.id.text1, new ArrayList<>()) {
            @Override public View getView(int position, View convertView, ViewGroup parent) {
                View row = convertView;
                if (row == null) {
                    row = LayoutInflater.from(context).inflate(R.layout.gps_place_row, parent, false);
                }
                Place item = getItem(position);
                if (item != null) {
                    ImageView icon = row.findViewById(R.id.placeIcon);
                    TextView name = row.findViewById(R.id.placeName);
                    TextView dist = row.findViewById(R.id.placeMeta);
                    Drawable d = icons.createRowIcon(context, item.sprite, item.plateColor,
                            item.glyphColor, item.shape, iconPx);
                    icon.setImageDrawable(d);
                    name.setText(item.title);
                    dist.setText(item.subtitle());
                }
                return row;
            }
        };
        AlertDialog results = new AlertDialog.Builder(context)
                .setCustomTitle(search)
                .setNegativeButton("Cancel", null)
                .setAdapter(list, (d, i) -> {
                    if (map == null || i < 0 || i >= list.getCount()) return;
                    Place p = list.getItem(i);
                    confirm(p.origin.select(p.x, p.y, PhoneSound.nowMs()), p.title);
                }).show();
        results.getListView().setOnItemLongClickListener((parent, view, position, id) -> {
            if (!teleportAllowed() || map == null || position < 0 || position >= list.getCount()) return false;
            Place p = list.getItem(position);
            view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
            results.dismiss();
            confirmTeleport(p.origin, p.x, p.y, p.title);
            return true;
        });
        Runnable refresh = () -> {
            if (!results.isShowing() || results.getListView().isPressed() || map == null) return;
            list.setNotifyOnChange(false);
            list.clear();
            for (Place item : map.items) {
                if (GpsPlan.matches(item.title, search.getText().toString())) list.add(item);
            }
            list.notifyDataSetChanged();
        };
        search.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            public void onTextChanged(CharSequence s, int start, int before, int count) { refresh.run(); }
            public void afterTextChanged(Editable s) {}
        });
        results.setOnDismissListener(d -> { if (refreshResults == refresh) refreshResults = null; });
        refreshResults = refresh;
        alert = results;
        refresh.run();
    }

    /** Renders real in-game map tiles + real BC7 POI sprites with smooth pan, pinch zoom, and long-press teleport. */
    private final class MapView extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final DashPathEffect dash = new DashPathEffect(new float[]{5 * density, 5 * density}, 0);
        private final Path path = new Path();
        private final GpsPlan.Labels labels = new GpsPlan.Labels();
        private final float unit = density;
        private final ScaleGestureDetector pinch;
        private float widthMetres = background.fit(1200), heading;
        private float panX, panY;
        private GpsMapProjection.World world;
        private int pinX, pinY;
        private boolean pin;
        private final ArrayList<Place> items = new ArrayList<>();
        private final ArrayList<Place> sortedByLayer = new ArrayList<>();
        private GpsPlan plan;
        private int[] route = new int[0];

        private float downX, downY, lastX, lastY;
        private float pressX, pressY;
        private boolean dragging, pinching, longPressed;
        private long pressStartedAt;
        private final Runnable holdTrigger = new Runnable() {
            @Override public void run() {
                if (!dragging && !pinching && teleportAllowed() && fresh()) {
                    longPressed = true;
                    performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
                    invalidate();
                    selectForTeleport(pressX, pressY);
                }
            }
        };

        MapView(Context context) {
            super(context);
            setContentDescription("North-up in-game map. Tap to set waypoint, drag to pan, pinch to zoom.");
            setBackgroundColor(0xff191a31);
            paint.setStrokeJoin(Paint.Join.ROUND);
            paint.setStrokeCap(Paint.Cap.ROUND);
            pinch = new ScaleGestureDetector(context, new ScaleGestureDetector.SimpleOnScaleGestureListener() {
                @Override public boolean onScaleBegin(ScaleGestureDetector d) {
                    pinching = true;
                    cancelLongPress();
                    return true;
                }
                @Override public boolean onScale(ScaleGestureDetector d) {
                    float factor = d.getScaleFactor();
                    if (factor > 0f && Float.isFinite(factor)) {
                        zoom(1f / factor);
                    }
                    return true;
                }
            });
        }

        @Override public void cancelLongPress() {
            super.cancelLongPress();
            removeCallbacks(holdTrigger);
            if (pressStartedAt != 0L) {
                pressStartedAt = 0L;
                invalidate();
            }
        }

        void recenter() {
            panX = 0f;
            panY = 0f;
            recenterBtn.setVisibility(View.GONE);
            invalidate();
        }

        void fitMap() {
            widthMetres = background.fit(widthMetres);
            invalidate();
        }

        void zoom(float by) {
            widthMetres = Math.max(150f, Math.min(19200f, widthMetres * by));
            invalidate();
        }

        private float scale() {
            return widthMetres / Math.max(1, Math.min(getWidth(), getHeight()));
        }

        boolean fresh() { return plan != null && plan.fresh(PhoneSound.nowMs()); }

        void position(GpsMapProjection.World fix) {
            world = fix;
            worldLabel.setVisibility(fix == null ? GONE : VISIBLE);
            String label = fix == null ? "" : fix.label();
            if (!label.contentEquals(worldLabel.getText())) worldLabel.setText(label);
        }

        @Override public boolean onTouchEvent(MotionEvent event) {
            pinch.onTouchEvent(event);
            if (!fresh()) return false;
            int action = event.getActionMasked();
            float slop = 10f * unit;
            switch (action) {
                case MotionEvent.ACTION_DOWN:
                    downX = lastX = pressX = event.getX();
                    downY = lastY = pressY = event.getY();
                    dragging = false;
                    pinching = false;
                    longPressed = false;
                    if (teleportAllowed()) {
                        pressStartedAt = android.os.SystemClock.uptimeMillis();
                        postDelayed(holdTrigger, LONG_PRESS_MS);
                        invalidate();
                    }
                    return true;
                case MotionEvent.ACTION_POINTER_DOWN:
                    cancelLongPress();
                    return true;
                case MotionEvent.ACTION_MOVE:
                    if (pinching) return true;
                    float dx = event.getX() - lastX;
                    float dy = event.getY() - lastY;
                    if (!dragging && Math.hypot(event.getX() - downX, event.getY() - downY) > slop) {
                        dragging = true;
                        cancelLongPress();
                    }
                    if (dragging) {
                        float sc = scale();
                        panX = Math.max(-12000f, Math.min(12000f, panX - dx * sc));
                        panY = Math.max(-12000f, Math.min(12000f, panY + dy * sc));
                        recenterBtn.setVisibility(Math.hypot(panX, panY) > 12f ? View.VISIBLE : View.GONE);
                        invalidate();
                    }
                    lastX = event.getX();
                    lastY = event.getY();
                    return true;
                case MotionEvent.ACTION_UP:
                    cancelLongPress();
                    if (!dragging && !pinching && !longPressed) {
                        select(event.getX(), event.getY());
                    }
                    return true;
                case MotionEvent.ACTION_CANCEL:
                    cancelLongPress();
                    return true;
                default:
                    return false;
            }
        }

        void update(JSONObject value, long started) {
            JSONArray point = value.optJSONArray("world");
            position(point != null && point.length() == 2 && point.opt(0) instanceof Number
                    && point.opt(1) instanceof Number
                    ? GpsMapProjection.World.at(point.optDouble(0), point.optDouble(1)) : null);
            plan = new GpsPlan(value.optLong("revision", 0), started, value.optLong("ttl_ms", 0));
            String origin = value.optString("origin", "");
            long mapRev = value.optLong("map_rev", 0);
            tiles.update(origin, mapRev, value.optBoolean("has_tiles", false));
            icons.update(origin, mapRev);
            roads.update(value, world);
            heading = value.optInt("heading", 0);
            JSONArray target = value.optJSONArray("pin");
            pin = target != null && target.length() == 2;
            if (pin) {
                pinX = target.optInt(0);
                pinY = target.optInt(1);
            }
            JSONArray offset = value.optJSONArray("offset");
            boolean hasOffset = offset != null && offset.length() == 2;
            if (pinTracker.resetNeeded(origin, pin, hasOffset,
                    hasOffset ? offset.optInt(0) : 0, hasOffset ? offset.optInt(1) : 0, pinX, pinY)) {
                pinResetPending = true;
                reading = null;
            }
            JSONArray line = value.optJSONArray("route");
            route = new int[line == null ? 0 : Math.min(121, line.length()) * 2];
            for (int i = 0; i < route.length; i += 2) {
                JSONArray p = line.optJSONArray(i / 2);
                if (p == null || p.length() != 2) { route = new int[0]; break; }
                route[i] = p.optInt(0);
                route[i + 1] = p.optInt(1);
            }
            items.clear();
            JSONArray places = value.optJSONArray("places");
            if (places != null) {
                for (int i = 0; i < Math.min(200, places.length()); i++) {
                    JSONObject p = places.optJSONObject(i);
                    if (p == null || !p.has("x") || !p.has("y")) continue;
                    JSONArray plateArr = p.optJSONArray("plate");
                    JSONArray glyphArr = p.optJSONArray("glyph");
                    int plateCol = plateArr != null && plateArr.length() == 3
                            ? GpsIcons.rgb(plateArr.optInt(0), plateArr.optInt(1), plateArr.optInt(2))
                            : 0xffd8b2ff;
                    int glyphCol = glyphArr != null && glyphArr.length() == 3
                            ? GpsIcons.rgb(glyphArr.optInt(0), glyphArr.optInt(1), glyphArr.optInt(2))
                            : 0xff18152b;
                    items.add(new Place(
                            p.optString("name", "Place"),
                            p.optInt("x"),
                            p.optInt("y"),
                            p.optString("sprite", ""),
                            plateCol,
                            glyphCol,
                            p.optInt("shape", GpsIcons.SHAPE_BARE),
                            p.optInt("layer", 0),
                            (float) p.optDouble("scale", 1.0),
                            (float) p.optDouble("small_below", 0.0),
                            (float) p.optDouble("hidden_below", 0.0)));
                }
            }
            sortedByLayer.clear();
            sortedByLayer.addAll(items);
            Collections.sort(sortedByLayer, Comparator.comparingInt(a -> a.layer));
            background.update(value, plan);
            invalidate();
        }

        private void drawAlignment(Canvas c, float scale) {
            paint.setStyle(Paint.Style.FILL);
            for (Place item : items) {
                paint.setColor(0xff18152b);
                c.drawCircle(item.x / scale, -item.y / scale, 5 * unit, paint);
                paint.setColor(item.plateColor);
                c.drawCircle(item.x / scale, -item.y / scale, 3.5f * unit, paint);
            }
            if (pin) {
                paint.setColor(0xffff7197);
                c.drawCircle(pinX / scale, -pinY / scale, 6 * unit, paint);
            }
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(3 * unit);
            paint.setColor(0xff73f6d6);
            c.drawCircle(0, 0, 9 * unit, paint);
        }

        private Place findPlaceNear(float sx, float sy) {
            float sc = scale();
            float best = 20 * unit;
            Place choice = null;
            for (Place item : items) {
                float px = getWidth() / 2f + (item.x - panX) / sc;
                float py = getHeight() / 2f - (item.y - panY) / sc;
                float d = (float) Math.hypot(px - sx, py - sy);
                if (d < best) { best = d; choice = item; }
            }
            return choice;
        }

        private void select(float x, float y) {
            Place choice = findPlaceNear(x, y);
            if (choice != null) {
                confirm(plan.select(choice.x, choice.y, PhoneSound.nowMs()), choice.title);
            } else {
                float sc = scale();
                int east = Math.round((x - getWidth() / 2f) * sc + panX);
                int north = Math.round((getHeight() / 2f - y) * sc + panY);
                confirm(plan.select(east, north, PhoneSound.nowMs()), "Dropped pin");
            }
        }

        private void selectForTeleport(float x, float y) {
            Place choice = findPlaceNear(x, y);
            if (choice != null) {
                confirmTeleport(plan, choice.x, choice.y, choice.title);
            } else {
                float sc = scale();
                int east = Math.round((x - getWidth() / 2f) * sc + panX);
                int north = Math.round((getHeight() / 2f - y) * sc + panY);
                confirmTeleport(plan, east, north, "Selected point");
            }
        }

        @Override protected void onDraw(Canvas c) {
            if (!fresh()) return;
            float w = getWidth() / 2f, h = getHeight() / 2f, scale = scale();
            c.save();
            c.translate(w, h);

            boolean drewTiles = false;
            if (world != null && tiles.hasTiles()) {
                drewTiles = tiles.draw(c, world.east + panX, world.north + panY, w, h, scale);
            }

            c.save();
            c.translate(-panX / scale, panY / scale);
            if (!drewTiles) {
                if (background.hasImage()) background.draw(c, scale);
                else roads.draw(c, world, scale);
            }

            if (!drewTiles) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(unit);
                paint.setColor(0xff34384b);
                float step = widthMetres / 4, grid = step / scale;
                float gx = world == null ? 0 : world.gridX(step, scale);
                float gy = world == null ? 0 : world.gridY(step, scale);
                for (float x = gx - grid * (1 + (float) Math.ceil((w + Math.abs(panX / scale)) / grid));
                     x <= w + Math.abs(panX / scale); x += grid)
                    c.drawLine(x, -h - Math.abs(panY / scale), x, h + Math.abs(panY / scale), paint);
                for (float y = gy - grid * (1 + (float) Math.ceil((h + Math.abs(panY / scale)) / grid));
                     y <= h + Math.abs(panY / scale); y += grid)
                    c.drawLine(-w - Math.abs(panX / scale), y, w + Math.abs(panX / scale), y, paint);
                paint.setColor(0xffaca8cc);
                for (int i = 1; i <= 2; i++) c.drawCircle(0, 0, grid * i, paint);
            }

            labels.reset(w, h, unit);
            if (pin) {
                path.reset();
                path.moveTo(0, 0);
                float lastRouteX = 0, lastRouteY = 0;
                for (int i = 0; i < route.length; i += 2) {
                    float rx = route[i] / scale, ry = -route[i + 1] / scale;
                    path.lineTo(rx, ry);
                    labels.route(lastRouteX - panX / scale, lastRouteY + panY / scale,
                            rx - panX / scale, ry + panY / scale);
                    lastRouteX = rx;
                    lastRouteY = ry;
                }
                paint.setColor(0x99120e28);
                paint.setStrokeWidth(7 * unit);
                c.drawPath(path, paint);
                paint.setColor(0xffc975ff);
                paint.setStrokeWidth(4.5f * unit);
                c.drawPath(path, paint);
                paint.setPathEffect(dash);
                paint.setStrokeWidth(2.2f * unit);
                paint.setColor(0xff73f6d6);
                c.drawLine(lastRouteX, lastRouteY, pinX / scale, -pinY / scale, paint);
                paint.setPathEffect(null);
                labels.dot(pinX / scale - panX / scale, -pinY / scale + panY / scale, 10);
            }

            // Draw real in-game POI icons sorted by layer, with exact plates and zoom visibility.
            for (Place item : sortedByLayer) {
                float sx = item.x / scale, sy = -item.y / scale;
                float vx = sx - panX / scale, vy = sy + panY / scale;
                if (Math.abs(vx) > w + 28 * unit || Math.abs(vy) > h + 28 * unit) continue;
                int look = GpsIcons.lookAtZoom(scale, item.smallBelow, item.hiddenBelow);
                if (look == 0) continue;
                if (look == 1) {
                    icons.drawSmall(c, sx, sy, unit, item.plateColor);
                    labels.dot(vx, vy, 5);
                } else {
                    float iconSize = Math.max(18f, Math.min(34f, 24f * item.scale)) * unit;
                    icons.drawBlip(c, sx, sy, iconSize, item.sprite, item.plateColor,
                            item.glyphColor, item.shape, unit);
                    labels.dot(vx, vy, iconSize / (2f * unit) + 1);
                }
            }

            // Crisp non-overlapping labels for closest POIs.
            paint.setStyle(Paint.Style.FILL);
            paint.setTextSize(11.5f * unit);
            int names = 0;
            for (Place item : items) {
                float sx = item.x / scale, sy = -item.y / scale;
                float vx = sx - panX / scale, vy = sy + panY / scale;
                if (Math.abs(vx) > w || Math.abs(vy) > h) continue;
                if (GpsIcons.lookAtZoom(scale, item.smallBelow, item.hiddenBelow) < 2) continue;
                float tw = paint.measureText(item.title);
                float left = labels.place(vx, vy, tw);
                if (Float.isNaN(left)) continue;
                float drawLeft = left + panX / scale;
                paint.setColor(0xd818172d);
                c.drawRoundRect(drawLeft - 5 * unit, sy - 9 * unit,
                        drawLeft + tw + 5 * unit, sy + 9 * unit, 5 * unit, 5 * unit, paint);
                paint.setColor(0xfff4f1ff);
                c.drawText(item.title, drawLeft, sy + 4 * unit, paint);
                if (++names == 6) break;
            }

            if (pin) {
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(0xff140f24);
                c.drawCircle(pinX / scale, -pinY / scale, 10 * unit, paint);
                paint.setColor(0xffff5f8f);
                c.drawCircle(pinX / scale, -pinY / scale, 7.5f * unit, paint);
                paint.setColor(0xffffffff);
                c.drawCircle(pinX / scale, -pinY / scale, 2.5f * unit, paint);
            }

            // Player directional chevron.
            c.save();
            c.rotate(heading);
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(0xff74ffda);
            path.reset();
            path.moveTo(0, -15 * unit);
            path.lineTo(-10 * unit, 10 * unit);
            path.lineTo(0, 6 * unit);
            path.lineTo(10 * unit, 10 * unit);
            path.close();
            c.drawPath(path, paint);
            paint.setColor(0xff111b37);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(2.2f * unit);
            c.drawPath(path, paint);
            c.restore();

            c.restore(); // undo pan translation

            // Subtle expanding press ring when long-pressing for opt-in teleport.
            if (pressStartedAt != 0L) {
                float progress = Math.min(1f, (android.os.SystemClock.uptimeMillis() - pressStartedAt) / (float) LONG_PRESS_MS);
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(3 * unit);
                paint.setColor(0xcc7bf4cf);
                c.drawCircle(pressX - w, pressY - h, (12f + 26f * progress) * unit, paint);
                if (progress < 1f) postInvalidateOnAnimation();
            }

            // Compass and scale badge.
            paint.setStyle(Paint.Style.FILL);
            paint.setTextSize(12 * unit);
            paint.setColor(0xd818172d);
            c.drawRoundRect(-w + 8 * unit, -h + 6 * unit, -w + 46 * unit, -h + 28 * unit, 10 * unit, 10 * unit, paint);
            paint.setColor(0xffffffff);
            c.drawText("N ↑", -w + 15 * unit, -h + 21 * unit, paint);
            String scaleText = Handset.Drive.range(widthMetres / 4, miles) + " per grid";
            float sw = paint.measureText(scaleText);
            paint.setColor(0xd818172d);
            c.drawRoundRect(-w + 8 * unit, h - 28 * unit, -w + sw + 22 * unit, h - 6 * unit, 10 * unit, 10 * unit, paint);
            paint.setColor(0xffffffff);
            c.drawText(scaleText, -w + 15 * unit, h - 13 * unit, paint);
            c.restore();
        }
    }
}
