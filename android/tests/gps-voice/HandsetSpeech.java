// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import android.app.Activity;
import android.app.Instrumentation;
import android.os.Bundle;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
import android.speech.tts.Voice;
import java.io.File;
import java.io.RandomAccessFile;
import java.util.Locale;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;

/** Silent test. Only synthesized audio enters the private scratch file. */
public final class HandsetSpeech extends Instrumentation {
    private final ArrayBlockingQueue<String> events = new ArrayBlockingQueue<>(8);

    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        start();
    }

    private void expect(String id) throws Exception {
        String event = events.poll(15, TimeUnit.SECONDS);
        if (!id.equals(event)) throw new Exception("Expected " + id + ", received " + event);
    }

    @Override public void onStart() {
        Bundle result = new Bundle();
        int code = Activity.RESULT_CANCELED;
        TextToSpeech tts = null;
        try {
            tts = new TextToSpeech(getTargetContext(), status ->
                    events.offer(status == TextToSpeech.SUCCESS ? "ready" : "initialization failed"));
            expect("ready");
            // INSERT_GPS_VOICE_SELECTION
            if (chosen == null || tts.setVoice(chosen) != TextToSpeech.SUCCESS)
                throw new Exception("No installed local English voice");
            Voice active = tts.getVoice();
            if (active == null || active.isNetworkConnectionRequired()
                    || !chosen.getName().equals(active.getName()))
                throw new Exception("Selected voice did not become active");
            result.putString("language", active.getLocale().toLanguageTag());
            result.putString("engine", tts.getDefaultEngine());
            tts.setOnUtteranceProgressListener(new UtteranceProgressListener() {
                @Override public void onStart(String id) {}
                @Override public void onDone(String id) { events.offer(id); }
                @Override public void onError(String id) { events.offer("synthesis failed"); }
            });
            Handset.Drive turn = new Handset.Drive(200,45,10,1500,10,350,"right",100,"left",40);
            render(tts, result, "metric", GpsPlan.Cue.RIGHT_SOON.speech(turn, false));
            render(tts, result, "imperial", GpsPlan.Cue.RIGHT_SOON.speech(turn, true));
            for (int ahead : new int[]{50, 70}) {
                Handset.Drive close = new Handset.Drive(200,45,10,1500,10,350,"right",ahead,"left",40);
                render(tts, result, "preview_" + ahead, GpsPlan.Cue.RIGHT_SOON.speech(close, false));
            }
            render(tts, result, "urgent", GpsPlan.Cue.RIGHT.speech(turn, false));
            render(tts, result, "arrival", GpsPlan.Cue.ARRIVED.speech(turn, false));
            code = Activity.RESULT_OK;
        } catch (Exception e) {
            result.putString("failure", e.getMessage());
        } finally {
            if (tts != null) tts.shutdown();
            finish(code, result);
        }
    }

    private void render(TextToSpeech tts, Bundle result, String id, String text) throws Exception {
        File file = File.createTempFile("speech", ".wav", getTargetContext().getCacheDir());
        try {
            if (tts.synthesizeToFile(text, new Bundle(), file, id) != TextToSpeech.SUCCESS)
                throw new Exception("Engine refused " + id);
            expect(id);
            // Android's file callback writes a PCM WAV with a 44-byte header.
            try (RandomAccessFile wav = new RandomAccessFile(file, "r")) {
                if (wav.readInt() != 0x52494646) throw new Exception("Missing RIFF header");
                wav.seek(28);
                int rate = Integer.reverseBytes(wav.readInt());
                wav.seek(34);
                if (rate <= 0 || Short.reverseBytes(wav.readShort()) != 16)
                    throw new Exception("Expected 16-bit PCM");
                wav.seek(44);
                int loud = 0;
                byte[] buf = new byte[4096];
                for (int n; (n = wav.read(buf)) > 0; )
                    for (int i=0; i+1<n; i+=2)
                        if (Math.abs((buf[i+1] << 8) | (buf[i] & 255)) > 256) loud++;
                long ms = (wav.length()-44)*1000/rate;
                if (ms < 150 || loud < 100) throw new Exception("Empty or quiet " + id);
                result.putLong(id + "_ms", ms);
            }
        } finally {
            file.delete();
        }
    }
}
