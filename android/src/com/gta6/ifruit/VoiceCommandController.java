package com.gta6.ifruit;

import android.Manifest;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.speech.RecognitionListener;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;

import java.util.ArrayList;
import java.util.Locale;
import java.util.function.Consumer;

/**
 * Push-to-talk local voice command controller (P8).
 * Uses on-device recognition and only emits
 * strictly allowlisted {@link VoiceCommand.Result} values.
 */
final class VoiceCommandController {
    interface Listener {
        void onListeningChanged(boolean listening);
        Consumer<VoiceCommand.Result> captureCommandTarget();
        void onFeedback(String message);
        void onPermissionRequired();
    }

    private final Context context;
    private final Listener listener;
    private final Handler main = new Handler(Looper.getMainLooper());
    private Session active;
    private boolean useUsEnglish;

    VoiceCommandController(Context context, Listener listener) {
        this.context = context.getApplicationContext();
        this.listener = listener;
    }

    void toggle() {
        if (active != null) stop();
        else start();
    }

    void start() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            main.post(this::start);
            return;
        }
        if (!Config.voiceCommandsEnabled(context) || active != null) return;
        if (Build.VERSION.SDK_INT < 31 || !SpeechRecognizer.isRecognitionAvailable(context)
                || !SpeechRecognizer.isOnDeviceRecognitionAvailable(context)) {
            listener.onFeedback("On-device speech recognition unavailable");
            return;
        }
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                != PackageManager.PERMISSION_GRANTED) {
            listener.onPermissionRequired();
            return;
        }

        startSession(listener.captureCommandTarget(), useUsEnglish
                || !Locale.ENGLISH.getLanguage().equals(Locale.getDefault().getLanguage()));
    }

    private void startSession(Consumer<VoiceCommand.Result> dispatch, boolean usEnglish) {
        Intent intent = new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH);
        intent.putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM);
        // Let the on-device provider use the phone's English model first.
        if (usEnglish) intent.putExtra(RecognizerIntent.EXTRA_LANGUAGE, Locale.US.toLanguageTag());
        intent.putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true);
        intent.putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 5);
        intent.putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, false);
        try {
            Session session = new Session(SpeechRecognizer.createOnDeviceSpeechRecognizer(context),
                    dispatch, usEnglish);
            active = session;
            session.recognizer.setRecognitionListener(session);
            listener.onListeningChanged(true);
            session.recognizer.startListening(intent);
        } catch (RuntimeException unavailable) {
            stop();
            listener.onFeedback("Could not start on-device speech recognition");
        }
    }

    void stop() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            main.post(this::stop);
            return;
        }
        if (active != null) finish(active, true);
    }

    private boolean finish(Session session, boolean cancel) {
        if (active != session) return false;
        active = null;
        try {
            if (cancel) session.recognizer.cancel();
        } catch (RuntimeException ignored) {
            // The service may already be unbound.
        }
        try {
            session.recognizer.destroy();
        } catch (RuntimeException ignored) {
            // The provider may have disappeared during recognition.
        }
        listener.onListeningChanged(false);
        return true;
    }

    private final class Session implements RecognitionListener {
        final SpeechRecognizer recognizer;
        final Consumer<VoiceCommand.Result> dispatch;
        final boolean usEnglish;

        Session(SpeechRecognizer recognizer, Consumer<VoiceCommand.Result> dispatch, boolean usEnglish) {
            this.recognizer = recognizer;
            this.dispatch = dispatch;
            this.usEnglish = usEnglish;
        }

        @Override public void onReadyForSpeech(Bundle params) {
            if (active == this) useUsEnglish = usEnglish;
        }
        @Override public void onBeginningOfSpeech() {}
        @Override public void onRmsChanged(float rmsdB) {}
        @Override public void onBufferReceived(byte[] buffer) {}
        @Override public void onEndOfSpeech() {}

        @Override public void onError(int error) {
            if (!finish(this, false)) return;
            switch (error) {
                case SpeechRecognizer.ERROR_SPEECH_TIMEOUT:
                    listener.onFeedback("No speech detected");
                    break;
                case SpeechRecognizer.ERROR_NO_MATCH:
                    listener.onFeedback("Didn't catch that");
                    break;
                case SpeechRecognizer.ERROR_RECOGNIZER_BUSY:
                    listener.onFeedback("Microphone busy");
                    break;
                case SpeechRecognizer.ERROR_AUDIO:
                    listener.onFeedback("Audio input error");
                    break;
                case SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS:
                    listener.onFeedback("Microphone access unavailable");
                    break;
                case SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE:
                case SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED:
                    if (usEnglish) {
                        listener.onFeedback("On-device English speech model unavailable");
                    } else {
                        // The provider may still be releasing the previous session.
                        useUsEnglish = true;
                        listener.onFeedback("Tap again to use on-device English (US)");
                    }
                    break;
                case SpeechRecognizer.ERROR_CLIENT:
                case SpeechRecognizer.ERROR_NETWORK:
                case SpeechRecognizer.ERROR_NETWORK_TIMEOUT:
                case SpeechRecognizer.ERROR_SERVER:
                case SpeechRecognizer.ERROR_SERVER_DISCONNECTED:
                    listener.onFeedback("On-device speech recognition unavailable");
                    break;
                default:
                    listener.onFeedback("Didn't catch that");
                    break;
            }
        }

        @Override public void onResults(Bundle results) {
            if (!finish(this, false)) return;
            ArrayList<String> matches = results == null
                    ? null : results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
            dispatch.accept(VoiceCommand.parseBest(matches));
        }

        @Override public void onPartialResults(Bundle partialResults) {}
        @Override public void onEvent(int eventType, Bundle params) {}
    }
}
