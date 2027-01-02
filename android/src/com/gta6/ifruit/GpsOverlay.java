package com.gta6.ifruit;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.app.AlertDialog;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.ColorStateList;
import android.graphics.Canvas;
import android.graphics.DashPathEffect;
import android.graphics.Outline;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;
import android.os.SystemClock;
import android.view.DisplayCutout;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.view.animation.PathInterpolator;
import android.view.WindowInsets;
import android.widget.CheckBox;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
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
    private static final long MORPH_MS = 390L;
    private static final long LONG_PRESS_MS = 450L;
    private static final PathInterpolator MORPH_EASE = new PathInterpolator(0.22f, 1f, 0.36f, 1f);

    private final View root, link, standbyPill, livePill, recenterBtn;
    private final View gpsRoot;
    private final CockpitView cockpitPane;
    private final ImageButton gpsMic;
    private final NavigationSheet sheet;
    private final LiveGpsSplit split;
    private final android.widget.ImageButton followButton;
    private CompanionClient pairedClient;
    private long radioFetchedAt;
    private boolean radioFetching;
    private boolean floatingCockpit;
    private StoryCallController.Snapshot storySnap;
    private PhonePrompt activePrompt;
    private boolean lastCockpitAlertShown;
    private Runnable onVoiceTap, onVoiceStop;
    private java.util.function.Consumer<PhonePrompt.Action> onPromptAction;
    private Runnable onAlertHostChanged;
    private float expansion;
    private final TextView standbyPillText, livePillText, instruction, worldLabel;
    private final PhoneScreen phoneScreen;
    private final Executor sender;
    private final Context context;
    private final SharedPreferences prefs;
    private final GpsBackground background;
    private final GpsTiles tiles;
    private final GpsIcons icons;
    private final View dashboard;
    private final GpsPreview preview;
    private volatile WsClient previewOwner;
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
    private boolean offeredWideMap;
    private boolean hasInteractiveGps;
    private View lastSourcePill;
    private AlertDialog alert;
    private final GpsPlaces places;
    private GpsPlan.Change pendingPoint;
    private final String[] slots = {"Home", "Garage", "Work", "Favourite 1", "Favourite 2", "Favourite 3"};
    private GpsMapProjection.World selectedWorld;
    private final ArrayList<Place> destinations = new ArrayList<>();

    private void savePoint() {
        GpsMapProjection.World point = selectedWorld;
        if (pendingPoint == null || point == null) return;
        dismissPoint(true);
        String[] labels = slots.clone();
        for (int i = 0; i < slots.length; i++)
            if (prefs.contains("gps_slot_" + i)) labels[i] += "  ·  Replace";
        new AlertDialog.Builder(context).setTitle("Save destination")
                .setItems(labels, (dialog, index) -> {
                    prefs.edit().putString("gps_slot_" + index, point.east + "," + point.north).apply();
                    message("Saved to " + slots[index]);
                }).setNegativeButton("Cancel", null).show();
    }

    private void updateDestinations(boolean editablePin) {
        destinations.clear();
        if (map.world != null) {
            for (int i = 0; i < slots.length; i++) {
                String stored = prefs.getString("gps_slot_" + i, "");
                if (stored.isEmpty()) continue;
                String[] pair = stored.split(",");
                if (pair.length != 2) continue;
                try {
                    GpsMapProjection.World point = GpsMapProjection.World.at(
                            Double.parseDouble(pair[0]), Double.parseDouble(pair[1]));
                    if (point == null) continue;
                    destinations.add(new Place("★ " + slots[i],
                            (int)Math.round(point.east - map.world.east),
                            (int)Math.round(point.north - map.world.north),
                            "", 0xffffcf51, 0xff202020, GpsIcons.SHAPE_BARE, 0, 1, 0, 0));
                } catch (NumberFormatException ignored) { /* Invalid local entry. */ }
            }
        }
        for (Place place : map.items) if (place.mission()) destinations.add(place);
        for (Place place : map.items) if (!place.mission()) destinations.add(place);
        places.update(destinations, editablePin);
    }

    private final Runnable expirePoint = () -> {
        if (dismissPoint(true)) stale(this.active);
    };
    private final ImageView direction;
    private final TextView heading, scaleLabel, speedLabel;
    private final ImageView north;
    private int guidanceIcon;
    private MapView map;
    private GpsRoads roads;
    private final GpsPlan.PinTracker pinTracker = new GpsPlan.PinTracker();
    private final GpsPlan.Voice turnHaptics = new GpsPlan.Voice(true);
    private boolean pinResetPending;
    private volatile WsClient active;
    private volatile long editGeneration;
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
        split = new LiveGpsSplit(root, sheet);
        root.addOnLayoutChangeListener((view, l, t, r, b, oldL, oldT, oldR, oldB) -> {
            if (r - l != oldR - oldL || b - t != oldB - oldT) updatePillVisibility();
        });
        gpsRoot = sheet.findViewById(R.id.gpsRoot);
        cockpitPane = sheet.findViewById(R.id.cockpitPane);
        gpsMic = sheet.findViewById(R.id.gpsMic);
        places = new GpsPlaces(sheet);
        if (gpsMic != null) {
            gpsMic.setOnClickListener(v -> {
                if (onVoiceTap != null) onVoiceTap.run();
            });
        }
        cockpitPane.setCallbacks(new CockpitView.Callbacks() {
            @Override public void onToggleUnits() {
                miles = !miles;
                prefs.edit().putBoolean("drive_miles", miles).apply();
                showDirections(reading);
            }
            @Override public void onPromptAction(PhonePrompt.Action action) {
                if (onPromptAction != null) onPromptAction.accept(action);
            }
            @Override public void onStationStep(int delta) {
                String msg = executeVoiceStationStep(delta);
                setVoiceStatus(msg);
                message(msg);
            }
            @Override public void onVoiceTap() {
                if (onVoiceTap != null) onVoiceTap.run();
            }
        });
        gpsRoot.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            if (r - l != or - ol || b - t != ob - ot) applyCockpitLayout();
        });
        heading = sheet.findViewById(R.id.gpsHeading);
        direction = sheet.findViewById(R.id.gpsDirection);
        scaleLabel = sheet.findViewById(R.id.gpsScale);
        north = sheet.findViewById(R.id.gpsNorth);
        speedLabel = sheet.findViewById(R.id.gpsSpeed);
        instruction = sheet.findViewById(R.id.gpsInstruction);
        worldLabel = sheet.findViewById(R.id.gpsWorld);
        recenterBtn = sheet.findViewById(R.id.gpsRecenter);
        followButton = sheet.findViewById(R.id.gpsFollow);
        followButton.setOnClickListener(v -> {
            if (map != null && map.fresh() && map.pin) map.toggleFollow();
        });

        background = new GpsBackground(link, () -> { if (map != null) map.fitMap(); },
                (c, scale) -> { if (map != null) map.drawAlignment(c, scale); });
        dashboard = root.findViewById(R.id.driveInfo);
        tiles = new GpsTiles(this::redrawMap);
        FrameLayout previewHost = root.findViewById(R.id.standbyMiniMap);
        preview = new GpsPreview(previewHost, tiles);
        previewHost.addView(preview);
        previewHost.setOnClickListener(this::openFrom);
        icons = new GpsIcons(context);

        sheet.setOutlineProvider(new ViewOutlineProvider() {
            @Override public void getOutline(View view, Outline outline) {
                if (morphRect.isEmpty()) {
                    if (split.isActive() && split.available()) {
                        outline.setRoundRect(0, 0, view.getWidth(), view.getHeight(),
                                LiveGpsSplit.SPLIT_CORNER_DP * density);
                    } else {
                        outline.setRect(0, 0, view.getWidth(), view.getHeight());
                    }
                } else {
                    outline.setRoundRect(morphRect, morphCorner);
                }
            }
        });
        sheet.setClipToOutline(true);
        sheet.setBackgroundColor(0xff112032);
        sheet.onReturn(new NavigationSheet.ReturnGesture() {
            @Override public void drag(float distance) {
                if (!open || closing) return;
                computeTargetRect(targetRect);
                drawExpansion(1f - distance * .72f);
            }
            @Override public void finish(boolean commit) {
                if (!open || closing) return;
                if (commit && !dismissPlaces()) closeAnimated();
                else animateMorph(false);
            }
        });

        link.setOnClickListener(v -> {
            if (dockReady()) openFrom(v);
            else message("GPS unavailable · Connect to a running game");
        });
        if (standbyPill != null) standbyPill.setOnClickListener(v -> openFrom(v));
        if (livePill != null) livePill.setOnClickListener(v -> openFrom(v));

        sheet.findViewById(R.id.gpsDone).setOnClickListener(v -> closeAnimated());
        sheet.findViewById(R.id.gpsMap).setOnClickListener(v -> {
            if (map != null && map.fresh())
                background.show(map.bounds == null ? null : map::showFullMap, map.mapSetup);
        });
        sheet.findViewById(R.id.gpsOut).setOnClickListener(v -> { if (map != null) map.zoomStep(2f); });
        sheet.findViewById(R.id.gpsIn).setOnClickListener(v -> { if (map != null) map.zoomStep(0.5f); });
        sheet.findViewById(R.id.gpsClear).setOnClickListener(v -> {
            if (map != null && map.fresh() && map.pin) confirm(map.plan.clear(PhoneSound.nowMs()), "");
        });
        sheet.findViewById(R.id.gpsCancel).setOnClickListener(v -> dismissPoint(true));
        sheet.findViewById(R.id.gpsSave).setOnClickListener(v -> savePoint());
        sheet.findViewById(R.id.gpsConfirm).setOnClickListener(v -> {
            GpsPlan.Change selection = pendingPoint;
            if (dismissPoint(true)) sendChange(selection, false);
        });
        recenterBtn.setOnClickListener(v -> { if (map != null) map.recenter(); });
        ((CheckBox) sheet.findViewById(R.id.gpsVoice)).setOnCheckedChangeListener((v, on) -> {
            if (on && (map == null || !map.fresh())) v.setChecked(false);
            else voice(on);
        });

        phoneScreen.setOnFrameRectChanged(this::updatePillVisibility);
        int[] tactileIds = {R.id.gpsDone, R.id.gpsMap, R.id.gpsIn, R.id.gpsOut,
                R.id.gpsRecenter, R.id.gpsFollow, R.id.gpsVoice, R.id.gpsMic,
                R.id.gpsClear, R.id.gpsCancel, R.id.gpsSave, R.id.gpsConfirm,
                R.id.gpsPlaces, R.id.gpsCollapsePlaces};
        for (int id : tactileIds) FruitMotion.tactile(sheet.findViewById(id));
        if (livePill != null) FruitMotion.tactile(livePill);
    }

    boolean isOpen() { return open; }

    void setCockpitCallbacks(Runnable onVoiceTap, Runnable onVoiceStop,
            java.util.function.Consumer<PhonePrompt.Action> onPromptAction,
            Runnable onAlertHostChanged) {
        this.onVoiceTap = onVoiceTap;
        this.onVoiceStop = onVoiceStop;
        this.onPromptAction = onPromptAction;
        this.onAlertHostChanged = onAlertHostChanged;
    }

    boolean showsCockpitAlert() {
        return open && floatingCockpit && cockpitPane.hasAlert();
    }

    boolean isSplit() { return split.isActive(); }

    void updateAlerts(StoryCallController.Snapshot story, PhonePrompt prompt) {
        storySnap = story;
        activePrompt = prompt;
        cockpitPane.updateAlerts(story, prompt);
        applyCockpitLayout();
    }

    void setVoiceListening(boolean listening) {
        cockpitPane.setVoiceListening(listening);
        if (gpsMic != null) {
            int ink = context.getColor(listening ? R.color.fruitPrimaryInk : R.color.fruitInk);
            gpsMic.setImageTintList(ColorStateList.valueOf(ink));
            if (listening) {
                gpsMic.setBackgroundTintList(ColorStateList.valueOf(context.getColor(R.color.fruitPrimary)));
                gpsMic.setContentDescription("Stop voice command");
            } else {
                gpsMic.setBackgroundTintList(null);
                gpsMic.setBackgroundResource(R.drawable.gps_button);
                gpsMic.setContentDescription("Voice command");
            }
        }
    }

    void setVoiceStatus(String text) {
        cockpitPane.setVoiceStatus(text);
    }

    void applyCockpitLayout() {
        android.util.DisplayMetrics dm = gpsRoot.getResources().getDisplayMetrics();
        int splitWidth = split.isActive() ? sheet.getLayoutParams().width : 0;
        int widthPx = splitWidth > 0 ? splitWidth : (gpsRoot.getWidth() > 0 ? gpsRoot.getWidth() : dm.widthPixels);
        int heightPx = gpsRoot.getHeight() > 0 ? gpsRoot.getHeight() : dm.heightPixels;
        int widthDp = Math.round(widthPx / dm.density);
        int heightDp = Math.round(heightPx / dm.density);
        boolean cockpitEnabled = Config.cockpitSplitEnabled(context);
        boolean stacked = split.isActive() && widthDp < 560;
        int controlsDp = split.isActive() && cockpitEnabled
                ? Math.min(280, Math.max(196, widthDp / 2 + (stacked ? 28 : 0)))
                : CockpitLayout.controlsWidthDp(cockpitEnabled, widthDp, heightDp);
        int controlsWidth = Math.round(controlsDp * dm.density);
        floatingCockpit = controlsWidth > 0;

        ViewGroup.LayoutParams params = cockpitPane.getLayoutParams();
        if (floatingCockpit && params.width != controlsWidth) {
            params.width = controlsWidth;
            cockpitPane.setLayoutParams(params);
        }
        boolean voiceEnabled = Config.voiceCommandsEnabled(context);
        cockpitPane.setVisibility(floatingCockpit ? View.VISIBLE : View.GONE);
        cockpitPane.updateControls(voiceEnabled);
        places.reserveCockpitSpace(controlsWidth, stacked);
        places.setMicVisible(voiceEnabled && !floatingCockpit);

        if (open && floatingCockpit && pairedClient != null) {
            fetchRadioStationsIfNeeded();
        }
        notifyAlertHostIfChanged();
    }

    private void notifyAlertHostIfChanged() {
        boolean nowShown = showsCockpitAlert();
        if (nowShown != lastCockpitAlertShown) {
            lastCockpitAlertShown = nowShown;
            if (onAlertHostChanged != null) onAlertHostChanged.run();
        }
    }

    private void fetchRadioStationsIfNeeded() {
        CompanionClient client = pairedClient;
        if (client == null || radioFetching) return;
        long now = SystemClock.elapsedRealtime();
        if (radioFetchedAt != 0L && now - radioFetchedAt < 60_000L) return;
        radioFetching = true;
        new Thread(() -> {
            java.util.ArrayList<CockpitView.Station> parsed = new java.util.ArrayList<>();
            boolean ok = false;
            try {
                JSONObject data = client.modCards();
                if (data != null) {
                    JSONArray radio = data.optJSONArray("radio");
                    if (radio != null) {
                        for (int i = 0; i < Math.min(48, radio.length()); i++) {
                            JSONObject s = radio.optJSONObject(i);
                            if (s == null) continue;
                            String name = s.optString("name", "").trim();
                            if (!name.isEmpty()) {
                                parsed.add(new CockpitView.Station(name, s.optString("genre", "").trim()));
                            }
                        }
                    }
                    ok = true;
                }
            } catch (Exception ignored) {}
            final boolean fetched = ok;
            link.post(() -> {
                radioFetching = false;
                if (fetched) radioFetchedAt = SystemClock.elapsedRealtime();
                if (client != pairedClient) return;
                cockpitPane.setStations(parsed);
                applyCockpitLayout();
            });
        }, "ifruit-cockpit-radio").start();
    }

    String executeVoiceNavigateFavourite(String target) {
        if (!open || map == null || !map.fresh() || map.world == null) {
            return "Open GPS while connected to the game";
        }
        if (!canEdit()) return "Waypoint editing is paused";
        int idx = VoiceCommand.favouriteSlotIndex(target);
        if (idx < 0 || idx >= slots.length) return "Unknown favourite destination";
        String stored = prefs.getString("gps_slot_" + idx, "");
        if (stored.isEmpty()) return "No saved " + slots[idx] + " destination";
        String[] pair = stored.split(",");
        if (pair.length != 2) return "No saved " + slots[idx] + " destination";
        try {
            GpsMapProjection.World point = GpsMapProjection.World.at(
                    Double.parseDouble(pair[0]), Double.parseDouble(pair[1]));
            if (point == null) return "No saved " + slots[idx] + " destination";
            int dx = (int) Math.round(point.east - map.world.east);
            int dy = (int) Math.round(point.north - map.world.north);
            GpsPlan.Change change = map.plan.select(dx, dy, PhoneSound.nowMs());
            if (change == null) return "Map changed. Try again.";
            sendChange(change, false);
            return "Routing to " + slots[idx];
        } catch (NumberFormatException ignored) {
            return "No saved " + slots[idx] + " destination";
        }
    }

    String executeVoiceNavigateNearest(String category) {
        if (!open || map == null || !map.fresh() || map.world == null) {
            return "Open GPS while connected to the game";
        }
        if (!canEdit()) return "Waypoint editing is paused";
        ArrayList<VoiceCommand.PlaceCandidate> candidates = new ArrayList<>(map.items.size());
        for (Place item : map.items) {
            candidates.add(new VoiceCommand.PlaceCandidate(item.title, item.sprite, item.x, item.y));
        }
        int idx = VoiceCommand.findNearestIndex(category, candidates);
        if (idx < 0 || idx >= map.items.size()) return "No nearby " + category + " found";
        Place place = map.items.get(idx);
        GpsPlan.Change change = map.plan.select(place.x, place.y, PhoneSound.nowMs());
        if (change == null) return "Map changed. Try again.";
        sendChange(change, false);
        return "Routing to " + place.title;
    }

    String executeVoiceClearPin() {
        if (!open || map == null || !map.fresh()) {
            return "Open GPS while connected to the game";
        }
        if (!canEdit()) return "Waypoint editing is paused";
        if (!map.pin) return "No active waypoint";
        GpsPlan.Change change = map.plan.clear(PhoneSound.nowMs());
        if (change == null) return "Map changed. Try again.";
        sendChange(change, false);
        return "Cleared waypoint";
    }

    String executeVoiceStationStep(int delta) {
        CockpitView.Station station = cockpitPane.stepStation(delta);
        if (station == null) return "Station controls unavailable";
        return "Previewing " + station.name + " \u00b7 Remote station switch unavailable";
    }

    void pair(CompanionClient connection) {
        if (pairedClient != connection) {
            pairedClient = connection;
            radioFetchedAt = 0L;
        }
        background.pair(connection);
        tiles.pair(connection);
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
        else syncPreview();
    }

    void status(WsClient socket, CompanionClient.Status status) {
        boolean cockpitOpen = open && floatingCockpit;
        if (!status.interactiveGps || status.stowing || status.camera
                || status.callHandoff || reverseSharing
                || (!cockpitOpen && (status.promptPresent || status.gameCall != null
                    || (status.notice != null && status.notice.call)))) {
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

    void trim() {
        tiles.trim(open);
    }

    void shutdown() {
        stop();
        tiles.shutdown();
    }

    void updatePillVisibility() {
        boolean showStandby = hasInteractiveGps && !liveMode && !reverseSharing;
        // The dock stays in place even while the navigation pill is offline.
        if (standbyPill != null && (standbyPill.getVisibility() == View.VISIBLE) != showStandby) {
            standbyPill.setVisibility(showStandby ? View.VISIBLE : View.GONE);
            if (showStandby && standbyPill.isShown() && FruitMotion.enabled()) {
                standbyPill.setAlpha(0f);
                standbyPill.setTranslationY(-10 * density);
                standbyPill.animate().alpha(1f).translationY(0).setDuration(330).setInterpolator(FruitMotion.SPRING_POP).start();
            }
        }
        if (livePill != null) {
            boolean live = canShowLiveMap();
            boolean wide = live && split.available();
            boolean showLive = live && !controlsOpen && !open;
            boolean wasVisible = livePill.getVisibility() == View.VISIBLE;
            livePill.setVisibility(showLive ? View.VISIBLE : View.GONE);
            if (showLive) {
                positionLivePill();
                if (!wasVisible && FruitMotion.enabled()) {
                    livePill.animate().cancel();
                    livePill.setScaleX(0.86f);
                    livePill.setScaleY(0.86f);
                    livePill.setAlpha(0f);
                    livePill.animate().scaleX(1f).scaleY(1f).alpha(1f)
                            .setDuration(280).setInterpolator(FruitMotion.SPRING_POP).start();
                } else if (!wasVisible) {
                    livePill.setScaleX(1f);
                    livePill.setScaleY(1f);
                    livePill.setAlpha(1f);
                }
            }
            if (!wide) {
                offeredWideMap = false;
                if (split.isActive()) closeImmediate();
            } else if (split.isActive()) {
                split.setActive(true);
                applyCockpitLayout();
            } else if (!controlsOpen && !offeredWideMap && !closing) {
                offeredWideMap = true;
                if (open) showInSplit();
                else openFrom(livePill);
            }
        }
        syncPreview();
    }

    private boolean canShowLiveMap() {
        if (!hasInteractiveGps || !liveMode || reverseSharing
                || standbyRoot != null && standbyRoot.getVisibility() == View.VISIBLE
                || sessionSocket == null || !sessionSocket.isOpen()) return false;
        phoneScreen.frameRect(frameTmp);
        return frameTmp.width() >= 80 * density;
    }

    void positionLivePill() {
        if (livePill == null || livePill.getVisibility() != View.VISIBLE) return;
        phoneScreen.frameRect(frameTmp);
        if (frameTmp.isEmpty() || frameTmp.width() < 80 * density) {
            livePill.setVisibility(View.GONE);
            return;
        }
        int maxW = Math.round(Math.min(frameTmp.width(), 136f * density));
        int pillH = Math.round(Math.max(26f * density, Math.min(32f * density, frameTmp.height() * 0.046f)));
        livePill.setMinimumWidth(Math.round(58f * density));
        livePill.measure(
                View.MeasureSpec.makeMeasureSpec(maxW, View.MeasureSpec.AT_MOST),
                View.MeasureSpec.makeMeasureSpec(pillH, View.MeasureSpec.EXACTLY));
        int w = livePill.getMeasuredWidth();
        ViewGroup.LayoutParams lp = livePill.getLayoutParams();
        if (lp.width != w || lp.height != pillH) {
            lp.width = w;
            lp.height = pillH;
            livePill.setLayoutParams(lp);
        }
        int top = context.getResources().getDimensionPixelSize(R.dimen.phoneTopPadding);
        WindowInsets insets = root.getRootWindowInsets();
        DisplayCutout cutout = insets != null ? insets.getDisplayCutout() : null;
        if (cutout != null) top = Math.max(top, cutout.getSafeInsetTop());
        livePill.setY(top);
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
        // The adjacent driving panel already carries the turn, distance and following maneuver.
        if (current != null && dashboard.getVisibility() == View.VISIBLE) {
            standbyText = "Navigation".equals(standbyText) ? "Open map" : "View route";
        }
        if (standbyPillText != null && !standbyText.contentEquals(standbyPillText.getText())) {
            standbyPillText.setText(standbyText);
        }
        if (livePillText != null && !liveText.contentEquals(livePillText.getText())) {
            livePillText.setText(liveText);
            if (livePill != null && livePill.getVisibility() == View.VISIBLE) positionLivePill();
        }
    }

    private void redrawMap() {
        if (map != null) map.invalidate();
        else preview.invalidate();
    }

    private void pausePreview() {
        previewOwner = null;
        link.removeCallbacks(previewPoll);
        preview.pause();
    }

    private boolean canPreview() {
        android.content.res.Configuration config = context.getResources().getConfiguration();
        return hasInteractiveGps && !liveMode && !controlsOpen && !reverseSharing
                && sessionSocket != null && sessionSocket.isOpen() && roads != null
                && reading != null && reading.direct >= 0 && dashboard.isShown()
                && config.screenHeightDp >= 750 * Math.max(1, config.fontScale);
    }

    private void syncPreview() {
        if (open) return; // Share the sheet's fixes until its return animation finishes.
        boolean allowed = canPreview();
        WsClient next = allowed ? sessionSocket : null;
        if (next != previewOwner) {
            if (previewOwner != null) preview.clear();
            pausePreview();
            previewOwner = next;
            if (next != null) previewPoll.run();
        }
        if (!allowed) preview.clear();
    }

    private final Runnable previewPoll = new Runnable() {
        public void run() {
            WsClient owner = previewOwner;
            if (owner == null || !owner.isOpen() || roads == null || open) return;
            String request = roads.request(preview.world, !tiles.hasTiles());
            sender.execute(() -> {
                if (owner == previewOwner) owner.sendText(request);
            });
            link.postDelayed(this, 500);
        }
    };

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

    private GpsMapProjection.World lot;
    private String lotName;
    private long lotDeadline;
    private boolean cardPinPreview;

    private boolean dockReady() {
        // The game can have its handset open while this companion is on standby.
        return hasInteractiveGps && !reverseSharing
                && sessionSocket != null && sessionSocket.isOpen();
    }

    void previewLot(GpsMapProjection.World point, String name) {
        previewFromStandby(point, name, false);
    }

    void previewCardPin(GpsMapProjection.World point, String name) {
        previewFromStandby(point, name, true);
    }

    private void previewFromStandby(GpsMapProjection.World point, String name, boolean readOnly) {
        if (open || !link.isShown() || !dockReady()) {
            message("GPS unavailable");
            return;
        }
        openFrom(link);
        if (open) {
            lot = point;
            lotName = name;
            cardPinPreview = readOnly;
            lotDeadline = PhoneSound.nowMs() + 5000;
        }
    }

    private void openFrom(View sourcePill) {
        if (sessionSocket == null || !sessionSocket.isOpen() || open) return;
        if (roads == null) roads = new GpsRoads();
        active = sessionSocket;
        lastSourcePill = sourcePill;
        miles = prefs.getBoolean("drive_miles", false);
        open = true;
        closing = false;
        pausePreview();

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

        // Capture the source before hiding the live capsule or losing its measured bounds.
        captureRect(sourcePill, sourceRect);
        if (livePill != null) livePill.setVisibility(View.GONE);
        lost();
        computeTargetRect(targetRect);
        sheet.setVisibility(View.VISIBLE);
        if (canShowLiveMap() && split.available()) {
            offeredWideMap = true;
            showInSplit();
        } else {
            applyCockpitLayout();
            drawExpansion(0);
            animateMorph(false);
        }
        poll.run();
    }

    private void showInSplit() {
        if (morphAnim != null) {
            morphAnim.cancel();
            morphAnim = null;
        }
        drawExpansion(1);
        morphRect.setEmpty();
        sheet.invalidateOutline();
        sheet.blockInput(false);
        sheet.setEdgeReturn(false);
        phoneScreen.setImportantForAccessibility(savedStreamA11y);
        split.setActiveAnimated(true);
        applyCockpitLayout();
    }

    void closeAnimated() {
        if (!open || closing) return;
        if (split.isActive()) {
            closing = true;
            if (onVoiceStop != null) onVoiceStop.run();
            split.animateExit(this::closeImmediate);
            return;
        }
        closing = true;
        if (onVoiceStop != null) onVoiceStop.run();
        if (lastSourcePill != null && lastSourcePill.isShown()) captureRect(lastSourcePill, sourceRect);
        computeTargetRect(targetRect);
        animateMorph(true);
    }

    // Animate one continuous value. Interactive dismissal and Back during
    // opening both resume at the current shape instead of jumping to full size.
    private void drawExpansion(float t) {
        expansion = t;
        float rest = 1f-t;
        morphRect.set(
                Math.round(sourceRect.left * rest), Math.round(sourceRect.top * rest),
                Math.round(sourceRect.right * rest + targetRect.right * t),
                Math.round(sourceRect.bottom * rest + targetRect.bottom * t));
        morphCorner = rest * Math.min(32f * density, sourceRect.height()/2f);
        View content = sheet.getChildAt(0);
        float scale = 1f - rest * .28f;
        content.setScaleX(scale);
        content.setScaleY(scale);
        content.setTranslationX(rest * (sourceRect.exactCenterX() - targetRect.exactCenterX()));
        content.setTranslationY(rest * (sourceRect.exactCenterY() - targetRect.exactCenterY()));
        content.setAlpha(Math.max(0, Math.min(1, (t-.10f)/.62f)));
        sheet.invalidateOutline();
    }

    private void animateMorph(boolean collapse) {
        if (morphAnim != null) morphAnim.cancel();
        sheet.blockInput(true);
        float end = collapse ? 0 : 1;
        morphAnim = ValueAnimator.ofFloat(expansion, end);
        morphAnim.setDuration(Math.round((collapse ? 305 : MORPH_MS)
                * Math.sqrt(Math.abs(end-expansion))));
        morphAnim.setInterpolator(MORPH_EASE);
        morphAnim.addUpdateListener(a -> drawExpansion((float)a.getAnimatedValue()));
        morphAnim.addListener(new AnimatorListenerAdapter() {
            private boolean cancelled;
            @Override public void onAnimationCancel(Animator animation) { cancelled = true; }
            @Override public void onAnimationEnd(Animator animation) {
                if (cancelled) return;
                morphAnim = null;
                morphRect.setEmpty();
                sheet.invalidateOutline();
                sheet.blockInput(false);
                if (collapse) closeImmediate();
            }
        });
        morphAnim.start();
    }

    private void closeImmediate() {
        lot = null;
        turnHaptics.clear();
        if (!open) return;
        if (morphAnim != null) {
            morphAnim.cancel();
            morphAnim = null;
        }
        if (roads != null && !canPreview()) roads.pause();
        background.pause();
        active = null;
        editGeneration++;
        open = false;
        if (onVoiceStop != null) onVoiceStop.run();
        closing = false;
        link.removeCallbacks(poll);
        link.removeCallbacks(expire);
        if (alert != null) alert.dismiss();
        alert = null;
        resetPlaces();
        if (map != null) {
            map.cancelLongPress();
            FrameLayout canvasHost = sheet.findViewById(R.id.gpsCanvas);
            canvasHost.removeView(map);
            map = null;
        }
        sheet.setVisibility(View.GONE);
        split.setActive(false);
        sheet.setEdgeReturn(true);
        morphRect.setEmpty();
        sheet.invalidateOutline();
        if (standbyRoot != null) standbyRoot.setImportantForAccessibility(savedStandbyA11y);
        phoneScreen.setImportantForAccessibility(savedStreamA11y);
        pinTracker.clear();
        pinResetPending = false;
        voice(false);
        notifyAlertHostIfChanged();
        updatePillVisibility();
    }

    private void voice(boolean enabled) {
        if (voice != null) voice.close();
        pinTracker.clear();
        pinResetPending = false;
        voice = enabled ? new GpsVoice(context, miles) : null;
        if (enabled) message("Voice on · Drive toward a turn for directions");
    }

    private void guidance(String title, String detail, int icon, boolean reflect, float angle) {
        if (!title.contentEquals(heading.getText())) heading.setText(title);
        if (!detail.contentEquals(instruction.getText())) instruction.setText(detail);
        if (icon != guidanceIcon) {
            guidanceIcon = icon;
            direction.setImageResource(icon);
            direction.setAlpha(0.25f);
            direction.animate().alpha(1f).setDuration(180).start();
        }
        direction.setScaleX(reflect ? -1f : 1f);
        direction.setRotation(angle);
        cockpitPane.updateTelemetry(reading, miles, title, detail, icon, reflect, angle);
    }

    private void showDirections(Handset.Drive current) {
        reading = current;
        updatePillLabels(current);
        syncPreview();
        if (!open || map == null) return;
        map.updateReadout();
        if (!map.fresh()) {
            if (voice != null) voice.interrupt();
            if (map.plan != null && map.plan.visible(PhoneSound.nowMs()))
                guidance("GPS interrupted", "Last known position · Retrying…", R.drawable.gps_ic_pin, false, 0);
            else guidance("Navigation", "Waiting for the game…", R.drawable.gps_ic_pin, false, 0);
            return;
        }
        if ("loading".equals(lastTpState)) {
            if (voice != null) voice.interrupt();
            guidance("Teleporting", "Loading terrain…", R.drawable.gps_ic_pin, false, 0);
            return;
        }
        boolean reset = !map.pin || pinResetPending;
        if (voice != null) voice.update(map.pin ? current : null, reset);
        if (reset) turnHaptics.clear();
        if (map.pin && !closing && sheet.hasWindowFocus()) {
            HapticPattern.Cue cue = HapticPattern.forNavigation(turnHaptics.next(current, PhoneSound.nowMs()));
            if (cue != null) HapticPlayer.get(context).play(cue);
        }
        pinResetPending = false;
        if (map.cardPin != null && map.browsed && !map.fullMap) {
            guidance(map.cardPinName, "Card location preview", R.drawable.gps_ic_pin, false, 0);
            return;
        }
        if (map.fullMap && !map.pin) {
            guidance("Full map", map.mapSetup ? GpsBackground.MAP_SETUP : "Pinch to zoom or drag to explore",
                    R.drawable.gps_ic_overview, false, 0);
            return;
        }
        Handset.Drive.Display d = current == null ? null : new Handset.Drive.Display(current, miles);
        if (d == null || d.symbol == Handset.Drive.Display.Symbol.PIN || !map.pin) {
            String hint = teleportAllowed() ? "Tap to pin · Hold to teleport" : "Tap the map to set a waypoint";
            String detail = map.plan.readOnly ? "Waypoint editing paused" : map.pin ? "Tap to move the pin" : hint;
            guidance(map.pin ? "Waypoint active" : "Navigation", detail, R.drawable.gps_ic_pin, false, 0);
            return;
        }
        int icon;
        switch (d.symbol) {
            case TURN: icon = R.drawable.gps_ic_turn; break;
            case KEEP: icon = R.drawable.gps_ic_keep; break;
            case U_TURN: icon = R.drawable.gps_ic_uturn; break;
            case ARRIVED: icon = R.drawable.gps_ic_arrived; break;
            default: icon = R.drawable.gps_ic_route;
        }
        boolean bearing = d.symbol == Handset.Drive.Display.Symbol.BEARING;
        boolean arrived = d.symbol == Handset.Drive.Display.Symbol.ARRIVED;
        String detail = d.detail;
        if (detail.startsWith("Then ") && current.road > 0)
            detail += " · " + Handset.Drive.range(current.road, miles) + " remaining";
        int minutes = GpsPlan.minutes(current.road, current.speed);
        if (!arrived && minutes > 0) {
            String eta = android.text.format.DateFormat.getTimeFormat(context)
                    .format(new java.util.Date(System.currentTimeMillis() + minutes * 60000L));
            detail = "≈ " + minutes + " min · ETA " + eta + " · " + detail;
        }
        guidance(arrived ? d.heading : d.heading + " · " + d.distance, detail, icon,
                !bearing && d.bearing < 0, bearing ? (float) d.bearing : 0);
    }

    private boolean teleportAllowed() {
        return prefs.getBoolean(PREF_TELEPORT, false);
    }

    void receive(WsClient owner, JSONObject value, long started) {
        if (!owner.isOpen()) return;
        GpsPlan sample = new GpsPlan(value.optLong("revision", 0), started, value.optLong("ttl_ms", 0),
                value.has("read_only") && !Boolean.FALSE.equals(value.opt("read_only")));
        if (!open) {
            if (owner == previewOwner && roads != null) preview.update(value, sample, roads);
            return;
        }
        if (active != owner || map == null) return;
        long now = PhoneSound.nowMs();
        GpsPlan previous = map.plan;
        boolean cancel = previous != null && (!previous.fresh(now) || sample.readOnly && !previous.readOnly);
        map.plan = GpsPlan.receive(previous, sample, now);
        if (map.plan != sample) {
            lost();
            return;
        }
        // A stalled UI thread may deliver recovery before the old expiry callback.
        if (cancel) cancelEdits();
        String tpState = value.optString("teleport_state", "");
        if (!tpState.equals(lastTpState)) {
            lastTpState = tpState;
            if ("done".equals(tpState)) message("Teleported");
            else if ("cancelled".equals(tpState)) message("Teleport cancelled");
        }
        map.update(value);
        enableControls(true);
        // Lay out the destination card before shrinking the sheet into it. Both
        // views use one immutable path and the same expiry, with no extra requests.
        if (map.pin && map.fresh() && canPreview())
            preview.show(roads, map.world, map.pinX, map.pinY, map.route, map.heading, sample);
        else preview.clear();
        updateDestinations(map.pin && !sample.readOnly);
        if (lot != null && !closing) {
            if (now >= lotDeadline) {
                lot = null;
                message(cardPinPreview ? "Location unavailable. Choose the card again."
                        : "Location unavailable. Choose the garage again.");
            } else if (map.world != null) {
                int x = (int)Math.round(lot.east - map.world.east);
                int y = (int)Math.round(lot.north - map.world.north);
                if (cardPinPreview) map.showCardPin(lot, lotName, x, y);
                else if (canEdit()) confirm(sample.select(x,y,now),lotName);
                lot = null;
            }
        }
        link.removeCallbacks(expire);
        link.postDelayed(expire, sample.nextTransition(now));
        showDirections(reading);
    }

    private void cancelEdits() {
        editGeneration++;
        if (alert != null) alert.dismiss();
        alert = null;
        dismissPoint(false);
        map.cancelLongPress();
        map.longPressed = true; // Never finish a gesture begun before the interruption.
    }

    private void enableControls(boolean enabled) {
        sheet.findViewById(R.id.gpsVoice).setEnabled(enabled);
        sheet.findViewById(R.id.gpsMap).setEnabled(enabled);
        sheet.findViewById(R.id.gpsIn).setEnabled(enabled);
        sheet.findViewById(R.id.gpsOut).setEnabled(enabled && (map == null || !map.fullMap));
        sheet.findViewById(R.id.gpsRail).setAlpha(enabled ? 1f : .45f);
        sheet.findViewById(R.id.gpsDock).setAlpha(enabled ? 1f : .55f);
    }

    private void lost() {
        if (map == null) return;
        long now = PhoneSound.nowMs();
        link.removeCallbacks(expire);
        map.plan = GpsPlan.receive(map.plan, null, now);
        if (map.plan != null) {
            background.interrupt();
            preview.refresh();
            link.postDelayed(expire, map.plan.nextTransition(now));
        } else {
            background.pause();
            map.position(null);
        }
        cancelEdits();
        resetPlaces();
        enableControls(false);
        map.followControls();
        map.invalidate();
        showDirections(reading);
    }

    private boolean canEdit() {
        if (map == null || !map.fresh()) return false;
        if (!map.plan.readOnly) return true;
        message("Waypoint editing is paused in the game. Try again shortly.");
        return false;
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
        if (!canEdit() || isTeleport && !teleportAllowed()) return;
        GpsPlan approval = map.plan;
        long generation = editGeneration;
        if (isTeleport) {
            lastTpState = "loading";
            guidance("Teleporting", "Loading terrain…", R.drawable.gps_ic_pin, false, 0);
        }
        sender.execute(() -> {
            long now = PhoneSound.nowMs();
            String json = change.json(now);
            if (owner != active || generation != editGeneration) return;
            if (!approval.writable(now) || json == null || owner.sendText(json) != WsClient.Delivery.SENT) {
                link.post(() -> stale(owner));
            }
        });
    }

    private void confirm(GpsPlan.Change change, String title) {
        confirm(change, title, map == null ? null : map.world);
    }

    private void confirm(GpsPlan.Change change, String title, GpsMapProjection.World fix) {
        if (change == null || map == null || !map.fresh()) { stale(active); return; }
        String distance = Handset.Drive.range(Math.hypot(change.x, change.y), miles);
        String bearing = Handset.direction(Math.toDegrees(Math.atan2(change.x, change.y)));
        String detail = distance + " " + bearing + (map.pin ? " · Replace waypoint" : " · Game waypoint");
        pendingPoint = change;
        selectedWorld = change.clear || fix == null ? null : GpsMapProjection.World.at(
                fix.east + change.x, fix.north + change.y);
        sheet.findViewById(R.id.gpsSave).setVisibility(selectedWorld == null ? View.GONE : View.VISIBLE);
        link.removeCallbacks(expirePoint);
        link.postDelayed(expirePoint, change.remaining(PhoneSound.nowMs()));
        places.showWaypoint(change.clear ? "Remove waypoint?" : title,
                change.clear ? "This also clears the pin in the game." : detail, change.clear);
        map.preview(change.clear ? null : change);
    }

    private boolean dismissPoint(boolean animate) {
        if (pendingPoint == null) return false;
        pendingPoint = null;
        link.removeCallbacks(expirePoint);
        places.hideWaypoint(animate);
        if (map != null) map.preview(null);
        return true;
    }

    private void confirmTeleport(GpsPlan originPlan, int x, int y, String title) {
        if (!teleportAllowed() || originPlan == null || map == null || !map.fresh()) return;
        dismissPoint(true);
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

    private final class Place implements GpsPlaces.Entry {
        private final GpsMapProjection.World fix = map.world;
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

        boolean mission() {
            return title.equalsIgnoreCase("Mission") || sprite.contains("mission") || sprite.contains("objective");
        }
        @Override public String name() { return mission() ? "◆ " + title : title; }
        @Override public String keywords() {
            return title + " " + sprite + (mission() ? " mission objective" : title.startsWith("★") ? " saved favourite" : "");
        }

        @Override public boolean sameRow(GpsPlaces.Entry other) {
            if (!(other instanceof Place)) return false;
            Place row = (Place) other;
            return title.equals(row.title) && x == row.x && y == row.y && sprite.equals(row.sprite)
                    && plateColor == row.plateColor && glyphColor == row.glyphColor && shape == row.shape;
        }

        @Override public Drawable icon(int pixels) {
            return icons.createRowIcon(title, sprite, plateColor, glyphColor, shape, pixels);
        }

        @Override public String subtitle() {
            String dir = Handset.direction(Math.toDegrees(Math.atan2(x, y)));
            return dir + " · " + Handset.Drive.range(Math.hypot(x, y), miles);
        }

        @Override public boolean select(boolean longPress) {
            if (map == null || !map.fresh()) return false;
            if (!canEdit()) return true;
            if (longPress) {
                if (!teleportAllowed()) return false;
                confirmTeleport(origin, x, y, title);
            } else {
                confirm(origin.select(x, y, PhoneSound.nowMs()), title, fix);
            }
            return true;
        }
    }

    boolean dismissPlaces() { return dismissPoint(true) || places.dismiss(); }
    private void resetPlaces() {
        dismissPoint(false);
        places.reset();
    }

    /** Renders in-game map tiles and local POI glyphs with pan, pinch zoom, and long-press teleport. */
    private final class MapView extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final DashPathEffect dash = new DashPathEffect(new float[]{5 * density, 5 * density}, 0);
        private final Path path = new Path();
        private final GpsPlan.Labels labels = new GpsPlan.Labels();
        private final float unit = density;
        private final ScaleGestureDetector pinch;
        private float widthMetres = background.fit(1200), heading;
        private float panX, panY;
        private final GpsMapProjection.Course course = new GpsMapProjection.Course();
        private ValueAnimator steering;
        private boolean following, browsed;
        private GpsPlan.Change pendingPin;
        private GpsMapProjection.World cardPin;
        private String cardPinName;
        private float angleTarget = Float.NaN, offsetTarget;
        private ValueAnimator motion;
        private float zoomTarget = widthMetres;
        private GpsMapProjection.World world;
        private GpsMapProjection.Bounds bounds;
        private boolean fullMap, mapSetup;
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
                    HapticPlayer.feedback(MapView.this, HapticFeedbackConstants.LONG_PRESS);
                    invalidate();
                    selectForTeleport(pressX, pressY);
                }
            }
        };

        MapView(Context context) {
            super(context);
            setContentDescription("North-up in-game map. Tap to set waypoint, drag to pan, pinch to zoom.");
            setBackgroundColor(0xff151f2c);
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

        @Override protected void onDetachedFromWindow() {
            if (motion != null) motion.cancel();
            if (steering != null) steering.cancel();
            super.onDetachedFromWindow();
        }

        void preview(GpsPlan.Change change) {
            pendingPin = change != null && "set".equals(change.action) ? change : null;
            invalidate();
        }

        void showCardPin(GpsMapProjection.World point, String name, int x, int y) {
            cardPin = point;
            cardPinName = name;
            browsed = true;
            following = false;
            followControls();
            steer();
            animateTo(widthMetres, x, y);
        }

        private void followControls() {
            updateReadout();
            boolean offerFollow = pin && (!browsed || fullMap);
            FruitMotion.animateVisibility(recenterBtn, browsed && !offerFollow && fresh(), 10f, 240, 160);
            FruitMotion.animateVisibility(followButton, offerFollow && fresh(), 10f, 240, 160);
            followButton.setImageResource(following ? R.drawable.gps_ic_overview : R.drawable.gps_ic_follow);
            followButton.setContentDescription(following ? "Route overview" : "Follow route");
            View zoomOut = sheet.findViewById(R.id.gpsOut);
            zoomOut.setEnabled(fresh() && !fullMap);
            zoomOut.setAlpha(fullMap ? .45f : 1f);
        }

        private void steer() {
            if (browsed && !fullMap) return;
            float to = GpsMapProjection.Course.nearest(course.degrees, following ? heading : 0);
            float offset = following ? getHeight() * (getHeight() > getWidth() ? .155f : .09f) : 0;
            if (to == angleTarget && offset == offsetTarget) return;
            angleTarget = to;
            offsetTarget = offset;
            if (steering != null) steering.cancel();
            float from = course.degrees, before = course.ahead;
            steering = ValueAnimator.ofFloat(0f, 1f);
            steering.setDuration(370);
            steering.setInterpolator(MORPH_EASE);
            steering.addUpdateListener(a -> {
                float k = (float)a.getAnimatedValue();
                course.set(k == 1f && !following ? 0 : from + (to-from)*k, before + (offset-before)*k);
                north.setRotation(-course.degrees);
                invalidate();
            });
            steering.start();
        }

        private boolean manualZoom;
        private float followWidth() {
            return GpsPlan.span(reading == null ? -1 : reading.speed);
        }

        void recenter() {
            manualZoom = false;
            float localWidth = fullMap ? background.fit(1200) : widthMetres;
            leaveFullMap();
            browsed = false;
            following = pin;
            followControls();
            steer();
            animateTo(following ? followWidth() : localWidth, 0, 0);
        }

        void toggleFollow() {
            if (!following) {
                recenter();
                return;
            }
            following = false;
            float left = Math.min(0, pinX), right = Math.max(0, pinX);
            float low = Math.min(0, pinY), high = Math.max(0, pinY);
            for (int i = 0; i < route.length; i += 2) {
                left = Math.min(left, route[i]);
                right = Math.max(right, route[i]);
                low = Math.min(low, route[i+1]);
                high = Math.max(high, route[i+1]);
            }
            float span = Math.max((right-left)/(.63f*getWidth()), (high-low)/(.56f*getHeight()));
            float metres = span * Math.min(getWidth(), getHeight());
            animateTo(Math.min(GpsMapProjection.LEGACY_ZOOM_OUT, Math.max(620, metres)), (left+right)/2, (low+high)/2);
            followControls();
            steer();
        }

        void fitMap() {
            if (fullMap && background.hasImage()) {
                recenter();
                return;
            }
            if (motion != null) motion.cancel();
            widthMetres = zoomTarget = background.fit(widthMetres);
            updateScale();
            invalidate();
        }

        private float widest() {
            return bounds == null ? GpsMapProjection.LEGACY_ZOOM_OUT : bounds.fit(getWidth(), getHeight(), unit);
        }

        private float centerX() { return (float)(bounds.centerX() - world.east); }
        private float centerY() { return (float)(bounds.centerY() - world.north); }

        void showFullMap() {
            if (fullMap || !fresh() || bounds == null || world == null) return;
            cancelLongPress();
            dismissPoint(true);
            fullMap = browsed = true;
            following = false;
            followControls();
            steer();
            animateTo(widest(), centerX(), centerY());
            if (!pin) showDirections(reading);
        }

        private void leaveFullMap() {
            if (!fullMap) return;
            fullMap = false;
            followControls();
            if (!pin && fresh()) showDirections(reading);
        }

        private void frameWorld() {
            if (!fullMap || world == null || bounds == null) return;
            widthMetres = zoomTarget = widest();
            panX = centerX();
            panY = centerY();
            updateScale();
        }

        void zoomStep(float by) {
            manualZoom = true;
            float target = zoomTarget * by;
            if (bounds != null && by > 1f && target >= Math.min(widest(), GpsMapProjection.LEGACY_ZOOM_OUT)) {
                showFullMap();
                return;
            }
            if (fullMap) target = Math.min(target, GpsMapProjection.LEGACY_ZOOM_OUT / 2f);
            leaveFullMap();
            animateTo(Math.max(GpsMapProjection.MIN, Math.min(widest(), target)), panX, panY);
        }

        private void animateTo(float targetWidth, float x, float y) {
            if (motion != null) motion.cancel();
            zoomTarget = targetWidth;
            float fromWidth = widthMetres, fromX = panX, fromY = panY;
            motion = ValueAnimator.ofFloat(0f, 1f);
            motion.setDuration(200);
            motion.setInterpolator(MORPH_EASE);
            motion.addUpdateListener(animation -> {
                float progress = animation.getAnimatedFraction();
                widthMetres = fromWidth + (targetWidth - fromWidth) * progress;
                panX = fromX + (x - fromX) * progress;
                panY = fromY + (y - fromY) * progress;
                if (progress == 1f) frameWorld();
                updateScale();
                invalidate();
            });
            motion.start();
        }

        void zoom(float by) {
            manualZoom = true;
            float target = widthMetres * by;
            if (bounds != null && by >= 1f && (fullMap || target >= widest())) {
                showFullMap();
                return;
            }
            if (motion != null) motion.cancel();
            leaveFullMap();
            widthMetres = zoomTarget = Math.max(GpsMapProjection.MIN, Math.min(widest(), target));
            updateScale();
            invalidate();
        }

        @Override protected void onSizeChanged(int w, int h, int oldW, int oldH) {
            if (fullMap) {
                if (motion != null) motion.cancel();
                frameWorld();
            }
            if (following) steer();
            updateScale();
        }

        private void updateScale() {
            if (getWidth() == 0 || getHeight() == 0) return;
            String label = "↔ " + Handset.Drive.range(scale() * getWidth(), miles);
            if (!label.contentEquals(scaleLabel.getText())) scaleLabel.setText(label);
        }

        private float scale() {
            return widthMetres / Math.max(1, Math.min(getWidth(), getHeight()));
        }

        boolean fresh() { return plan != null && plan.fresh(PhoneSound.nowMs()); }

        void position(GpsMapProjection.World fix) {
            world = fix;
            String label = fix == null ? "" : fix.label();
            if (!label.contentEquals(worldLabel.getText())) worldLabel.setText(label);
        }

        private void updateReadout() {
            boolean speed = following && !browsed && fresh() && pin && reading != null && reading.speed >= 0;
            worldLabel.setVisibility(!speed && world != null && fresh() ? VISIBLE : GONE);
            speedLabel.setVisibility(speed ? VISIBLE : GONE);
            if (speed) {
                Handset.Drive.Display display = new Handset.Drive.Display(reading, miles);
                String value = display.speed + " " + display.units;
                if (!value.contentEquals(speedLabel.getText())) speedLabel.setText(value);
            }
        }

        @Override public boolean onTouchEvent(MotionEvent event) {
            if (!fresh()) return true;
            pinch.onTouchEvent(event);
            int action = event.getActionMasked();
            float slop = 10f * unit;
            switch (action) {
                case MotionEvent.ACTION_DOWN:
                    if (motion != null) motion.cancel();
                    frameWorld();
                    zoomTarget = widthMetres;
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
                    pinching = true;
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
                        leaveFullMap();
                        if (!browsed) {
                            browsed = true;
                            if (steering != null) steering.cancel();
                            angleTarget = Float.NaN;
                            followControls();
                        }
                        float x = panX - course.inverseX(dx, dy + course.ahead) * sc;
                        float y = panY + course.inverseY(dx, dy + course.ahead) * sc;
                        if (bounds != null && world != null) {
                            panX = GpsMapProjection.pan(x, world.east, bounds.west, bounds.east);
                            panY = GpsMapProjection.pan(y, world.north, bounds.south, bounds.north);
                        } else {
                            panX = Math.max(-12000f, Math.min(12000f, x));
                            panY = Math.max(-12000f, Math.min(12000f, y));
                        }
                        invalidate();
                    }
                    lastX = event.getX();
                    lastY = event.getY();
                    return true;
                case MotionEvent.ACTION_UP:
                    cancelLongPress();
                    if (!dragging && !pinching && !longPressed
                            && event.getEventTime() - event.getDownTime() < LONG_PRESS_MS) {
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

        void update(JSONObject value) {
            updateScale();
            position(GpsRoute.position(value));
            bounds = world == null ? null : GpsRoute.bounds(value);
            mapSetup = Boolean.TRUE.equals(value.opt("map_setup"));
            if (fullMap && bounds == null) recenter();
            if (motion == null || !motion.isRunning()) frameWorld();
            String origin = value.optString("origin", "");
            long mapRev = value.optLong("map_rev", 0);
            tiles.update(origin, value.optLong("tile_rev", mapRev), value.optBoolean("has_tiles", false));
            roads.update(value, world);
            heading = value.optInt("heading", 0);
            JSONArray target = value.optJSONArray("pin");
            boolean hadPin = pin;
            pin = target != null && target.length() == 2;
            if (pin) {
                pinX = target.optInt(0);
                pinY = target.optInt(1);
            }
            JSONArray offset = value.optJSONArray("offset");
            boolean hasOffset = offset != null && offset.length() == 2;
            boolean replaced = pinTracker.resetNeeded(origin, pin, hasOffset,
                    hasOffset ? offset.optInt(0) : 0, hasOffset ? offset.optInt(1) : 0, pinX, pinY);
            if (replaced) {
                pinResetPending = true;
                reading = null;
            }
            route = GpsRoute.path(value);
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
            // Wait for the title's waypoint. An unconfirmed tap cannot start guidance.
            if (pin && (!hadPin || replaced)) recenter();
            else if (following && pin && !manualZoom && !browsed && reading != null
                    && reading.speed >= 0 && Math.abs(zoomTarget - followWidth()) > 100
                    && (motion == null || !motion.isRunning())) animateTo(followWidth(), 0, 0);
            else if (hadPin && !pin && !fullMap) {
                browsed = following = false;
                animateTo(background.fit(1200), 0, 0);
            }
            followControls();
            steer();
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
            // A full-size blip's hit area can span over a kilometre in overview.
            float best = (overview() ? 7 : 20) * unit;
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
            if (!canEdit()) return;
            float dx = x - getWidth()/2f, dy = y - getHeight()/2f;
            x = getWidth()/2f + course.inverseX(dx, dy);
            y = getHeight()/2f + course.inverseY(dx, dy);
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
            if (!canEdit()) return;
            float dx = x - getWidth()/2f, dy = y - getHeight()/2f;
            x = getWidth()/2f + course.inverseX(dx, dy);
            y = getHeight()/2f + course.inverseY(dx, dy);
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

        private boolean overview() {
            return !following && (fullMap || widthMetres >= 4800f);
        }

        private void drawBackdrop(Canvas c, float spanX, float spanY, float scale, boolean overview) {
            double east = world.east + panX, north = world.north + panY;
            boolean coast = overview && bounds != null;
            if (coast) {
                // Match the host's deep water. Leave missing or pending geometry
                // inside the host's land bounds on the neutral grid.
                c.drawColor(0xff4aa4c2);
                c.save();
                c.clipRect((float)((bounds.west - east) / scale), (float)((north - bounds.north) / scale),
                        (float)((bounds.east - east) / scale), (float)((north - bounds.south) / scale));
            }
            tiles.backdrop(c, east, north, spanX, spanY, scale);
            if (coast) c.restore();
        }

        private void drawLandmarks(Canvas c, float scale) {
            // Give higher game layers first choice of space. Keep the original
            // location and plate colour, with the route and pins painted above.
            paint.setStyle(Paint.Style.FILL);
            for (int i = sortedByLayer.size() - 1; i >= 0; i--) {
                Place item = sortedByLayer.get(i);
                int look = GpsIcons.lookAtZoom(scale, item.smallBelow, item.hiddenBelow);
                if (look == 0) continue;
                float px = (item.x - panX) / scale, py = (panY - item.y) / scale;
                if (!labels.landmark(course.x(px, py), course.y(px, py))) continue;
                float x = item.x / scale, y = -item.y / scale;
                float radius = (look == 1 ? 1.8f : 2.7f) * unit;
                paint.setColor(0xd5192938);
                c.drawCircle(x, y, radius + unit, paint);
                paint.setColor(item.plateColor);
                c.drawCircle(x, y, radius, paint);
            }
        }

        private void drawLocalPlaces(Canvas c, float scale, float w, float h) {
            // Keep all labels and POIs upright at every heading.
            // Draw bundled original POI icons sorted by layer, with exact plates and zoom visibility.
            for (Place item : sortedByLayer) {
                float px = (item.x-panX)/scale, py = (panY-item.y)/scale;
                float vx = course.x(px,py), vy = course.y(px,py);
                float sx = vx, sy = vy;
                if (Math.abs(vx) > w + 28 * unit || Math.abs(vy) > h + 28 * unit) continue;
                int look = GpsIcons.lookAtZoom(scale, item.smallBelow, item.hiddenBelow);
                if (look == 0) continue;
                if (look == 1) {
                    icons.drawSmall(c, sx, sy, unit, item.plateColor);
                    labels.dot(vx, vy, 5);
                } else {
                    float iconSize = Math.max(18f, Math.min(34f, 24f * item.scale)) * unit;
                    icons.drawBlip(c, sx, sy, iconSize, item.title, item.sprite, item.plateColor,
                            item.glyphColor, item.shape, unit);
                    labels.dot(vx, vy, iconSize / (2f * unit) + 1);
                }
            }

            // Crisp non-overlapping labels for closest POIs.
            paint.setStyle(Paint.Style.FILL);
            paint.setTextSize(11.5f * unit);
            int names = 0;
            for (Place item : items) {
                float px = (item.x-panX)/scale, py = (panY-item.y)/scale;
                float vx = course.x(px,py), vy = course.y(px,py);
                float sx = vx, sy = vy;
                if (Math.abs(vx) > w || Math.abs(vy) > h) continue;
                if (GpsIcons.lookAtZoom(scale, item.smallBelow, item.hiddenBelow) < 2) continue;
                float tw = paint.measureText(item.title);
                float left = labels.place(vx, vy, tw, Math.max(9f, Math.min(17f, 12f * item.scale)));
                if (Float.isNaN(left)) continue;
                float drawLeft = left;
                paint.setColor(0xe519232e);
                c.drawRoundRect(drawLeft - 5 * unit, sy - 9 * unit,
                        drawLeft + tw + 5 * unit, sy + 9 * unit, 5 * unit, 5 * unit, paint);
                paint.setColor(0xfff4f1ff);
                c.drawText(item.title, drawLeft, sy + 4 * unit, paint);
                if (++names == 6) break;
            }
        }

        @Override protected void onDraw(Canvas c) {
            if (plan == null || !plan.visible(PhoneSound.nowMs())) return;
            float w = getWidth() / 2f, h = getHeight() / 2f, scale = scale();
            c.save();
            c.translate(w, h);
            c.save();
            c.translate(0, course.ahead);
            c.rotate(-course.degrees);
            float side = (float)Math.hypot(w, h + course.ahead);
            float spanX = course.degrees == 0 ? w : side;
            float spanY = course.degrees == 0 ? h + course.ahead : side;
            boolean tiled = world != null && tiles.hasTiles();
            boolean overview = overview();
            if (tiled) drawBackdrop(c, spanX, spanY, scale, overview);
            c.save();
            c.translate(-panX / scale, panY / scale);
            if (background.hasImage()) background.draw(c, scale);
            else roads.draw(c, world, scale);
            if (tiled) {
                // Roads and an aligned user map remain visible through transparent
                // or pending cells, even when neighbouring tiles have loaded.
                c.restore();
                tiles.draw(c, world.east + panX, world.north + panY, spanX, spanY, scale,
                        fullMap || widthMetres >= GpsMapProjection.LEGACY_ZOOM_OUT ? bounds : null);
                c.save();
                c.translate(-panX / scale, panY / scale);
            } else {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(unit);
                paint.setColor(0x68374960);
                float step = widthMetres / 4, grid = step / scale;
                float gx = world == null ? 0 : world.gridX(step, scale);
                float gy = world == null ? 0 : world.gridY(step, scale);
                for (float x = gx - grid * (1 + (float) Math.ceil((spanX + Math.abs(panX / scale)) / grid));
                     x <= spanX + Math.abs(panX / scale); x += grid)
                    c.drawLine(x, -spanY - Math.abs(panY / scale), x, spanY + Math.abs(panY / scale), paint);
                for (float y = gy - grid * (1 + (float) Math.ceil((spanY + Math.abs(panY / scale)) / grid));
                     y <= spanY + Math.abs(panY / scale); y += grid)
                    c.drawLine(-spanX - Math.abs(panX / scale), y, spanX + Math.abs(panX / scale), y, paint);
                paint.setColor(0x545b7898);
                for (int i = 1; i <= 2; i++) c.drawCircle(0, 0, grid * i, paint);
            }

            labels.reset(w, h, unit, course.x(-panX/scale, panY/scale), course.y(-panX/scale, panY/scale));
            if (overview) drawLandmarks(c, scale);
            if (pin) {
                paint.setStyle(Paint.Style.STROKE);
                path.reset();
                paint.setStrokeCap(Paint.Cap.ROUND);
                paint.setStrokeJoin(Paint.Join.ROUND);
                path.moveTo(0, 0);
                float lastRouteX = 0, lastRouteY = 0;
                for (int i = 0; i < route.length; i += 2) {
                    float rx = route[i] / scale, ry = -route[i + 1] / scale;
                    path.lineTo(rx, ry);
                    float x1 = lastRouteX - panX / scale, y1 = lastRouteY + panY / scale;
                    float x2 = rx - panX / scale, y2 = ry + panY / scale;
                    labels.route(course.x(x1,y1), course.y(x1,y1), course.x(x2,y2), course.y(x2,y2));
                    lastRouteX = rx;
                    lastRouteY = ry;
                }
                GpsRoute.trace(c, paint, path, dash, unit, lastRouteX, lastRouteY, pinX / scale, -pinY / scale);
                float px = (pinX-panX)/scale, py = (panY-pinY)/scale;
                labels.dot(course.x(px,py), course.y(px,py), 10);
            }
            c.restore(); // local pan
            c.restore(); // rotation and look-ahead
            if (!overview) drawLocalPlaces(c, scale, w, h);

            c.save();
            c.translate(0, course.ahead);
            c.rotate(-course.degrees);
            c.translate(-panX / scale, panY / scale);
            if (cardPin != null && world != null) {
                float x = (float) (cardPin.east - world.east) / scale;
                float y = (float) (world.north - cardPin.north) / scale;
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(0xff140f24);
                c.drawCircle(x, y, 10 * unit, paint);
                paint.setColor(0xff73f6d6);
                c.drawCircle(x, y, 7 * unit, paint);
            }
            if (pendingPin != null) {
                float x = pendingPin.x / scale, y = -pendingPin.y / scale;
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(0x55ff6485);
                c.drawCircle(x,y,23*unit,paint);
                paint.setColor(0xffffffff);
                c.drawCircle(x,y,10*unit,paint);
                paint.setColor(0xfffa4767);
                c.drawCircle(x,y,7*unit,paint);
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

            GpsRoute.marker(c, paint, path, unit, heading, pin);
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

            c.restore();
            if (!fresh()) c.drawColor(0x38071520);
        }
    }
}
