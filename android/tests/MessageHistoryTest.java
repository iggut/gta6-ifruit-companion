package com.gta6.ifruit;

public final class MessageHistoryTest {
    private static void check(boolean ok, String message) {
        if (!ok) throw new AssertionError(message);
    }

    private static MessageHistory.Conversation find(MessageHistory history, String name) {
        for (MessageHistory.Conversation card : history.cards())
            if (name.equals(card.name)) return card;
        throw new AssertionError("Missing card");
    }

    public static void main(String[] args) {
        long now = 200000;
        MessageHistory first = new MessageHistory(now);
        first.add("Ana", "Hello");
        first.add("Sam", "Are you there?");
        first.add("Ana", "Hello");
        MessageHistory.Conversation ana = find(first, "Ana"), sam = find(first, "Sam");
        check(first.cards().size() == 2, "one card per sender");
        check(!ana.tag.equals(sam.tag) && !ana.tag.contains("Ana"), "distinct opaque tags");
        check(ana.lines.size() == 2 && sam.lines.size() == 1, "keep identical replies");
        check("Are you there?".equals(sam.last().text) && "Hello".equals(ana.last().text), "private threads");

        MessageHistory next = new MessageHistory(now + 40000);
        next.restore(ana.tag, "Ana", "Hello", now);
        next.restore(sam.tag, "Sam", "Are you there?", now);
        next.add("Ana", "On my way.");
        ana = find(next, "Ana");
        check(ana.tag.equals(find(first, "Ana").tag) && ana.changed, "update the existing notification");
        check(ana.lines.get(0).time == now && "On my way.".equals(ana.last().text), "keep timestamps and order");
        check(!find(next, "Sam").changed && next.timeout(find(next, "Sam")) == 80000,
                "no alert or timeout extension for other contacts");

        // Only active cards can restore lines. A swiped-away card cannot return.
        MessageHistory dismissed = new MessageHistory(now + 41000);
        dismissed.restore(sam.tag, "Sam", "Are you there?", now);
        dismissed.add("Ana", "New");
        check(find(dismissed, "Ana").lines.size() == 1 && !find(dismissed, "Ana").tag.equals(ana.tag),
                "dismissed history must stay gone");
        MessageHistory stale = new MessageHistory(now + 120000);
        stale.restore(ana.tag, "Ana", "Expired", now);
        stale.restore(sam.tag, "Sam", "Invalid after clock change", now + 130000);
        stale.add("Ana", "Current");
        check(find(stale, "Ana").lines.size() == 1 && find(stale, "Sam").lines.isEmpty(),
                "drop expired or future messages");

        MessageHistory burst = new MessageHistory(now);
        burst.restore("slot-1", "Old", "Oldest", now - 10000);
        burst.restore("slot-2", "Earlier", "Removed", now - 5000);
        burst.restore("slot-2", "Earlier", "Kept", now - 1000);
        for (int i = 0; i < 7; i++) burst.add("Contact " + i, "Reply");
        check(find(burst, "Old").changed && find(burst, "Old").lines.isEmpty(), "cancel evicted card");
        check(find(burst, "Earlier").changed && find(burst, "Earlier").lines.size() == 1
                && burst.timeout(find(burst, "Earlier")) == 119000, "trim without refreshing");
        int total = 0;
        for (MessageHistory.Conversation c : burst.cards()) total += c.lines.size();
        check(total == 8, "global limit across senders");
        System.out.println("Per-contact message history, privacy, dismissal, expiry and global limit passed");
    }
}
