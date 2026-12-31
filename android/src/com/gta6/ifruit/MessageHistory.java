package com.gta6.ifruit;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;

/** Built from still-visible notifications for one delivery, then discarded. */
final class MessageHistory {
    private static final int LIMIT = 8;
    private static final long LIFETIME = 120_000;

    static final class Line {
        final String sender, text;
        final long time;

        Line(String sender, String text, long time) {
            this.sender = sender;
            this.text = text;
            this.time = time;
        }
    }

    static final class Conversation {
        final String name, tag;
        final List<Line> lines = new ArrayList<>();
        boolean changed;

        Conversation(String name, String tag) {
            this.name = name;
            // Notification identifiers can be visible even on a locked phone.
            this.tag = tag == null ? UUID.randomUUID().toString() : tag;
        }

        Line last() { return lines.get(lines.size() - 1); }
    }

    private final long now;
    private final Map<String, Conversation> contacts = new LinkedHashMap<>();
    private final List<Line> recent = new ArrayList<>();

    MessageHistory(long now) { this.now = now; }

    Collection<Conversation> cards() { return contacts.values(); }
    long timeout(Conversation card) { return LIFETIME - (now - card.last().time); }

    void add(String sender, String text) {
        restore(null, sender, text, now);
    }

    void restore(String tag, String sender, String text, long time) {
        Conversation card = contacts.computeIfAbsent(sender, name -> new Conversation(name, tag));
        if (time <= now - LIFETIME || time > now) {
            card.changed = true;
            return;
        }
        Line line = new Line(sender, text, time);
        card.lines.add(line);
        card.changed |= tag == null;
        recent.add(line);
        // The system returns cards in arbitrary order. Enforce the existing
        // bound across all contacts, keeping arrival order for equal times.
        if (recent.size() > LIMIT) {
            Line oldest = Collections.min(recent, Comparator.comparingLong(m -> m.time));
            recent.remove(oldest);
            Conversation owner = contacts.get(oldest.sender);
            owner.lines.remove(oldest);
            owner.changed = true;
        }
    }
}
