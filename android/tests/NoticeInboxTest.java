package com.gta6.ifruit;

public final class NoticeInboxTest {
    public static void main(String[] args) {
        NoticeInbox inbox = new NoticeInbox();
        for (int i = 1; i <= 15; i++)
            inbox.add(CompanionClient.Notice.from(i, 5000, "sms", "Sender", "Text"));
        inbox.add(CompanionClient.Notice.from(11, 5000, "sms", "Sender", "Update"));
        inbox.add(CompanionClient.Notice.from(16, 5000, "ring", "", ""));
        if (inbox.items().size() != 12 || inbox.items().get(11).id != 4
                || !inbox.items().get(0).body.equals("Update")) throw new AssertionError();
        inbox.clear();
        if (!inbox.items().isEmpty()) throw new AssertionError();
    }
}
