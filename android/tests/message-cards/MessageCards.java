// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import android.app.*;
import android.content.Context;
import android.content.ContextWrapper;
import android.os.Bundle;
import android.os.SystemClock;
import android.service.notification.StatusBarNotification;
import java.util.HashMap;
import java.util.Map;

/** Self-contained synthetic notification test. No listener or network access. */
public final class MessageCards extends Instrumentation {
    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        start();
    }

    @Override public void onStart() {
        Bundle result = new Bundle();
        int code = Activity.RESULT_CANCELED;
        Check check = new Check(getTargetContext());
        try {
            check.run();
            result.putString("history", "grouping, dismissal, restoration and eight-message limit passed");
            code = Activity.RESULT_OK;
        } catch (Exception e) {
            result.putString("failure", e.toString());
        } finally {
            check.manager.cancelAll();
            finish(code, result);
        }
    }

    private static final class Check extends ContextWrapper {
        private static final int MESSAGE = 803;
        private static final String MESSAGES = "test.messages";
        final NotificationManager manager;

        Check(Context context) {
            super(context);
            manager = getSystemService(NotificationManager.class);
        }

        private Notification.Builder card(String channel, String title, String body) {
            // INSERT_CARD
        }

        private void deliver(String... pairs) {
            // INSERT_RESTORE
            for (int i = 0; i < pairs.length; i += 2) history.add(pairs[i], pairs[i + 1]);
            // INSERT_PUBLISH
        }

        private Map<String,String> expect(Map<String,String> expected) throws Exception {
            long limit = SystemClock.elapsedRealtime() + 5000;
            do {
                Map<String,String> tags = new HashMap<>(), lines = new HashMap<>();
                for (StatusBarNotification posted : manager.getActiveNotifications()) {
                    // Android can add a separate summary. Only message cards
                    // participate in the production restore loop.
                    if (posted.getId() != MESSAGE) continue;
                    Notification n = posted.getNotification();
                    if (n.visibility != Notification.VISIBILITY_PRIVATE || posted.getTag() == null
                            || n.getTimeoutAfter() <= 0 || n.getTimeoutAfter() > 120000)
                        throw new Exception("Unexpected card visibility or expiry");
                    Notification.MessagingStyle style = (Notification.MessagingStyle)
                            Notification.Builder.recoverBuilder(this, n).getStyle();
                    String sender = null;
                    for (Notification.MessagingStyle.Message m : style.getMessages()) {
                        String name = m.getSenderPerson().getName().toString();
                        if (sender == null) {
                            sender = name;
                            if (tags.put(name, posted.getTag()) != null)
                                throw new Exception("Duplicate contact");
                        } else if (!sender.equals(name)) throw new Exception("Mixed contacts");
                        lines.merge(name, m.getText().toString(), (a,b) -> a + "," + b);
                    }
                }
                if (lines.equals(expected)) return tags;
                SystemClock.sleep(100);
            } while (SystemClock.elapsedRealtime() < limit);
            throw new Exception("Missing expected cards " + expected);
        }

        void run() throws Exception {
            if (!manager.areNotificationsEnabled()) throw new Exception("Test posting disabled");
            manager.createNotificationChannel(new NotificationChannel(
                    MESSAGES, "Synthetic messages", NotificationManager.IMPORTANCE_LOW));
            deliver("A", "one", "B", "two", "A", "three");
            Map<String,String> first = expect(Map.of("A", "one,three", "B", "two"));
            deliver("B", "four");
            if (!first.equals(expect(Map.of("A", "one,three", "B", "two,four"))))
                throw new Exception("Changed tag");
            manager.cancel(first.get("A"), MESSAGE);
            expect(Map.of("B", "two,four"));
            deliver("A", "new");
            Map<String,String> last = expect(Map.of("A", "new", "B", "two,four"));
            if (first.get("A").equals(last.get("A")) || !first.get("B").equals(last.get("B")))
                throw new Exception("Incorrect tag after dismissal");
            // Give OEM notification queues time to drain before a new batch.
            SystemClock.sleep(1100);
            deliver("A", "a", "A", "b", "A", "c", "A", "d", "A", "e", "A", "f");
            expect(Map.of("A", "new,a,b,c,d,e,f", "B", "four"));
            deliver("A", "g");
            expect(Map.of("A", "new,a,b,c,d,e,f,g"));
        }
    }
}
