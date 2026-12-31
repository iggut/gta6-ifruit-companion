package com.gta6.ifruit;

import android.app.Instrumentation;
import android.os.Bundle;
import java.io.IOException;

public final class CallOutputCheck extends Instrumentation {
    @Override public void onCreate(Bundle args) { super.onCreate(args); start(); }

    @Override public void onStart() {
        Bundle result = new Bundle();
        int passed = 0;
        for (int rate : new int[]{24000, 48000}) {
            try (StoryCallOutput output = new StoryCallOutput(getTargetContext(), rate)) {
                for (boolean speaker : new boolean[]{false, true, false}) {
                    String name = rate + "_" + (speaker ? "speaker" : "earpiece") + result.size();
                    try {
                        output.select(speaker);
                        for (int i = 0; i < 25; i++) output.write(new short[rate / 50]);
                        result.putString(name, "verified 500 ms silent PCM");
                        passed++;
                    } catch (IOException e) {
                        result.putString(name, e.getMessage());
                    }
                }
            }
        }
        finish(passed == 6 ? -1 : 0, result);
    }
}
