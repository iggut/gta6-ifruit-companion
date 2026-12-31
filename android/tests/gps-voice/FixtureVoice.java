// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit.testvoice;

import android.media.AudioFormat;
import android.speech.tts.SynthesisCallback;
import android.speech.tts.SynthesisRequest;
import android.speech.tts.TextToSpeech;
import android.speech.tts.TextToSpeechService;
import android.util.Log;
import android.speech.tts.Voice;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.io.InputStream;

/** Disposable AVD only. Play a locally synthesized preview and fail the urgent cue. */
public final class FixtureVoice extends TextToSpeechService {
    @Override protected String[] onGetLanguage() { return new String[]{"eng", "USA", ""}; }
    @Override protected int onIsLanguageAvailable(String language, String country, String variant) {
        if (!"eng".equals(language)) return TextToSpeech.LANG_NOT_SUPPORTED;
        return "USA".equals(country) ? TextToSpeech.LANG_COUNTRY_AVAILABLE : TextToSpeech.LANG_AVAILABLE;
    }
    @Override protected int onLoadLanguage(String language, String country, String variant) {
        return onIsLanguageAvailable(language, country, variant);
    }
    @Override public List<Voice> onGetVoices() {
        Log.i("FixtureVoice", "listing local English");
        return Collections.singletonList(new Voice("en-US", Locale.US, Voice.QUALITY_NORMAL,
                Voice.LATENCY_NORMAL, false, Collections.emptySet()));
    }

    @Override public int onLoadVoice(String name) {
        Log.i("FixtureVoice", "load " + name);
        return "en-US".equals(name) ? TextToSpeech.SUCCESS : TextToSpeech.ERROR;
    }

    @Override protected void onStop() {}

    @Override protected void onSynthesizeText(SynthesisRequest request, SynthesisCallback callback) {
        String phrase = request.getCharSequenceText().toString();
        if (phrase.equals("Turn right now.")) {
            Log.i("FixtureVoice", "urgent error");
            callback.error();
            return;
        }
        String file;
        if (phrase.equals("In 100 meters, turn right. Then turn left.")) file = "metric";
        else if (phrase.equals("In 325 feet, turn right. Then turn left.")) file = "imperial";
        else if (phrase.equals("In 70 meters, turn right.")) file = "singleMetric";
        else if (phrase.equals("In 225 feet, turn right.")) file = "singleImperial";
        else if (phrase.equals("Prepare to turn right.")) file = "short";
        else {
            Log.e("FixtureVoice", "unexpected phrase");
            callback.error();
            return;
        }
        Log.i("FixtureVoice", "preview " + file);
        try (InputStream pcm = getAssets().open(file)) {
            if (callback.start(22050, AudioFormat.ENCODING_PCM_16BIT, 1) != TextToSpeech.SUCCESS) return;
            byte[] buffer = new byte[callback.getMaxBufferSize()];
            for (int n; (n = pcm.read(buffer)) > 0; )
                if (callback.audioAvailable(buffer, 0, n) != TextToSpeech.SUCCESS) return;
            callback.done();
        } catch (java.io.IOException failure) {
            callback.error();
        }
    }
}
