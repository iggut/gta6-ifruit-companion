# Android phone alerts in game

A new notification from **one app you choose** can show a generic **Phone notification** tip in game. The PC can infer when something arrived. It receives no app name, sender, title, message, icon, notification ID or other notification fields.

## Try it

1. Use a securely paired PC with a compatible host and the optional [VISE phone alerts script](../phone-alerts/ifruit_phone_alerts.luau). Leave **Driving dashboard on standby** enabled in Setup so Companion keeps its foreground connection after you stow the game phone.
2. Open the phone controls and tap **Stow**. Keep Android unlocked with Companion in front. **Alerts** appears on standby when the host advertises that it can receive a tip. A busy game, call or active phone can make it unavailable.
3. Tap **Alerts → Android settings**. If you accept Android’s broad notification access, grant it to **iFruit phone alerts**. Return to Companion. Granting access alone sends nothing.
4. Tap **Alerts → Choose app** and select one launcher app. The selection takes effect immediately. A **Stop** button replaces **Alerts**.
5. Tap **Stop** to end forwarding. Leaving Companion, opening Setup, waking the game phone, losing the connection or losing notification access clears the selection. Choose an app again for each new standby session.

**Android access persists separately.** Revoke **iFruit phone alerts** in Android’s notification access settings whenever you want. Android may continue binding the [notification listener](https://developer.android.com/reference/android/service/notification/NotificationListenerService) and delivering notifications from all apps until then. Companion ignores them when no selection is active. The listener is disabled on a fresh install and only becomes available after you explicitly open Android settings from this prompt.

## Privacy and limits

- Companion builds the picker locally from [visible launcher apps](https://developer.android.com/training/package-visibility/declaring). It keeps your choice and up to 256 active numeric notification IDs in memory for this session. It does not fetch notification history, open notification extras, save a notification log or forward from the background service.
- Only new, clearable, ungrouped posts from the current Android user qualify. Ongoing notifications, old timestamps, updates with a reused active ID, and posts over three seconds old are dropped. Some chat apps group every message or reuse one ID, so alerts can be rare.
- The app sends at most one signal per 30 seconds. It rechecks focus, lock state, [Android access](https://developer.android.com/reference/android/app/NotificationManager#isNotificationListenerAccessGranted(android.content.ComponentName)), consent and the current host offer at the socket write. It sends only `{"t":"phone_alert"}` through the authenticated, certificate-pinned standby WebSocket. Missed signals have no retry or HTTP fallback.

## Verification

Run `bash android/tests/phone-alert/run.sh` for filtering, rate limits and manifest defaults. Run `bash android/tests/transport/run.sh` for an actual local TLS connection, wire payload, loss of consent, withdrawn capability, stale status, reconnect and cleartext rejection.

For a device check, use a test app with synthetic notifications. Verify one tip, then try a second post inside 30 seconds, a group update, screen lock, switching away from Companion, changing PCs and revoking Android access. Each should suppress the test post. Verify that returning to standby requires choosing the app again after a session ends. The automated tests do not exercise Android settings, listener binding or in-game rendering.
