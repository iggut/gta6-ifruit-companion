package com.gta6.ifruit;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** Main thread only. No persistent storage or replay of actionable calls. */
final class NoticeInbox {
    private final ArrayList<CompanionClient.Notice> recent = new ArrayList<>();
    List<CompanionClient.Notice> items() { return Collections.unmodifiableList(recent); }

    void add(CompanionClient.Notice notice) {
        if (notice.call) return;
        recent.removeIf(old -> old.id == notice.id);
        recent.add(0, notice);
        if (recent.size() > 12) recent.remove(12);
    }

    void clear() { recent.clear(); }
}
