package com.gta6.ifruit;

import android.app.*;
import android.content.*;
import android.graphics.*;
import android.graphics.drawable.Icon;
import android.media.*;
import android.net.Uri;
import android.os.*;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Opt-in connected-device session. No video, game wake, or unscoped key injection. */
public final class HandsetService extends Service implements WsClient.Listener {
    private static final int LINK = 801, CALL = 802, MESSAGE = 803, DRIVE = 804;
    private static final String CONNECTION = "handset.link", CALLS = "handset.calls",
                                MESSAGES = "handset.messages", NAV = "handset.drive";
    static volatile boolean foreground, playingGameTone;
    private static volatile Handset.Drive drive;
    private static volatile long driveUntil;
    static Handset.Drive directions() {
        return now() < driveUntil ? drive : null;
    }
    private static long now() {
        return SystemClock.elapsedRealtime();
    }

    static void connect(Activity activity) {
        if (!Config.configured(activity) || Config.legacyQuery(activity)
                || !Config.handsetEnabled(activity)
                || !activity.getSystemService(NotificationManager.class).areNotificationsEnabled())
            return;
        try {
            activity.startForegroundService(new Intent(activity, HandsetService.class));
        } catch (IllegalStateException | SecurityException ignored) {
            android.widget.Toast
                    .makeText(
                            activity, "Android blocked background alerts", android.widget.Toast.LENGTH_LONG)
                    .show();
        }
    }

    // Only the service and its private call activity access this on the main thread.
    private static HandsetService ringing;
    static HandsetService incoming(String ticket) {
        HandsetService s = ringing;
        return s != null && Handset.showCall(ticket, s.nonce, now(), s.expiry, s.acted) ? s : null;
    }
    String displayName() { return caller; }
    Bitmap displayPhoto() { return picture; }
    boolean actionable() { return target != null; }
    void respond(String ticket, String cmd) {
        if (incoming(ticket) != this) return;
        if ("SILENCE".equals(cmd)) {
            acted = true;
            stopTone();
        } else if (actionable() && ("ANSWER".equals(cmd) || "DECLINE".equals(cmd))) {
            reply(cmd);
        }
    }

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ExecutorService writer = Executors.newSingleThreadExecutor();
    private final ExecutorService media = Executors.newSingleThreadExecutor();
    private final Handset.Dedup texts = new Handset.Dedup(), nativeTexts = new Handset.Dedup();
    private NotificationManager manager;
    private WsClient socket;
    private CompanionClient client;
    private volatile PhonePrompt target;
    private String key = "", nonce = "", caller = "", lastDrive = "";
    private long expiry, lastDriveUpdate;
    private Bitmap picture;
    // One in-memory portrait for a quick call transition. Never persist it.
    private String recentKey = "";
    private Bitmap recentPicture;
    private final LanRecovery lanRecovery = new LanRecovery();
    private final LiveUpdatePublisher liveUpdates = new LiveUpdatePublisher();
    private volatile PhonePrompt offerTarget;
    private int offerId;
    private String offerNonce = "";
    private long offerStartedMs, offerCountdownEndMs, offerHeartbeatUntil;
    private boolean offerActed;
    private int drivePeakMeters;
    private String driveNonce = "";
    private long pendingClearPinUntil;
    private final Runnable expireOffer = () -> {
        if (now() >= offerHeartbeatUntil || now() >= offerCountdownEndMs) {
            clearOffer();
            refreshLiveUpdate();
        }
    };
    private int disconnectCount;
    private int attempts;
    private long retryAt;
    private String portrait = "";
    private int tone;
    private MediaPlayer player;
    private boolean acted;
    private StoryCallController.Snapshot postedStory;
    private final StoryCallController.Listener storyListener = this::updateStoryCall;
    private final Runnable expire = () -> {
        if (now() >= expiry)
            endCall();
    };
    private final Runnable refreshDrive = this::refreshDriveNotice;
    private final SharedPreferences.OnSharedPreferenceChangeListener unitsChanged = (prefs, name) -> {
        if ("drive_miles".equals(name)) refreshDriveNotice();
    };
    private final Runnable clearDrive = () -> {
        if (now() >= driveUntil) {
            ui.removeCallbacks(refreshDrive);
            manager.cancel(DRIVE);
            drive = null;
            drivePeakMeters = 0;
            driveNonce = "";
            pendingClearPinUntil = 0L;
            lastDrive = "";
            refreshLiveUpdate();
        }
    };

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }

    @Override
    public void onCreate() {
        super.onCreate();
        manager = getSystemService(NotificationManager.class);
        channel(CONNECTION, "Connected PC", NotificationManager.IMPORTANCE_LOW);
        channel(CALLS, "Game calls", NotificationManager.IMPORTANCE_HIGH);
        channel(MESSAGES, "Game messages", NotificationManager.IMPORTANCE_HIGH);
        channel(NAV, "Driving", NotificationManager.IMPORTANCE_LOW);
        LiveUpdatePublisher.ensureChannel(manager);
        getSharedPreferences("ifruit", MODE_PRIVATE).registerOnSharedPreferenceChangeListener(unitsChanged);
        StoryCallController.get().init(this);
        StoryCallController.get().addListener(storyListener);
    }

    private void channel(String id, String title, int importance) {
        NotificationChannel c = new NotificationChannel(id, title, importance);
        c.setSound(null, null);
        c.enableVibration(false);
        c.setShowBadge(id.equals(MESSAGES));
        manager.createNotificationChannel(c);
    }

    private Notification.Builder card(String channel, String title, String body) {
        PendingIntent open = PendingIntent.getActivity(this, 0,
                new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this, channel)
                .setSmallIcon(R.drawable.ic_handset)
                .setContentIntent(open)
                .setContentTitle(title)
                .setContentText(body)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setOnlyAlertOnce(true)
                .setColor(0xff986bff)
                .setShowWhen(false);
    }

    private PendingIntent action(String name) {
        Intent intent = new Intent(this, HandsetService.class)
                                .setAction(name)
                                .setData(Uri.parse("ifruit-action://game/" + nonce));
        return PendingIntent.getService(this, 0, intent, PendingIntent.FLAG_IMMUTABLE);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String cmd = intent == null ? null : intent.getAction();
        if ("stop".equals(cmd)) {
            getSharedPreferences("ifruit", MODE_PRIVATE).edit().putBoolean("handset", false).apply();
            stopSelf();
        } else if (cmd != null && cmd.startsWith("STORY_")) {
            String id = intent.getData() == null ? null : intent.getData().getLastPathSegment();
            if (socket != null && postedStory != null && postedStory.matches(id)) {
                StoryCallController controller = StoryCallController.get();
                if ("STORY_DECLINE".equals(cmd)) controller.end(id, true);
                else if ("STORY_HANGUP".equals(cmd)) controller.end(id, false);
                else if ("STORY_SPEAKER".equals(cmd)) controller.toggleSpeaker(id);
            }
            if (socket == null) stopSelf();
        } else if ("DRIVE_CLEAR_PIN".equals(cmd)) {
            String tok = intent.getData() == null ? null : intent.getData().getLastPathSegment();
            if (socket != null && socket.isOpen() && directions() != null
                    && !driveNonce.isEmpty() && driveNonce.equals(tok)) {
                pendingClearPinUntil = now() + 3000L;
                WsClient owner = socket;
                writer.execute(() -> owner.sendText("{\"t\":\"gps\",\"action\":\"map\"}"));
            }
            if (socket == null) stopSelf();
        } else if (cmd != null && (cmd.equals("OFFER_ACCEPT") || cmd.equals("OFFER_LATER"))) {
            String tok = intent.getData() == null ? null : intent.getData().getLastPathSegment();
            if (socket != null && offerTarget != null && offerNonce.equals(tok)) {
                replyOffer(cmd.equals("OFFER_ACCEPT") ? PhonePrompt.Action.ACCEPT : PhonePrompt.Action.LATER);
            }
            if (socket == null) stopSelf();
        } else if (cmd != null) {
            if (intent.getData() != null && nonce.equals(intent.getData().getLastPathSegment()))
                reply(cmd);
            if (socket == null)
                stopSelf();
        } else if (socket == null) {
            startForeground(LINK,
                    card(CONNECTION, "iFruit Companion", "Listening for game alerts")
                            .setOngoing(true)
                            .addAction(new Notification.Action.Builder((Icon) null, "Stop", action("stop"))
                                            .build())
                            .build());
            if (!Config.configured(this) || Config.legacyQuery(this) || !manager.areNotificationsEnabled()
                    || !Config.handsetEnabled(this)) {
                stopSelf();
                return START_NOT_STICKY;
            }
            // A killed service can leave private notifications from the previous PC.
            clearMessages();
            client = new CompanionClient(Config.host(this), Config.token(this), Config.pin(this), false);
            socket = new WsClient(client.base, client.token, client.pin, this);
            StoryCallController.get().watch(socket, client, true);
            new Thread(socket, "ifruit-events").start();
        }
        return START_NOT_STICKY;
    }

    private void replyOffer(PhonePrompt.Action act) {
        PhonePrompt p = offerTarget;
        WsClient owner = socket;
        if (offerActed || p == null || !p.isOffer() || p.remaining(now()) <= 0
                || owner == null || !owner.offers(this, p)) return;
        PhonePrompt.Tap tap = p.tap(act);
        if (tap == null) return;
        offerActed = true;
        writer.execute(() -> {
            owner.sendPrompt(this, tap, () -> p == offerTarget && p.remaining(now()) > 0);
            ui.post(() -> {
                if (offerTarget == p) {
                    clearOffer();
                    refreshLiveUpdate();
                }
            });
        });
    }

    private void clearOffer() {
        offerTarget = null;
        offerId = 0;
        offerNonce = "";
        offerStartedMs = offerCountdownEndMs = offerHeartbeatUntil = 0L;
        offerActed = false;
        ui.removeCallbacks(expireOffer);
    }

    private void updateOffer(PhonePrompt p, long receivedAt) {
        if (p == null || !p.isOffer() || p.remaining(now()) <= 0) {
            if (offerTarget != null) {
                clearOffer();
                refreshLiveUpdate();
            }
            return;
        }
        boolean fresh = offerTarget == null || offerId != p.id;
        if (fresh) {
            offerId = p.id;
            offerNonce = UUID.randomUUID().toString();
            offerStartedMs = now();
            offerCountdownEndMs = offerStartedMs + Math.max(1000L, p.seconds() * 1000L);
            offerActed = false;
        }
        offerTarget = p;
        offerHeartbeatUntil = receivedAt + p.remaining(receivedAt);
        ui.removeCallbacks(expireOffer);
        long delay = Math.max(50L, Math.min(offerHeartbeatUntil, offerCountdownEndMs) - now());
        ui.postDelayed(expireOffer, delay + 50L);
        refreshLiveUpdate();
        if (fresh && !foreground && key.isEmpty() && Config.liveUpdatesEnabled(this)) {
            NotificationChannel channel = manager.getNotificationChannel(LiveUpdatePublisher.CHANNEL_LIVE);
            if (channel != null && channel.getImportance() != NotificationManager.IMPORTANCE_NONE)
                HapticPlayer.get(this).play(HapticPattern.Cue.OFFER_URGENT);
        }
    }

    private PendingIntent offerAction(String cmd) {
        Intent intent = new Intent(this, HandsetService.class)
                .setAction(cmd)
                .setData(Uri.parse("ifruit-action://offer/" + offerNonce));
        return PendingIntent.getService(this, cmd.equals("OFFER_ACCEPT") ? 851 : 852,
                intent, PendingIntent.FLAG_IMMUTABLE);
    }

    private PendingIntent clearPinAction() {
        Intent intent = new Intent(this, HandsetService.class)
                .setAction("DRIVE_CLEAR_PIN")
                .setData(Uri.parse("ifruit-action://drive/" + driveNonce));
        return PendingIntent.getService(this, 854, intent, PendingIntent.FLAG_IMMUTABLE);
    }

    private void refreshLiveUpdate() {
        if (manager == null) return;
        if (socket == null || !socket.isOpen() || !Config.liveUpdatesEnabled(this)) {
            liveUpdates.clear(manager);
            return;
        }
        long t = now();
        LiveActivityState.CallInput callIn = null;
        if (postedStory != null && postedStory.call != null) {
            CompanionClient.StoryCall sc = postedStory.call;
            callIn = new LiveActivityState.CallInput(true, sc.name,
                    sc.connected() ? "connected" : "ringing",
                    postedStory.mayAnswer(), sc.canDecline, sc.canHangup);
        } else if (!key.isEmpty()) {
            PhonePrompt p = target;
            String phase = p != null && p.phase == PhonePrompt.Phase.CONNECTED ? "connected" : "ringing";
            callIn = new LiveActivityState.CallInput(true, caller, phase,
                    p != null && p.phase == PhonePrompt.Phase.RINGING,
                    p != null && p.phase == PhonePrompt.Phase.RINGING,
                    p != null && p.phase == PhonePrompt.Phase.CONNECTED);
        }
        LiveActivityState.OfferInput offerIn = null;
        if (offerTarget != null && t < offerHeartbeatUntil && t < offerCountdownEndMs) {
            String offerTitle = offerTarget.app + " · " + offerTarget.name;
            offerIn = new LiveActivityState.OfferInput(true, offerTitle, offerStartedMs, offerCountdownEndMs);
        }
        Handset.Drive d = directions();
        boolean miles = getSharedPreferences("ifruit", MODE_PRIVATE).getBoolean("drive_miles", false);
        LiveActivityState.DriveInput driveIn = LiveActivityState.fromHandsetDrive(d, miles, drivePeakMeters);
        LiveActivityState.Snapshot snap = LiveActivityState.reduce(callIn, offerIn, driveIn, t);

        PendingIntent openApp = PendingIntent.getActivity(this, 850,
                new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE);
        PendingIntent openGps = PendingIntent.getActivity(this, 853,
                new Intent(this, MainActivity.class)
                        .putExtra("open_gps", true)
                        .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE);
        liveUpdates.publish(this, manager, snap, t, openApp, openGps,
                offerTarget != null ? offerAction("OFFER_ACCEPT") : null,
                offerTarget != null ? offerAction("OFFER_LATER") : null,
                d != null && !driveNonce.isEmpty() ? clearPinAction() : null);
    }

    private void reply(String cmd) {
        PhonePrompt p = target;
        WsClient owner = socket;
        if (acted || p == null || p.remaining(now()) <= 0 || owner == null || !owner.offers(this, p))
            return;
        PhonePrompt.Tap tap = p.tap(PhonePrompt.Action.valueOf(cmd));
        if (tap == null)
            return;
        acted = true;
        stopTone();
        writer.execute(() -> {
            boolean sent = owner.sendPrompt(this, tap, () -> p == target && p.remaining(now()) > 0);
            ui.postDelayed(() -> {
                if (target == p)
                    acted = false;
            }, sent ? 700 : 0);
        });
    }

    @Override
    public boolean wantsPreview() {
        return false;
    }

    @Override
    public void onGps(WsClient owner, org.json.JSONObject map, long startedMs) {
        ui.post(() -> {
            if (owner != socket || map == null || now() >= pendingClearPinUntil) return;
            pendingClearPinUntil = 0L;
            String cmd = LiveActivityState.clearPinCommand(
                    map.optInt("revision", 0), map.optBoolean("pin", false));
            if (cmd == null) return;
            writer.execute(() -> owner.sendText(cmd));
            refreshLiveUpdate();
        });
    }
    @Override
    public void onState(WsClient owner, boolean open) {
        ui.post(() -> {
            if (owner != socket)
                return;
            if (!open) {
                disconnectCount++;
                recentPicture = null;
                recentKey = "";
                endCall();
                clearOffer();
                driveUntil = 0;
                clearDrive.run();
                liveUpdates.clear(manager);
                if (disconnectCount >= 2 && Config.lanDiscoveryEnabled(this)) {
                    String oldHost = client == null ? "" : client.base;
                    String tok = client == null ? "" : client.token;
                    String pin = client == null ? "" : client.pin;
                    String cert = Config.certificate(this, oldHost);
                    String spki = Config.spki(this);
                    String hostId = Config.hostId(this);
                    if (LanDiscovery.isLanAutoDiscoverable(oldHost)) {
                        LanDiscovery.SavedEndpoint se = new LanDiscovery.SavedEndpoint(true, cert, spki, hostId);
                        writer.execute(() -> {
                            LanRecovery.Outcome out = lanRecovery.attempt(oldHost, se, now(),
                                    () -> NsdDiscovery.discoverOnce(getApplicationContext(), 2800L),
                                    (url, leaf, keyFp) -> {
                                        HttpWire.beginRecovery(url, leaf, keyFp);
                                        try {
                                            new CompanionClient(url, tok, pin, false).confirmPairing();
                                            return true;
                                        } catch (Exception ignored) {
                                            return false;
                                        } finally {
                                            HttpWire.endRecovery();
                                        }
                                    });
                            if (out == null) return;
                            ui.post(() -> {
                                if (socket != owner) return;
                                if (Config.updateRecoveredHost(this, oldHost, tok,
                                        out.newHost, out.newCert, out.spki, out.hostId)) {
                                    disconnectCount = 0;
                                    owner.stop();
                                    client = new CompanionClient(out.newHost, tok, pin, false);
                                    socket = new WsClient(client.base, client.token, client.pin, this);
                                    StoryCallController.get().watch(socket, client, true);
                                    new Thread(socket, "ifruit-events").start();
                                }
                            });
                        });
                    }
                }
            } else {
                disconnectCount = 0;
                if (client != null) {
                    String spki = HttpWire.lastVerifiedSpki(client.base);
                    if (!spki.isEmpty()) Config.recordVerifiedSpki(this, client.base, spki);
                }
            }
            if (key.isEmpty())
                manager.notify(LINK,
                        card(CONNECTION, "iFruit Companion",
                                open ? "Connected to game" : "Waiting for game")
                                .setOngoing(true)
                                .addAction(
                                        new Notification.Action.Builder((Icon) null, "Stop", action("stop"))
                                                .build())
                                .build());
        });
    }

    @Override
    public void onStatus(WsClient owner, CompanionClient.Status s) {
        ui.post(() -> {
            if (owner != socket || !owner.currentStatus(s) || now() - s.receivedAt > 1000)
                return;
            if (!manager.areNotificationsEnabled()) {
                stopSelf();
                return;
            }
            long received = s.receivedAt - s.deliveryDelay;
            updateDrive(s.drive, received);
            messages(s, received);
            PhonePrompt p = s.phonePrompt;
            updateOffer(p != null && p.isOffer() && owner.offers(this, p) ? p : null, s.receivedAt);
            if (postedStory != null) {
                if (player != null && !audible()) stopTone();
                return;
            }
            CompanionClient.Notice n = s.gameCall != null ? s.gameCall : s.notice;
            if (manager.getNotificationChannel(CALLS).getImportance()
                    == NotificationManager.IMPORTANCE_NONE) {
                endCall();
                return;
            }
            if (player != null && !audible())
                stopTone();
            if (p != null && !p.isOffer() && p.remaining(now()) > 0 && owner.offers(this, p)) {
                updateCall("p" + p.id + p.phase, p.name, p, s.receivedAt + p.remaining(s.receivedAt),
                        s.promptIcon, s.promptTone);
            } else if (n != null && n.call && received + n.remainingMs > now()) {
                updateCall((n == s.gameCall ? "g" : "n") + n.id, n.name, null, received + n.remainingMs,
                        s.icon, s.tone);
            } else
                endCall();
        });
    }

    private void updateDrive(Handset.Drive reading, long received) {
        if (reading == null || received + reading.lifetime <= now()) {
            if (drive != null) {
                driveUntil = 0;
                clearDrive.run();
            }
            return;
        }
        if (drive == null || driveNonce.isEmpty()) {
            driveNonce = UUID.randomUUID().toString();
        }
        drive = reading;
        int curMeters = (int) Math.round(reading.road > 0 ? reading.road : reading.direct);
        if (curMeters > 0) {
            if (drivePeakMeters == 0 || curMeters > drivePeakMeters + 150) {
                drivePeakMeters = curMeters;
            } else {
                drivePeakMeters = Math.max(drivePeakMeters, curMeters);
            }
        }
        driveUntil = received + reading.lifetime;
        ui.removeCallbacks(clearDrive);
        ui.postDelayed(clearDrive, Math.max(0, driveUntil - now()) + 50);
        refreshDriveNotice();
    }

    // Coalesce changes within the one-second limit. A reroute can be the
    // last message before a pause, so never rely on another status to flush it.
    private void refreshDriveNotice() {
        ui.removeCallbacks(refreshDrive);
        Handset.Drive reading = directions();
        if (reading == null || socket == null || !socket.isOpen()) return;
        if (Config.liveUpdatesEnabled(this)) {
            manager.cancel(DRIVE);
            lastDrive = "";
            refreshLiveUpdate();
            return;
        }
        boolean miles = getSharedPreferences("ifruit", MODE_PRIVATE).getBoolean("drive_miles", false);
        String info = new Handset.Drive.Display(reading, miles).notice;
        if (info.equals(lastDrive)) return;
        long delay = lastDriveUpdate + 1000 - now();
        if (!lastDrive.isEmpty() && delay > 0) {
            ui.postDelayed(refreshDrive, delay);
            return;
        }
        lastDrive = info;
        lastDriveUpdate = now();
        manager.notify(DRIVE,
                card(NAV, "iFruit · Driving", info).setCategory(Notification.CATEGORY_NAVIGATION).build());
    }

    private boolean freshText(CompanionClient.Notice n, Handset.Dedup gate, long received) {
        return n != null && !n.call && now() - received < n.remainingMs && gate.first(n.id, now());
    }

    private void messages(CompanionClient.Status status, long received) {
        List<CompanionClient.Notice> fresh = new ArrayList<>();
        if (freshText(status.notice, texts, received))
            fresh.add(status.notice);
        for (CompanionClient.Notice n : status.gameMessages)
            if (freshText(n, nativeTexts, received))
                fresh.add(n);
        if (fresh.isEmpty() || foreground ||
                manager.getNotificationChannel(MESSAGES).getImportance() == NotificationManager.IMPORTANCE_NONE)
            return;

        // Restore only cards Android still displays. Swiping one away
        // removes its history independently of every other sender.
        MessageHistory history = new MessageHistory(System.currentTimeMillis());
        for (android.service.notification.StatusBarNotification posted : manager.getActiveNotifications()) {
            if (posted.getId() != MESSAGE || posted.getTag() == null)
                continue;
            Notification.Style style = Notification.Builder.recoverBuilder(this, posted.getNotification()).getStyle();
            if (!(style instanceof Notification.MessagingStyle))
                continue;
            for (Notification.MessagingStyle.Message m : ((Notification.MessagingStyle) style).getMessages()) {
                Person person = m.getSenderPerson();
                if (person != null && person.getName() != null && m.getText() != null)
                    history.restore(posted.getTag(), person.getName().toString(), m.getText().toString(), m.getTimestamp());
            }
        }
        boolean vibrate = false;
        for (CompanionClient.Notice n : fresh) {
            history.add(n.name, n.body);
            vibrate |= n.vibrate;
        }
        for (MessageHistory.Conversation c : history.cards()) {
            if (!c.changed)
                continue;
            if (c.lines.isEmpty()) {
                manager.cancel(c.tag, MESSAGE);
                continue;
            }
            Person sender = new Person.Builder().setName(c.name).build();
            Notification.MessagingStyle conversation =
                    new Notification.MessagingStyle(new Person.Builder().setName("You").build());
            for (MessageHistory.Line line : c.lines)
                conversation.addMessage(line.text, line.time, sender);
            manager.notify(c.tag, MESSAGE,
                    card(MESSAGES, c.name, c.last().text)
                            .setStyle(conversation)
                            .setCategory(Notification.CATEGORY_MESSAGE)
                            .setAutoCancel(true)
                            .setWhen(c.last().time)
                            .setTimeoutAfter(history.timeout(c))
                            .build());
        }
        if (vibrate) HapticPlayer.get(this).message();
        if (audible()) {
            MediaPlayer chime = MediaPlayer.create(this, R.raw.phone_message);
            if (chime != null) {
                chime.setOnCompletionListener(MediaPlayer::release);
                chime.start();
            }
        }
    }

    private void updateCall(String id, String name, PhonePrompt prompt, long until, String icon, int ring) {
        // The title may announce the ring before it finishes registering
        // the contact. Keep one lock-screen window and honor Silence.
        boolean identified = key.startsWith("n") && id.startsWith("g") && now() < expiry;
        if (identified)
            key = id;
        boolean fresh = !key.equals(id) || target != prompt;
        if (fresh) {
            endCall();
            key = id;
            nonce = UUID.randomUUID().toString();
            target = prompt;
            acted = false;
        }
        expiry = until;
        ui.removeCallbacks(expire);
        ui.postDelayed(expire, Math.max(1, until - now()));
        boolean changed = fresh || !caller.equals(name);
        if (Handset.validIcon(icon) && !icon.equals(portrait)) {
            portrait = icon;
            attempts = 0;
            retryAt = 0;
            picture = icon.equals(recentKey) ? recentPicture : null;
            changed = true;
        }
        caller = name;
        boolean incoming = prompt == null || prompt.phase == PhonePrompt.Phase.RINGING;
        if (changed)
            postCall();
        if (fresh && incoming && !foreground)
            HapticPlayer.get(this).play(HapticPattern.Cue.CALL_PULSE);
        if (Handset.validIcon(icon) && icon.equals(portrait) && picture == null && attempts < 2
                && now() >= retryAt) {
            attempts++;
            retryAt = Long.MAX_VALUE;
            String ticket = nonce;
            media.execute(() -> {
                try {
                    byte[] png = client.handsetMedia(icon);
                    BitmapFactory.Options o = new BitmapFactory.Options();
                    o.inJustDecodeBounds = true;
                    BitmapFactory.decodeByteArray(png, 0, png.length, o);
                    if (o.outWidth <= 0 || o.outHeight <= 0 || o.outWidth > 512 || o.outHeight > 512)
                        return;
                    Bitmap image = BitmapFactory.decodeByteArray(png, 0, png.length);
                    ui.post(() -> {
                        if (ticket.equals(nonce) && icon.equals(portrait) && now() < expiry
                                && image != null) {
                            recentPicture = picture = image;
                            recentKey = icon;
                            postCall();
                        }
                    });
                } catch (Exception unavailable) {
                    ui.post(() -> {
                        if (ticket.equals(nonce) && icon.equals(portrait))
                            retryAt = now() + 750;
                    });
                }
            });
        }
        if (incoming && !acted && (fresh || ring != tone)) {
            tone = ring;
            if (audible() && (!foreground || ring > 0))
                playTone(ring);
        }
    }

    private void postCall() {
        PhonePrompt p = target;
        Notification.Builder b =
                card(CALLS, caller, p == null ? "Game call · Answer in game" : p.phaseLabel())
                        // Android 16 can auto-group a call with an unread message
                        // and silence the full-screen alert. Keep calls separate.
                        .setGroup(CALLS)
                        .setCategory(Notification.CATEGORY_CALL)
                        .setOngoing(true);
        if (picture != null)
            b.setLargeIcon(picture);
        if (p != null) {
            boolean ringing = p.phase == PhonePrompt.Phase.RINGING;
            PendingIntent end = action(ringing                     ? "DECLINE"
                            : p.phase == PhonePrompt.Phase.DIALING ? "CANCEL"
                                                                   : "HANGUP");
            if (Build.VERSION.SDK_INT >= 31 && p.phase != PhonePrompt.Phase.DIALING) {
                Person.Builder identity = new Person.Builder().setName(caller).setImportant(true);
                if (picture != null)
                    identity.setIcon(Icon.createWithBitmap(picture));
                Person person = identity.build();
                b.setStyle(ringing ? Notification.CallStyle.forIncomingCall(person, end, action("ANSWER"))
                                   : Notification.CallStyle.forOngoingCall(person, end));
            } else {
                b.addAction(new Notification.Action
                                .Builder((Icon) null,
                                        ringing ? "Decline"
                                                : p.phase == PhonePrompt.Phase.DIALING ? "Cancel"
                                                                                       : "Hang up",
                                        end)
                                .build());
                if (ringing)
                    b.addAction(new Notification.Action.Builder((Icon) null, "Answer", action("ANSWER"))
                                    .build());
            }
        }
        if ((p == null || p.phase == PhonePrompt.Phase.RINGING) && !acted) {
            ringing = this;
            Intent invite = new Intent(this, IncomingCallActivity.class)
                .setData(Uri.parse("ifruit-call://incoming/" + nonce))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS);
            PendingIntent openCall = PendingIntent.getActivity(this, 0, invite, PendingIntent.FLAG_IMMUTABLE);
            b.setContentIntent(openCall);
            // Android decides whether to launch or present a heads-up card.
            // Never start an activity directly from the background or dismiss keyguard.
            if (!foreground && (Build.VERSION.SDK_INT < 34 || manager.canUseFullScreenIntent())
                    && manager.getCurrentInterruptionFilter() == NotificationManager.INTERRUPTION_FILTER_ALL)
                b.setFullScreenIntent(openCall, true);
        }
        // CallStyle must itself own the foreground service on Android 12+.
        // Restoring LINK on expiry also removes this notification.
        if (Build.VERSION.SDK_INT >= 31)
            b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        if (Config.liveUpdatesEnabled(this)) {
            String chip = (p != null && p.phase == PhonePrompt.Phase.CONNECTED) ? "In call" : "Call";
            LiveUpdatePublisher.applyPromotedExtras(b, chip);
        }
        startForeground(CALL, b.build());
        refreshLiveUpdate();
    }

    private boolean audibleOrVibrate() {
        return getSystemService(AudioManager.class).getRingerMode() != AudioManager.RINGER_MODE_SILENT
                && manager.getCurrentInterruptionFilter() == NotificationManager.INTERRUPTION_FILTER_ALL;
    }
    private boolean audible() {
        return Config.soundsEnabled(this) && audibleOrVibrate()
                && getSystemService(AudioManager.class).getRingerMode() == AudioManager.RINGER_MODE_NORMAL;
    }

    private void playTone(int number) {
        stopTone();
        if (number < 1 || number > 10) {
            fallback();
            return;
        }
        String ticket = nonce;
        media.execute(() -> {
            byte[] sound = null;
            try {
                sound = client.handsetMedia("ring" + number);
            } catch (Exception ignored) {
            }
            final byte[] bytes = sound;
            ui.post(() -> {
                if (socket == null || !socket.isOpen() || !ticket.equals(nonce) || number != tone || acted
                        || now() >= expiry || !audible())
                    return;
                if (bytes == null) {
                    fallback();
                    return;
                }
                stopTone();
                MediaPlayer mp = player = new MediaPlayer();
                try {
                    mp.setDataSource(new MediaDataSource() {
                        public long getSize() {
                            return bytes.length;
                        }
                        public void close() {}
                        public int readAt(long offset, byte[] dst, int pos, int size) {
                            if (offset < 0 || offset >= bytes.length)
                                return -1;
                            int count = Math.min(size, bytes.length - (int) offset);
                            System.arraycopy(bytes, (int) offset, dst, pos, count);
                            return count;
                        }
                    });
                    mp.setOnPreparedListener(p -> {
                        if (player == p && now() < expiry && audible()) {
                            p.setLooping(true);
                            p.start();
                            playingGameTone = true;
                        }
                    });
                    mp.setOnErrorListener((p, w, e) -> {
                        if (player == p)
                            fallback();
                        return true;
                    });
                    mp.prepareAsync();
                } catch (Exception failure) {
                    fallback();
                }
            });
        });
    }

    private void fallback() {
        stopTone();
        if (foreground || !audible() || now() >= expiry)
            return;
        player = MediaPlayer.create(this, R.raw.phone_ring);
        if (player != null) {
            player.setLooping(true);
            player.start();
        }
    }
    private void stopTone() {
        playingGameTone = false;
        if (player != null)
            player.release();
        player = null;
    }
    private void endCall() {
        if (key.isEmpty())
            return;
        if (ringing == this)
            ringing = null;
        postedStory = null;
        key = nonce = caller = portrait = "";
        tone = 0;
        target = null;
        picture = null;
        stopTone();
        ui.removeCallbacks(expire);
        if (socket != null) {
            startForeground(LINK,
                    card(CONNECTION, "iFruit Companion",
                            socket.isOpen() ? "Connected to game" : "Waiting for game")
                            .setOngoing(true)
                            .addAction(new Notification.Action.Builder((Icon) null, "Stop", action("stop"))
                                            .build())
                            .build());
        }
        manager.cancel(CALL);
        refreshLiveUpdate();
    }
    private void updateStoryCall(StoryCallController.Snapshot snap) {
        CompanionClient.StoryCall sc = snap.call;
        if (sc == null || !snap.service || socket == null || manager.getNotificationChannel(CALLS)
                .getImportance() == NotificationManager.IMPORTANCE_NONE) {
            if (postedStory != null) endCall();
            return;
        }
        boolean fresh = postedStory == null || !snap.ticket.equals(nonce);
        if (fresh) {
            endCall();
            key = "s" + sc.id;
            nonce = snap.ticket;
            acted = false;
            if (sc.ringing() && !foreground)
                HapticPlayer.get(this).play(HapticPattern.Cue.CALL_PULSE);
        }
        expiry = snap.expiresAtMs;
        boolean incoming = sc.ringing() && (!snap.busy || snap.declining);
        if (!incoming) {
            acted = true;
            stopTone();
        } else if (fresh || acted || tone != sc.tone) {
            acted = false;
            tone = sc.tone;
            if (audible() && (!foreground || tone > 0)) playTone(tone);
        }
        // Never rebuild CallStyle or relaunch the full-screen intent on a heartbeat.
        StoryCallController.Snapshot old = postedStory;
        postedStory = snap;
        if (!fresh && old.call.matches(sc) && old.speaker == snap.speaker && old.onPhone == snap.onPhone
                && old.portrait == snap.portrait && old.route.equals(snap.route) && old.busy == snap.busy
                && old.mayAnswer() == snap.mayAnswer() && old.call.canHangup == sc.canHangup
                && old.call.canDecline == sc.canDecline) return;
        postStoryCall(snap);
    }

    private PendingIntent storyAction(String name) {
        Intent intent = new Intent(this, HandsetService.class)
                .setAction(name)
                .setData(Uri.parse("ifruit-action://story/" + nonce));
        return PendingIntent.getService(this, 0, intent, PendingIntent.FLAG_IMMUTABLE);
    }

    private void postStoryCall(StoryCallController.Snapshot snap) {
        CompanionClient.StoryCall sc = snap.call;
        Notification.Builder b = card(CALLS, sc.name, snap.route)
                .setGroup(CALLS)
                .setCategory(Notification.CATEGORY_CALL)
                .setOngoing(true);
        if (snap.portrait != null) b.setLargeIcon(snap.portrait);
        Intent openIntent = new Intent(this, IncomingCallActivity.class)
                .setData(Uri.parse("ifruit-call://story/" + snap.ticket))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS);
        PendingIntent openCall = PendingIntent.getActivity(this, 701, openIntent, PendingIntent.FLAG_IMMUTABLE);
        b.setContentIntent(openCall);
        // Open the private activity directly from the user's tap. Background
        // services cannot reliably launch an activity on modern Android.
        boolean defaultSpeaker = Config.storyCallSpeakerDefault(this);
        PendingIntent answer = PendingIntent.getActivity(this, 702,
                new Intent(openIntent).setAction("STORY_ANSWER").putExtra("speaker", defaultSpeaker),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        PendingIntent answerAlt = PendingIntent.getActivity(this, 703,
                new Intent(openIntent).setAction("STORY_ANSWER").putExtra("speaker", !defaultSpeaker),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        PendingIntent end = storyAction(sc.ringing() ? "STORY_DECLINE" : "STORY_HANGUP");
        boolean canEnd = !snap.busy && (sc.ringing() ? sc.canDecline : sc.canHangup);
        if (Build.VERSION.SDK_INT >= 31 && canEnd && (sc.connected() || snap.mayAnswer())) {
            Person.Builder identity = new Person.Builder().setName(sc.name).setImportant(true);
            if (snap.portrait != null) identity.setIcon(Icon.createWithBitmap(snap.portrait));
            Person person = identity.build();
            b.setStyle(sc.ringing() ? Notification.CallStyle.forIncomingCall(person, end, answer)
                    : Notification.CallStyle.forOngoingCall(person, end));
        } else {
            if (canEnd) b.addAction(new Notification.Action.Builder((Icon) null,
                    sc.ringing() ? "Decline" : "Hang up", end).build());
            if (snap.mayAnswer()) b.addAction(new Notification.Action.Builder((Icon) null,
                    defaultSpeaker ? "Speaker" : "Earpiece", answer).build());
        }
        if (sc.ringing() && snap.mayAnswer())
            b.addAction(new Notification.Action.Builder((Icon) null,
                    defaultSpeaker ? "Earpiece" : "Speaker", answerAlt).build());
        if (sc.connected() && snap.onPhone && !snap.busy)
            b.addAction(new Notification.Action.Builder((Icon) null,
                    snap.speaker ? "Earpiece" : "Speaker", storyAction("STORY_SPEAKER")).build());
        if (Build.VERSION.SDK_INT >= 31) b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        if (sc.ringing() && !snap.busy && !foreground && (Build.VERSION.SDK_INT < 34 || manager.canUseFullScreenIntent())
                && manager.getCurrentInterruptionFilter() == NotificationManager.INTERRUPTION_FILTER_ALL)
            b.setFullScreenIntent(openCall, true);
        if (Config.liveUpdatesEnabled(this)) {
            LiveUpdatePublisher.applyPromotedExtras(b, sc.connected() ? "In call" : "Call");
        }
        startForeground(CALL, b.build());
        refreshLiveUpdate();
    }

    private void clearMessages() {
        for (android.service.notification.StatusBarNotification posted : manager.getActiveNotifications())
            if (posted.getId() == MESSAGE)
                manager.cancel(posted.getTag(), MESSAGE);
    }

    @Override
    public void onDestroy() {
        StoryCallController.get().removeListener(storyListener);
        getSharedPreferences("ifruit", MODE_PRIVATE).unregisterOnSharedPreferenceChangeListener(unitsChanged);
        if (socket != null) {
            socket.stop();
        }
        socket = null;
        endCall();
        clearOffer();
        driveUntil = 0;
        clearDrive.run();
        liveUpdates.clear(manager);
        clearMessages();
        ui.removeCallbacksAndMessages(null);
        writer.shutdownNow();
        media.shutdownNow();
        super.onDestroy();
    }
}
