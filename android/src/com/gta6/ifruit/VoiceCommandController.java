package com.gta6.ifruit;

import android.Manifest;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.MediaRecorder;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.speech.RecognitionListener;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;

import java.io.IOException;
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
    private boolean captureMicrophone;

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
            if (captureMicrophone) {
                session.microphone = new MicrophoneInput();
                session.microphone.configure(intent);
            }
            session.recognizer.setRecognitionListener(session);
            listener.onListeningChanged(true);
            session.recognizer.startListening(intent);
            if (session.microphone != null) {
                session.microphone.start(() -> main.post(
                        () -> session.onError(SpeechRecognizer.ERROR_AUDIO)));
            }
            main.postDelayed(session.listeningTimeout, 8000);
        } catch (IOException | RuntimeException unavailable) {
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
        main.removeCallbacks(session.listeningTimeout);
        if (session.microphone != null) session.microphone.close();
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
        final Runnable listeningTimeout = () -> handleError(SpeechRecognizer.ERROR_SPEECH_TIMEOUT, true);
        MicrophoneInput microphone;
        boolean heardSpeech;

        Session(SpeechRecognizer recognizer, Consumer<VoiceCommand.Result> dispatch, boolean usEnglish) {
            this.recognizer = recognizer;
            this.dispatch = dispatch;
            this.usEnglish = usEnglish;
        }

        @Override public void onReadyForSpeech(Bundle params) {
            if (active == this) useUsEnglish = usEnglish;
        }
        @Override public void onBeginningOfSpeech() {
            heardSpeech = true;
        }
        @Override public void onRmsChanged(float rmsdB) {}
        @Override public void onBufferReceived(byte[] buffer) {}
        @Override public void onEndOfSpeech() {}

        @Override public void onError(int error) {
            handleError(error, microphone != null);
        }

        private void handleError(int error, boolean cancel) {
            if (!finish(this, cancel)) return;
            if (Build.VERSION.SDK_INT >= 33 && microphone == null
                    && (error == SpeechRecognizer.ERROR_NO_MATCH
                    || error == SpeechRecognizer.ERROR_SPEECH_TIMEOUT
                    || error == SpeechRecognizer.ERROR_AUDIO)) {
                captureMicrophone = true;
                listener.onFeedback("Tap again to retry the microphone");
                return;
            }
            switch (error) {
                case SpeechRecognizer.ERROR_SPEECH_TIMEOUT:
                    listener.onFeedback(heardSpeech ? "Didn't catch that" : "No speech detected");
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
            dispatch.accept(parseResults(results));
        }

        @Override public void onSegmentResults(Bundle results) {
            if (microphone == null || active != this) return;
            VoiceCommand.Result command = parseResults(results);
            if (command.kind != VoiceCommand.Kind.UNKNOWN && finish(this, true)) {
                dispatch.accept(command);
            }
        }

        @Override public void onEndOfSegmentedSession() {
            if (finish(this, false)) listener.onFeedback("Didn't catch that");
        }

        private VoiceCommand.Result parseResults(Bundle results) {
            ArrayList<String> matches = results == null
                    ? null : results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
            return VoiceCommand.parseBest(matches);
        }

        @Override public void onPartialResults(Bundle partialResults) {}
        @Override public void onEvent(int eventType, Bundle params) {}
    }

    // Some Android audio policies deliver no speech to the service's own recorder.
    // In that case feed a foreground recording to the same on-device recognizer.
    private static final class MicrophoneInput {
        private static final int SAMPLE_RATE = 16000;
        private static final int CHANNELS = AudioFormat.CHANNEL_IN_MONO;
        private static final int ENCODING = AudioFormat.ENCODING_PCM_16BIT;
        private final ParcelFileDescriptor[] pipe = ParcelFileDescriptor.createPipe();
        private volatile boolean closed;

        MicrophoneInput() throws IOException {}

        void configure(Intent intent) {
            intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, pipe[0]);
            intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, 1);
            intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, ENCODING);
            intent.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, SAMPLE_RATE);
            intent.putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_AUDIO_SOURCE);
        }

        void start(Runnable onError) {
            new Thread(() -> record(onError), "ifruit-voice-input").start();
        }

        private void record(Runnable onError) {
            AudioRecord recorder = null;
            try (ParcelFileDescriptor.AutoCloseOutputStream output =
                         new ParcelFileDescriptor.AutoCloseOutputStream(pipe[1])) {
                int minimum = AudioRecord.getMinBufferSize(SAMPLE_RATE, CHANNELS, ENCODING);
                if (minimum <= 0) throw new IOException("Microphone format unavailable");
                recorder = new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION,
                        SAMPLE_RATE, CHANNELS, ENCODING, Math.max(minimum, 6400));
                if (closed) return;
                recorder.startRecording();
                short[] samples = new short[400];
                byte[] bytes = new byte[samples.length * Short.BYTES];
                while (!closed) {
                    int count = recorder.read(samples, 0, samples.length, AudioRecord.READ_BLOCKING);
                    if (count <= 0) throw new IOException("Microphone read failed");
                    for (int i = 0; i < count; i++) {
                        bytes[i * 2] = (byte) samples[i];
                        bytes[i * 2 + 1] = (byte) (samples[i] >> 8);
                    }
                    output.write(bytes, 0, count * Short.BYTES);
                }
            } catch (IOException | RuntimeException unavailable) {
                if (!closed) onError.run();
            } finally {
                if (recorder != null) recorder.release();
            }
        }

        void close() {
            closed = true;
            for (ParcelFileDescriptor descriptor : pipe) {
                try {
                    descriptor.close();
                } catch (IOException ignored) {
                    // The recording thread or recognizer may already have closed the pipe.
                }
            }
        }
    }
}
