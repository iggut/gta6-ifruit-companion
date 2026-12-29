package com.gta6.ifruit;

import android.content.SharedPreferences;
import android.view.View;
import android.widget.TextView;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.function.LongConsumer;

/** Select one phone pause and review it on either recording's own clock. */
final class ClipComparison {
    private final List<ClipMatch.Gap> gaps;
    private final TextView info;
    private int index;

    static void bind(View versions, SharedPreferences prefs, long phoneGap,
            LongConsumer playPhone, LongConsumer playCopy) {
        if (phoneGap < 0) return;
        List<ClipMatch.Gap> gaps = ClipMatch.read(prefs.getString(ClipStore.MATCHES, null));
        if (gaps.isEmpty()) {
            long copy = prefs.getLong(ClipStore.MATCH_MS, -1);
            int frames = prefs.getInt(ClipStore.MATCH_FRAMES, 0);
            if (copy < 0 || frames <= 0) return;
            // Builds before 63 only compared the longest phone pause.
            long at = prefs.getLong(ClipStore.MATCH_PHONE_MS, phoneGap);
            gaps = Collections.singletonList(new ClipMatch.Gap(at < 0 ? phoneGap : at, copy, frames, 0));
        }
        new ClipComparison(versions, gaps, playPhone, playCopy);
    }

    private ClipComparison(View versions, List<ClipMatch.Gap> gaps, LongConsumer playPhone, LongConsumer playCopy) {
        this.gaps = gaps;
        info = versions.findViewById(R.id.matchInfo);
        versions.findViewById(R.id.matchPanel).setVisibility(View.VISIBLE);
        versions.findViewById(R.id.gapControls).setVisibility(gaps.size() > 1 ? View.VISIBLE : View.GONE);
        versions.findViewById(R.id.previousGap).setOnClickListener(v -> select(index - 1));
        versions.findViewById(R.id.nextGap).setOnClickListener(v -> select(index + 1));
        versions.findViewById(R.id.playPhoneMatch).setOnClickListener(v -> playPhone.accept(gaps.get(index).phoneMs));
        versions.findViewById(R.id.playMatch).setOnClickListener(v -> playCopy.accept(gaps.get(index).copyMs));
        select(ClipMatch.longest(gaps));
    }

    private void select(int i) {
        index = Math.floorMod(i, gaps.size());
        ClipMatch.Gap gap = gaps.get(index);
        String count = gaps.size() > 1 ? " " + (index + 1) + " of " + gaps.size() : "";
        String length = gap.durationUs > 0 ? " · " + Math.round(gap.durationUs / 1000.0) + "\u00a0ms" : "";
        info.setText("Phone gap" + count + length + "\nPhone\u00a0" + time(gap.phoneMs) + " · PC\u00a0" + time(gap.copyMs)
                + "\n" + gap.frames + (gap.frames == 1 ? " extra PC frame" : " extra PC frames"));
    }

    private static String time(long ms) {
        return String.format(Locale.US, "%d:%02d.%02d", ms / 60000, ms / 1000 % 60, ms / 10 % 100);
    }
}
