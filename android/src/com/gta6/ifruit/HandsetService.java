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
    private int attempts;
    private long retryAt;
    private String portrait = "";
    private int tone;
    private MediaPlayer player;
    private boolean acted;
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
            lastDrive = "";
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
        getSharedPreferences("ifruit", MODE_PRIVATE).registerOnSharedPreferenceChangeListener(unitsChanged);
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
                    || !getSharedPreferences("ifruit", MODE_PRIVATE).getBoolean("handset", false)) {
                stopSelf();
                return START_NOT_STICKY;
            }
            // A killed service can leave private notifications from the previous PC.
            clearMessages();
            client = new CompanionClient(Config.host(this), Config.token(this), Config.pin(this), false);
            socket = new WsClient(client.base, client.token, client.pin, this);
            new Thread(socket, "ifruit-events").start();
        }
        return START_NOT_STICKY;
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
    public void onState(WsClient owner, boolean open) {
        ui.post(() -> {
            if (owner != socket)
                return;
            if (!open) {
                recentPicture = null;
                recentKey = "";
                endCall();
                driveUntil = 0;
                clearDrive.run();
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
        drive = reading;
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
        if (vibrate && Config.hapticsEnabled(this) && audibleOrVibrate())
            getSystemService(Vibrator.class)
                    .vibrate(VibrationEffect.createOneShot(75, VibrationEffect.DEFAULT_AMPLITUDE));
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
        if (fresh && incoming && !foreground && Config.hapticsEnabled(this) && audibleOrVibrate())
            getSystemService(Vibrator.class)
                    .vibrate(VibrationEffect.createOneShot(350, VibrationEffect.DEFAULT_AMPLITUDE));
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
        startForeground(CALL, b.build());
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
    }
    private void clearMessages() {
        for (android.service.notification.StatusBarNotification posted : manager.getActiveNotifications())
            if (posted.getId() == MESSAGE)
                manager.cancel(posted.getTag(), MESSAGE);
    }

    @Override
    public void onDestroy() {
        getSharedPreferences("ifruit", MODE_PRIVATE).unregisterOnSharedPreferenceChangeListener(unitsChanged);
        if (socket != null)
            socket.stop();
        socket = null;
        endCall();
        driveUntil = 0;
        clearDrive.run();
        clearMessages();
        ui.removeCallbacksAndMessages(null);
        writer.shutdownNow();
        media.shutdownNow();
        super.onDestroy();
    }
}
