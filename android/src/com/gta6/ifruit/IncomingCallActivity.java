package com.gta6.ifruit;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.media.AudioManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/**
 * Full-screen game phone call UI. Supports both legacy ringing-only previews and
 * live interactive story phone calls (Answer/Decline -> in-place Connected view with
 * live timer, Earpiece/Speakerphone toggle, PC Audio fail-open toggle, and Hang up).
 */
public final class IncomingCallActivity extends Activity implements StoryCallController.Listener {
    private String ticket;
    private boolean storyMode;
    private TextView header, name, subtitle;
    private ImageView portrait;
    private LinearLayout actions;
    private Button speakerBtn, pcBtn, answerSpeakerBtn, answerEarpieceBtn, endBtn;
    private Bitmap last;
    private boolean renderedConnected;
    private final Handler ui = new Handler(Looper.getMainLooper());

    private int dp(int n) { return Math.round(n * getResources().getDisplayMetrics().density); }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        bind(getIntent());
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        bind(intent);
    }

    private void bind(Intent intent) {
        StoryCallController.get().removeListener(this);
        renderedConnected = false;
        speakerBtn = answerSpeakerBtn = answerEarpieceBtn = pcBtn = endBtn = null;
        ticket = intent.getData() == null ? null : intent.getData().getLastPathSegment();
        storyMode = intent.getData() != null && "story".equals(intent.getData().getHost());
        setShowWhenLocked(true);
        setTurnScreenOn(true);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);

        if (storyMode) {
            StoryCallController.get().init(this);
            StoryCallController.Snapshot snap = StoryCallController.get().snapshot();
            if (!snap.matches(ticket)) {
                finish();
                return;
            }
            buildShell(snap.call.name);
            StoryCallController.get().addListener(this);
            if ("STORY_ANSWER".equals(intent.getAction())) {
                boolean useSpeaker = intent.getBooleanExtra("speaker", Config.storyCallSpeakerDefault(this));
                intent.setAction(null);
                StoryCallController.get().answer(ticket, useSpeaker);
            }
            return;
        }

        HandsetService call = HandsetService.incoming(ticket);
        if (call == null) {
            finish();
            return;
        }
        buildShell(call.displayName());
        header.setText("iFruit  ·  Incoming game call");
        subtitle.setText(call.actionable() ? "iFruit Companion" : "Answer in the game");
        actions.removeAllViews();
        if (call.actionable()) {
            legacyAction("Decline", "DECLINE", getColor(R.color.callDecline));
            legacyAction("Answer", "ANSWER", getColor(R.color.callAnswer));
        } else {
            legacyAction("Silence", "SILENCE", getColor(R.color.callRoute));
        }
    }

    private void buildShell(String callerName) {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setGravity(Gravity.CENTER);
        root.setPadding(dp(18), dp(30), dp(18), dp(30));
        root.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
                new int[] {0xff312d55, 0xff101222, 0xff080a12}));

        Typeface medium = Typeface.create("sans-serif-medium", Typeface.NORMAL);
        header = text(root, "iFruit  ·  Call", 16, getColor(R.color.fruitPrimary));
        header.setTypeface(medium);
        int size = Math.min(dp(150), getResources().getDisplayMetrics().heightPixels / 5);
        portrait = new ImageView(this);
        portrait.setScaleType(ImageView.ScaleType.CENTER_CROP);
        portrait.setClipToOutline(true);
        portrait.setBackground(oval(0xff4a4278));
        portrait.setImageResource(R.drawable.ic_handset);
        last = null;
        LinearLayout.LayoutParams image = new LinearLayout.LayoutParams(size, size);
        image.setMargins(0, dp(25), 0, dp(14));
        root.addView(portrait, image);

        name = text(root, callerName, 32, getColor(R.color.fruitInk));
        name.setMaxLines(2);
        name.setEllipsize(TextUtils.TruncateAt.END);
        name.setTypeface(medium);
        name.setLetterSpacing(-0.025f);

        subtitle = text(root, "", 16, getColor(R.color.fruitSecondary));
        subtitle.setTypeface(medium);
        actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.VERTICAL);
        actions.setGravity(Gravity.CENTER_HORIZONTAL);
        LinearLayout.LayoutParams actParams = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        actParams.topMargin = dp(28);
        root.addView(actions, actParams);

        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.addView(root);
        setContentView(scroll);
    }

    @Override public void onStoryCallChanged(StoryCallController.Snapshot snap) {
        if (!storyMode) return;
        if (!snap.matches(ticket)) {
            finish();
            return;
        }
        renderStory(snap);
    }

    private void renderStory(StoryCallController.Snapshot snap) {
        CompanionClient.StoryCall c = snap.call;
        if (c == null || name == null) return;
        if (!name.getText().equals(c.name)) name.setText(c.name);
        if (snap.portrait != last) {
            last = snap.portrait;
            if (last == null) portrait.setImageResource(R.drawable.ic_handset);
            else portrait.setImageBitmap(last);
        }
        // Keep the same buttons throughout each phase. Replacing a view on
        // each heartbeat can cancel a press between ACTION_DOWN and ACTION_UP.
        if (endBtn == null || renderedConnected != c.connected()) {
            renderedConnected = c.connected();
            actions.removeAllViews();
            String bound = snap.ticket;
            StoryCallController controller = StoryCallController.get();
            LinearLayout row = new LinearLayout(this);
            row.setGravity(Gravity.CENTER);
            actions.addView(row, new LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
            if (c.connected()) {
                header.setText("iFruit  ·  Story call");
                speakerBtn = pillButton("Speaker", getColor(R.color.callNeutral), () -> controller.toggleSpeaker(bound));
                answerSpeakerBtn = answerEarpieceBtn = null;
                pcBtn = pillButton("PC audio", getColor(R.color.callNeutral), () -> controller.togglePcAudio(bound));
                row.addView(speakerBtn, pillParams(dp(5)));
                row.addView(pcBtn, pillParams(dp(5)));
                endBtn = pillButton("End call", getColor(R.color.callDecline), () -> controller.end(bound, false));
                actions.addView(endBtn, bottomButton());
            } else {
                header.setText("iFruit  ·  Incoming call");
                speakerBtn = pcBtn = null;
                answerSpeakerBtn = pillButton("Speaker", getColor(R.color.callAnswer), () -> controller.answer(bound, true));
                answerEarpieceBtn = pillButton("Earpiece", getColor(R.color.callEarpiece), () -> controller.answer(bound, false));
                row.addView(answerSpeakerBtn, pillParams(dp(5)));
                row.addView(answerEarpieceBtn, pillParams(dp(5)));
                endBtn = pillButton("Decline", getColor(R.color.callDecline), () -> controller.end(bound, true));
                actions.addView(endBtn, bottomButton());
            }
        }
        setVolumeControlStream(c.connected() && snap.onPhone
                ? AudioManager.STREAM_VOICE_CALL : AudioManager.USE_DEFAULT_STREAM_TYPE);
        enabled(endBtn, !snap.busy && (c.ringing() ? c.canDecline : c.canHangup));
        if (c.connected()) {
            enabled(speakerBtn, !snap.busy && snap.onPhone);
            speakerBtn.setText(snap.speaker ? "Use earpiece" : "Use speaker");
            enabled(pcBtn, snap.mayRoute());
            pcBtn.setText(snap.onPhone ? "Use PC" : "Use phone");
            long secs = Math.max(0, (SystemClock.elapsedRealtime() - snap.connectedAtMs) / 1000L);
            subtitle.setText(String.format(java.util.Locale.US, "%02d:%02d  ·  %s", secs / 60, secs % 60, snap.route));
        } else {
            boolean canAns = snap.mayAnswer();
            enabled(answerSpeakerBtn, canAns);
            enabled(answerEarpieceBtn, canAns);
            subtitle.setText(snap.route + "  ·  Choose Speaker or Earpiece");
        }
    }

    private static void enabled(Button button, boolean enabled) {
        button.setEnabled(enabled);
        button.setAlpha(enabled ? 1f : 0.45f);
    }

    private LinearLayout.LayoutParams bottomButton() {
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(dp(180), dp(58));
        p.topMargin = dp(22);
        return p;
    }

    private LinearLayout.LayoutParams pillParams(int marginH) {
        int width = Math.min(dp(146), (getResources().getDisplayMetrics().widthPixels - dp(36)) / 2 - 2 * marginH);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(width, dp(58));
        p.setMargins(marginH, 0, marginH, 0);
        return p;
    }

    private Button pillButton(String label, int color, Runnable onClick) {
        Button button = new Button(this, null, 0, R.style.CallAction);
        button.setText(label);
        button.setBackgroundTintList(android.content.res.ColorStateList.valueOf(color));
        button.setFilterTouchesWhenObscured(true);
        StandbyDock.tactile(button);
        button.setOnClickListener(v -> onClick.run());
        return button;
    }

    private TextView text(LinearLayout parent, String label, int sp, int color) {
        TextView view = new TextView(this);
        view.setGravity(Gravity.CENTER);
        view.setTextColor(color);
        view.setTextSize(sp);
        view.setText(label);
        parent.addView(view);
        return view;
    }

    private GradientDrawable oval(int color) {
        GradientDrawable d = new GradientDrawable();
        d.setShape(GradientDrawable.OVAL);
        d.setColor(color);
        return d;
    }

    private void legacyAction(String label, String command, int color) {
        String bound = ticket;
        LinearLayout row;
        if (actions.getChildCount() == 0) {
            row = new LinearLayout(this);
            row.setGravity(Gravity.CENTER);
            actions.addView(row);
        } else {
            row = (LinearLayout) actions.getChildAt(0);
        }
        Button button = pillButton(label, color, () -> {
            HandsetService call = HandsetService.incoming(bound);
            if (call != null) call.respond(bound, command);
            finish();
        });
        row.addView(button, pillParams(dp(6)));
    }

    private final Runnable refresh = new Runnable() {
        public void run() {
            if (storyMode) {
                StoryCallController.Snapshot snap = StoryCallController.get().snapshot();
                if (!snap.matches(ticket)) {
                    finish();
                    return;
                }
                if (snap.call.connected()) renderStory(snap);
                ui.postDelayed(this, 500);
                return;
            }
            HandsetService call = HandsetService.incoming(ticket);
            if (call == null || name == null) {
                finish();
                return;
            }
            if (!name.getText().equals(call.displayName())) name.setText(call.displayName());
            Bitmap next = call.displayPhoto();
            if (next != last) {
                last = next;
                if (next == null) portrait.setImageResource(R.drawable.ic_handset);
                else portrait.setImageBitmap(next);
            }
            ui.postDelayed(this, 120);
        }
    };

    @Override protected void onStart() {
        super.onStart();
        if (!isFinishing()) refresh.run();
    }

    @Override protected void onStop() {
        ui.removeCallbacks(refresh);
        super.onStop();
    }

    @Override protected void onDestroy() {
        StoryCallController.get().removeListener(this);
        super.onDestroy();
    }
}
