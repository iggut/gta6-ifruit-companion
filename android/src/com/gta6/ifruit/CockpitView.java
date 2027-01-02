package com.gta6.ifruit;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.drawable.Drawable;
import android.text.TextUtils;
import android.util.AttributeSet;
import android.view.Gravity;
import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

/**
 * CarPlay / Android Auto-style side panel shown alongside the GPS map on landscape
 * phones and unfolded/tablet displays (P8). Reuses the Fruit design system tokens
 * and enforces minimum 48dp touch targets across all interactive controls.
 */
public final class CockpitView extends ScrollView {
    static final class Station {
        final String name;
        final String genre;

        Station(String name, String genre) {
            this.name = name == null ? "" : name;
            this.genre = genre == null ? "" : genre;
        }
    }

    interface Callbacks {
        void onToggleUnits();
        void onPromptAction(PhonePrompt.Action action);
        void onStationStep(int delta);
        void onVoiceTap();
    }

    private static final String DEFAULT_VOICE_HINT =
            "Say \u201cNavigate to garage\u201d, \u201cClear pin\u201d or \u201cAnswer call\u201d";

    private final float density;
    private final LinearLayout container;
    private final View compact, collapseButton;
    private final TextView compactSpeed, compactDetail;
    private boolean expanded, alertExpanded, voiceEnabled;
    private int heightLimit;
    private int heightOverride = -1;
    private android.animation.ValueAnimator heightAnim;

    // Telemetry card
    private final LinearLayout telemetryCard;
    private final TextView unitsButton;
    private final TextView speedText;
    private final ImageView maneuverIcon;
    private final TextView maneuverTitle;
    private final TextView maneuverDetail;
    private int lastIconRes;

    // Alert / call card
    private final LinearLayout alertCard;
    private final TextView alertTitle;
    private final TextView alertSubtitle;
    private final Button alertBtnA;
    private final Button alertBtnB;
    private final Button alertBtnC;
    private boolean alertVisible;

    // Radio station strip
    private final LinearLayout radioCard;
    private final TextView stationName;
    private final TextView stationGenre;
    private final ArrayList<Station> stations = new ArrayList<>();
    private int stationIndex;

    // Voice push-to-talk card
    private final LinearLayout voiceCard;
    private final Button voiceButton;
    private final TextView voiceStatus;

    private Callbacks callbacks;

    public CockpitView(Context context, AttributeSet attrs) {
        super(context, attrs);
        density = context.getResources().getDisplayMetrics().density;
        setVerticalScrollBarEnabled(false);

        container = new LinearLayout(context);
        container.setOrientation(LinearLayout.VERTICAL);
        addView(container, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        compact = LayoutInflater.from(context).inflate(R.layout.gps_cockpit_compact, container, false);
        compactSpeed = compact.findViewById(R.id.cockpitCompactSpeed);
        compactDetail = compact.findViewById(R.id.cockpitCompactDetail);
        FruitMotion.tactile(compact, 0.96f);
        compact.setOnClickListener(v -> setExpanded(true));
        container.addView(compact);

        // 1. Telemetry card
        telemetryCard = makeCard(context, R.drawable.gps_panel);
        LinearLayout topRow = new LinearLayout(context);
        topRow.setOrientation(LinearLayout.HORIZONTAL);
        topRow.setGravity(Gravity.CENTER_VERTICAL);
        TextView eyebrow = makeEyebrow(context, "DRIVING COCKPIT");
        eyebrow.setEllipsize(TextUtils.TruncateAt.END);
        topRow.addView(eyebrow, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        ImageButton collapse = new ImageButton(context);
        collapse.setId(R.id.cockpitCollapse);
        collapse.setImageResource(R.drawable.gps_ic_chevron);
        collapse.setScaleType(ImageView.ScaleType.CENTER);
        collapse.setRotation(-90f);
        collapse.setBackgroundResource(R.drawable.gps_button);
        collapse.setContentDescription("Collapse driving cockpit");
        FruitMotion.tactile(collapse, 0.90f);
        collapse.setOnClickListener(v -> setExpanded(false));
        collapseButton = collapse;
        LinearLayout.LayoutParams collapseLp = new LinearLayout.LayoutParams(dp(48), dp(48));
        collapseLp.setMarginStart(dp(6));
        topRow.addView(collapse, collapseLp);
        telemetryCard.addView(topRow);

        LinearLayout speedRow = new LinearLayout(context);
        speedRow.setOrientation(LinearLayout.HORIZONTAL);
        speedRow.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams speedRowLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        speedRowLp.topMargin = dp(2);
        speedRowLp.bottomMargin = dp(10);

        speedText = new TextView(context, null, 0, R.style.FruitHeadline);
        speedText.setText("\u2014");
        speedText.setTextColor(context.getColor(R.color.fruitMint));
        speedText.setTextSize(32f);
        speedText.setMaxLines(1);
        speedText.setAutoSizeTextTypeUniformWithConfiguration(20, 32, 1, android.util.TypedValue.COMPLEX_UNIT_SP);
        speedRow.addView(speedText, new LinearLayout.LayoutParams(0, dp(48), 1f));

        unitsButton = new Button(context, null, 0, R.style.FruitAction);
        unitsButton.setId(R.id.cockpitUnits);
        unitsButton.setText("km/h");
        unitsButton.setAllCaps(false);
        unitsButton.setBackgroundResource(R.drawable.gps_button);
        unitsButton.setTextColor(context.getColor(R.color.fruitInk));
        unitsButton.setTextSize(13f);
        unitsButton.setMinHeight(dp(48));
        unitsButton.setMinimumHeight(dp(48));
        unitsButton.setMinWidth(dp(60));
        unitsButton.setPadding(dp(12), 0, dp(12), 0);
        unitsButton.setContentDescription("Toggle speed units");
        StandbyDock.tactile(unitsButton);
        unitsButton.setOnClickListener(v -> {
            if (callbacks != null) callbacks.onToggleUnits();
        });
        LinearLayout.LayoutParams unitsLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(48));
        unitsLp.setMarginStart(dp(8));
        speedRow.addView(unitsButton, unitsLp);
        telemetryCard.addView(speedRow, speedRowLp);

        LinearLayout turnRow = new LinearLayout(context);
        turnRow.setOrientation(LinearLayout.HORIZONTAL);
        turnRow.setGravity(Gravity.CENTER_VERTICAL);
        maneuverIcon = new ImageView(context);
        maneuverIcon.setBackgroundResource(R.drawable.gps_button);
        maneuverIcon.setPadding(dp(8), dp(8), dp(8), dp(8));
        maneuverIcon.setImageResource(R.drawable.gps_ic_pin);
        maneuverIcon.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        turnRow.addView(maneuverIcon, new LinearLayout.LayoutParams(dp(42), dp(42)));

        LinearLayout turnText = new LinearLayout(context);
        turnText.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams turnTextLp = new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        turnTextLp.setMarginStart(dp(10));
        maneuverTitle = new TextView(context, null, 0, R.style.FruitHeadline);
        maneuverTitle.setText("Navigation");
        maneuverTitle.setTextColor(context.getColor(R.color.fruitInk));
        maneuverTitle.setTextSize(17f);
        maneuverTitle.setMaxLines(1);
        maneuverTitle.setEllipsize(TextUtils.TruncateAt.END);
        maneuverDetail = new TextView(context, null, 0, R.style.Label);
        maneuverDetail.setText("Waiting for route\u2026");
        maneuverDetail.setTextColor(context.getColor(R.color.fruitSecondary));
        maneuverDetail.setTextSize(13f);
        maneuverDetail.setMaxLines(2);
        maneuverDetail.setEllipsize(TextUtils.TruncateAt.END);
        turnText.addView(maneuverTitle);
        turnText.addView(maneuverDetail);
        turnRow.addView(turnText, turnTextLp);
        telemetryCard.addView(turnRow);
        container.addView(telemetryCard, cardParams(false));

        // 2. Active Call / Offer Card
        alertCard = makeCard(context, R.drawable.notice);
        alertCard.setVisibility(View.GONE);
        alertTitle = new TextView(context, null, 0, R.style.FruitHeadline);
        alertTitle.setTextColor(context.getColor(R.color.fruitInk));
        alertTitle.setTextSize(16f);
        alertTitle.setMaxLines(1);
        alertTitle.setEllipsize(TextUtils.TruncateAt.END);
        alertSubtitle = new TextView(context, null, 0, R.style.Label);
        alertSubtitle.setTextColor(context.getColor(R.color.fruitSecondary));
        alertSubtitle.setTextSize(13f);
        alertSubtitle.setMaxLines(3);
        alertSubtitle.setEllipsize(TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams alertSubLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        alertSubLp.topMargin = dp(2);
        alertCard.addView(alertTitle);
        alertCard.addView(alertSubtitle, alertSubLp);

        LinearLayout alertRow = new LinearLayout(context);
        alertRow.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout.LayoutParams alertRowLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        alertRowLp.topMargin = dp(10);
        alertBtnA = makeCallButton(context);
        alertBtnB = makeCallButton(context);
        alertBtnC = makeCallButton(context);
        Button[] callButtons = {alertBtnA, alertBtnB, alertBtnC};
        for (int i = 0; i < callButtons.length; i++) {
            LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(0, dp(48), 1f);
            bp.setMarginStart(i == 0 ? 0 : dp(4));
            bp.setMarginEnd(i == callButtons.length - 1 ? 0 : dp(4));
            alertRow.addView(callButtons[i], bp);
        }
        alertCard.addView(alertRow, alertRowLp);
        container.addView(alertCard, cardParams(true));

        // 3. Radio Station Strip
        radioCard = makeCard(context, R.drawable.gps_panel);
        radioCard.setVisibility(View.GONE);
        radioCard.addView(makeEyebrow(context, "RADIO \u00b7 VICEDRIVE"));
        LinearLayout radioRow = new LinearLayout(context);
        radioRow.setOrientation(LinearLayout.HORIZONTAL);
        radioRow.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams radioRowLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        radioRowLp.topMargin = dp(8);

        Button prevBtn = makeCircleIconButton(context, "\u2039", "Previous station");
        prevBtn.setOnClickListener(v -> {
            if (callbacks != null) callbacks.onStationStep(-1);
        });
        radioRow.addView(prevBtn, new LinearLayout.LayoutParams(dp(48), dp(48)));

        LinearLayout stationInfo = new LinearLayout(context);
        stationInfo.setOrientation(LinearLayout.VERTICAL);
        stationInfo.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams stLp = new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        stLp.setMarginStart(dp(8));
        stLp.setMarginEnd(dp(8));
        stationName = new TextView(context, null, 0, R.style.FruitHeadline);
        stationName.setTextColor(context.getColor(R.color.fruitInk));
        stationName.setTextSize(15f);
        stationName.setMaxLines(1);
        stationName.setGravity(Gravity.CENTER);
        stationName.setEllipsize(TextUtils.TruncateAt.END);
        stationGenre = new TextView(context, null, 0, R.style.Label);
        stationGenre.setTextColor(context.getColor(R.color.fruitSecondary));
        stationGenre.setTextSize(12f);
        stationGenre.setMaxLines(1);
        stationGenre.setGravity(Gravity.CENTER);
        stationGenre.setEllipsize(TextUtils.TruncateAt.END);
        stationInfo.addView(stationName);
        stationInfo.addView(stationGenre);
        radioRow.addView(stationInfo, stLp);

        Button nextBtn = makeCircleIconButton(context, "\u203a", "Next station");
        nextBtn.setOnClickListener(v -> {
            if (callbacks != null) callbacks.onStationStep(1);
        });
        radioRow.addView(nextBtn, new LinearLayout.LayoutParams(dp(48), dp(48)));
        radioCard.addView(radioRow, radioRowLp);
        container.addView(radioCard, cardParams(true));

        // 4. Push-to-Talk Voice Card
        voiceCard = makeCard(context, R.drawable.gps_panel);
        voiceCard.setVisibility(View.GONE);
        voiceButton = new Button(context, null, 0, R.style.FruitAction);
        voiceButton.setText("Push to talk");
        voiceButton.setAllCaps(false);
        voiceButton.setTextSize(15f);
        voiceButton.setGravity(Gravity.CENTER);
        voiceButton.setBackgroundResource(R.drawable.gps_button);
        voiceButton.setTextColor(context.getColor(R.color.fruitInk));
        voiceButton.setMinHeight(dp(48));
        voiceButton.setMinimumHeight(dp(48));
        voiceButton.setPadding(dp(16), 0, dp(16), 0);
        voiceButton.setCompoundDrawablePadding(dp(8));
        Drawable mic = context.getDrawable(R.drawable.gps_ic_mic);
        if (mic != null) {
            mic.mutate().setTint(context.getColor(R.color.fruitInk));
            voiceButton.setCompoundDrawablesRelativeWithIntrinsicBounds(mic, null, null, null);
        }
        StandbyDock.tactile(voiceButton);
        voiceButton.setOnClickListener(v -> {
            if (callbacks != null) callbacks.onVoiceTap();
        });
        voiceCard.addView(voiceButton, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(48)));

        voiceStatus = new TextView(context, null, 0, R.style.Label);
        voiceStatus.setText(DEFAULT_VOICE_HINT);
        voiceStatus.setTextColor(context.getColor(R.color.fruitSecondary));
        voiceStatus.setTextSize(12f);
        voiceStatus.setGravity(Gravity.CENTER);
        voiceStatus.setMaxLines(2);
        voiceStatus.setEllipsize(TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams vsLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        vsLp.topMargin = dp(8);
        voiceCard.addView(voiceStatus, vsLp);
        container.addView(voiceCard, 3, cardParams(true));
        updateCompact();
        updateCards();
    }

    void setCallbacks(Callbacks callbacks) {
        this.callbacks = callbacks;
    }

    void setHeightLimit(int pixels) {
        if (heightLimit == pixels) return;
        heightLimit = pixels;
        requestLayout();
    }

    @Override protected void onMeasure(int width, int height) {
        if (heightOverride >= 0) {
            super.onMeasure(width, MeasureSpec.makeMeasureSpec(heightOverride, MeasureSpec.EXACTLY));
            return;
        }
        if (heightLimit > 0) {
            int size = MeasureSpec.getSize(height);
            int limit = MeasureSpec.getMode(height) == MeasureSpec.UNSPECIFIED
                    ? heightLimit : Math.min(size, heightLimit);
            height = MeasureSpec.makeMeasureSpec(limit, MeasureSpec.AT_MOST);
        }
        super.onMeasure(width, height);
    }

    boolean hasAlert() { return alertVisible; }
    boolean hasStations() { return !stations.isEmpty(); }

    void updateControls(boolean voiceEnabled) {
        this.voiceEnabled = voiceEnabled;
        updateCards();
    }

    private void cancelHeightAnim() {
        android.animation.ValueAnimator anim = heightAnim;
        heightAnim = null;
        if (anim != null) anim.cancel();
        heightOverride = -1;
        for (int i = 0; i < container.getChildCount(); i++) {
            View child = container.getChildAt(i);
            child.animate().cancel();
            child.setAlpha(1f);
            child.setTranslationY(0f);
            child.setScaleX(1f);
            child.setScaleY(1f);
        }
    }

    private void setExpanded(boolean show) {
        boolean transferFocus = hasFocus();
        int fromHeight = getHeight();
        boolean canAnimate = FruitMotion.enabled() && isLaidOut() && getWidth() > 0 && fromHeight > 0;
        cancelHeightAnim();
        expanded = show;
        alertExpanded = false;
        HapticPlayer.feedback(this, android.view.HapticFeedbackConstants.CLOCK_TICK);
        updateCards();
        if (transferFocus) (show ? collapseButton : compact).requestFocus();
        if (!canAnimate) return;

        int wSpec = MeasureSpec.makeMeasureSpec(getWidth(), MeasureSpec.EXACTLY);
        int hSpec = heightLimit > 0
                ? MeasureSpec.makeMeasureSpec(heightLimit, MeasureSpec.AT_MOST)
                : MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED);
        measure(wSpec, hSpec);
        int toHeight = getMeasuredHeight();
        if (toHeight <= 0 || toHeight == fromHeight) return;

        if (show) {
            FruitMotion.revealChildrenStaggered(container, 1, 10f);
        } else {
            compact.setAlpha(0.3f);
            compact.setScaleX(0.96f);
            compact.setScaleY(0.96f);
            compact.animate().alpha(1f).scaleX(1f).scaleY(1f)
                    .setDuration(200).setInterpolator(FruitMotion.FLUID_OUT).start();
        }

        heightOverride = fromHeight;
        android.animation.ValueAnimator anim = android.animation.ValueAnimator.ofInt(fromHeight, toHeight);
        heightAnim = anim;
        anim.setDuration(show ? 280 : 215);
        anim.setInterpolator(FruitMotion.FLUID_OUT);
        anim.addUpdateListener(a -> {
            heightOverride = (int) a.getAnimatedValue();
            requestLayout();
        });
        anim.addListener(new android.animation.AnimatorListenerAdapter() {
            private boolean cancelled;
            @Override public void onAnimationCancel(android.animation.Animator animation) { cancelled = true; }
            @Override public void onAnimationEnd(android.animation.Animator animation) {
                if (heightAnim == animation) heightAnim = null;
                if (!cancelled) {
                    heightOverride = -1;
                    for (int i = 0; i < container.getChildCount(); i++) {
                        View child = container.getChildAt(i);
                        child.setAlpha(1f);
                        child.setTranslationY(0f);
                        child.setScaleX(1f);
                        child.setScaleY(1f);
                    }
                    requestLayout();
                }
            }
        });
        anim.start();
    }

    private void updateCards() {
        boolean show = expanded || alertExpanded;
        int compactVisibility = show ? View.GONE : View.VISIBLE;
        if (compact.getVisibility() != compactVisibility) scrollTo(0, 0);
        compact.setVisibility(compactVisibility);
        telemetryCard.setVisibility(show ? View.VISIBLE : View.GONE);
        alertCard.setVisibility(show && alertVisible ? View.VISIBLE : View.GONE);
        radioCard.setVisibility(show && hasStations() ? View.VISIBLE : View.GONE);
        voiceCard.setVisibility(show && voiceEnabled ? View.VISIBLE : View.GONE);
    }

    private void updateCompact() {
        CharSequence detail = alertVisible ? alertTitle.getText() : maneuverTitle.getText();
        setTextIfChanged(compactDetail, detail.toString());
        String description = compactSpeed.getText() + ", " + detail + ". Expand driving cockpit";
        if (!description.equals(compact.getContentDescription())) {
            compact.setContentDescription(description);
        }
    }

    private void showAlert(boolean visible) {
        // Open the actions on arrival. A manual collapse still applies until the alert clears.
        if (!visible || !alertVisible) alertExpanded = visible;
        alertVisible = visible;
        updateCompact();
        updateCards();
    }

    void updateTelemetry(Handset.Drive reading, boolean miles, String heading, String detail,
            int iconRes, boolean reflect, float angle) {
        String unitLabel = miles ? "mph" : "km/h";
        if (!unitLabel.contentEquals(unitsButton.getText())) unitsButton.setText(unitLabel);
        String speedLabel;
        boolean hasSpeed = reading != null && reading.speed >= 0;
        if (!hasSpeed) {
            speedLabel = "\u2014";
        } else {
            int value = (int) Math.round(reading.speed * (miles ? 2.23694 : 3.6));
            speedLabel = value + " " + unitLabel;
        }
        if (!speedLabel.contentEquals(speedText.getText())) speedText.setText(speedLabel);
        setTextIfChanged(compactSpeed, hasSpeed ? speedLabel : "Driving cockpit");
        String h = heading == null ? "" : heading;
        String d = detail == null ? "" : detail;
        if (!h.contentEquals(maneuverTitle.getText())) maneuverTitle.setText(h);
        if (!d.contentEquals(maneuverDetail.getText())) maneuverDetail.setText(d);
        updateCompact();
        if (iconRes != 0 && iconRes != lastIconRes) {
            lastIconRes = iconRes;
            maneuverIcon.setImageResource(iconRes);
        }
        maneuverIcon.setScaleX(reflect ? -1f : 1f);
        maneuverIcon.setRotation(angle);
    }

    void updateAlerts(StoryCallController.Snapshot story, PhonePrompt prompt) {
        Context ctx = getContext();
        if (story != null && story.call != null && Config.storyCallPhoneEnabled(ctx)) {
            CompanionClient.StoryCall sc = story.call;
            setTextIfChanged(alertTitle, sc.name);
            setTextIfChanged(alertSubtitle, story.route);
            StoryCallController controller = StoryCallController.get();
            if (sc.ringing()) {
                configureButton(alertBtnA, "Speaker", R.color.callAnswer, story.mayAnswer(),
                        () -> controller.answer(story.ticket, true));
                configureButton(alertBtnB, "Earpiece", R.color.callEarpiece, story.mayAnswer(),
                        () -> controller.answer(story.ticket, false));
                configureButton(alertBtnC, "Decline", R.color.callDecline, !story.busy,
                        () -> controller.end(story.ticket, true));
            } else {
                configureButton(alertBtnA, story.speaker ? "Earpiece" : "Speaker",
                        story.speaker ? R.color.callAnswer : R.color.callNeutral,
                        !story.busy && story.onPhone, () -> controller.toggleSpeaker(story.ticket));
                configureButton(alertBtnB, story.onPhone ? "PC audio" : "Phone",
                        story.onPhone ? R.color.callNeutral : R.color.callRoute,
                        story.mayRoute(), () -> controller.togglePcAudio(story.ticket));
                configureButton(alertBtnC, "End", R.color.callDecline, !story.busy && sc.canHangup,
                        () -> controller.end(story.ticket, false));
            }
            showAlert(true);
            return;
        }
        if (prompt != null) {
            if (prompt.isOffer()) {
                setTextIfChanged(alertTitle, prompt.name);
                setTextIfChanged(alertSubtitle, prompt.app + " \u00b7 " + prompt.seconds() + "s left\n" + prompt.body);
                configureButton(alertBtnA, "Decline", R.color.callDecline, true,
                        () -> firePrompt(PhonePrompt.Action.DECLINE));
                configureButton(alertBtnB, "Later", R.color.callNeutral, true,
                        () -> firePrompt(PhonePrompt.Action.LATER));
                configureButton(alertBtnC, "Accept", R.color.callAnswer, true,
                        () -> firePrompt(PhonePrompt.Action.ACCEPT));
            } else {
                setTextIfChanged(alertTitle, prompt.name);
                setTextIfChanged(alertSubtitle, prompt.phaseLabel());
                if (prompt.phase == PhonePrompt.Phase.RINGING) {
                    configureButton(alertBtnA, "Answer", R.color.callAnswer, true,
                            () -> firePrompt(PhonePrompt.Action.ANSWER));
                    configureButton(alertBtnB, "Decline", R.color.callDecline, true,
                            () -> firePrompt(PhonePrompt.Action.DECLINE));
                    alertBtnC.setVisibility(View.GONE);
                } else if (prompt.phase == PhonePrompt.Phase.DIALING) {
                    configureButton(alertBtnA, "Cancel", R.color.callDecline, true,
                            () -> firePrompt(PhonePrompt.Action.CANCEL));
                    alertBtnB.setVisibility(View.GONE);
                    alertBtnC.setVisibility(View.GONE);
                } else {
                    configureButton(alertBtnA, "Hang up", R.color.callDecline, true,
                            () -> firePrompt(PhonePrompt.Action.HANGUP));
                    alertBtnB.setVisibility(View.GONE);
                    alertBtnC.setVisibility(View.GONE);
                }
            }
            showAlert(true);
            return;
        }
        showAlert(false);
    }

    private void firePrompt(PhonePrompt.Action action) {
        if (callbacks != null) callbacks.onPromptAction(action);
    }

    void setStations(List<Station> items) {
        stations.clear();
        if (items != null) stations.addAll(items);
        if (stations.isEmpty()) stationIndex = 0;
        else if (stationIndex >= stations.size()) stationIndex = 0;
        renderStation();
    }

    Station stepStation(int delta) {
        if (stations.isEmpty()) return null;
        int n = stations.size();
        stationIndex = ((stationIndex + delta) % n + n) % n;
        if (FruitMotion.enabled()) {
            float slide = (delta >= 0 ? 12f : -12f) * density;
            stationName.animate().cancel();
            stationGenre.animate().cancel();
            stationName.setTranslationX(slide);
            stationName.setAlpha(0.25f);
            stationGenre.setTranslationX(slide);
            stationGenre.setAlpha(0.25f);
            renderStation();
            stationName.animate().translationX(0f).alpha(1f).setDuration(220)
                    .setInterpolator(FruitMotion.FLUID_OUT).start();
            stationGenre.animate().translationX(0f).alpha(1f).setDuration(220)
                    .setInterpolator(FruitMotion.FLUID_OUT).start();
        } else {
            renderStation();
        }
        return stations.get(stationIndex);
    }

    private void renderStation() {
        if (stations.isEmpty()) {
            setTextIfChanged(stationName, "No stations");
            setTextIfChanged(stationGenre, "");
            return;
        }
        Station s = stations.get(stationIndex);
        setTextIfChanged(stationName, s.name);
        setTextIfChanged(stationGenre, s.genre);
    }

    void setVoiceListening(boolean listening) {
        Context ctx = getContext();
        voiceButton.setText(listening ? "Listening\u2026 tap to cancel" : "Push to talk");
        int ink = ctx.getColor(listening ? R.color.fruitPrimaryInk : R.color.fruitInk);
        voiceButton.setTextColor(ink);
        if (listening) {
            voiceButton.setBackgroundTintList(ColorStateList.valueOf(ctx.getColor(R.color.fruitPrimary)));
        } else {
            voiceButton.setBackgroundTintList(null);
            voiceButton.setBackgroundResource(R.drawable.gps_button);
        }
        Drawable mic = ctx.getDrawable(R.drawable.gps_ic_mic);
        if (mic != null) {
            mic.mutate().setTint(ink);
            voiceButton.setCompoundDrawablesRelativeWithIntrinsicBounds(mic, null, null, null);
        }
        setVoiceStatus(listening ? "Listening for an allowlisted command\u2026" : null);
    }

    void setVoiceStatus(String text) {
        if (text == null || text.isEmpty()) {
            setTextIfChanged(voiceStatus, DEFAULT_VOICE_HINT);
        } else {
            setTextIfChanged(voiceStatus, text);
        }
    }

    private void configureButton(Button b, String label, int colorRes, boolean enabled, Runnable onClick) {
        b.setVisibility(View.VISIBLE);
        if (!label.contentEquals(b.getText())) b.setText(label);
        b.setBackgroundTintList(ColorStateList.valueOf(getContext().getColor(colorRes)));
        b.setEnabled(enabled);
        b.setAlpha(enabled ? 1f : 0.5f);
        b.setOnClickListener(v -> onClick.run());
    }

    private static void setTextIfChanged(TextView tv, String value) {
        String safe = value == null ? "" : value;
        if (!safe.contentEquals(tv.getText())) tv.setText(safe);
    }

    private LinearLayout makeCard(Context ctx, int bgRes) {
        LinearLayout card = new LinearLayout(ctx);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackgroundResource(bgRes);
        card.setPadding(dp(14), dp(12), dp(14), dp(12));
        return card;
    }

    private LinearLayout.LayoutParams cardParams(boolean topMargin) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        if (topMargin) lp.topMargin = dp(10);
        return lp;
    }

    private TextView makeEyebrow(Context ctx, String text) {
        TextView tv = new TextView(ctx, null, 0, R.style.Label);
        tv.setText(text);
        tv.setTextSize(11f);
        tv.setLetterSpacing(0.08f);
        tv.setFontFeatureSettings("smcp");
        tv.setTextColor(ctx.getColor(R.color.fruitSecondary));
        tv.setMaxLines(1);
        return tv;
    }

    private Button makeCallButton(Context ctx) {
        Button b = new Button(ctx, null, 0, R.style.CallAction);
        b.setFilterTouchesWhenObscured(true);
        b.setMinHeight(dp(48));
        b.setMinimumHeight(dp(48));
        StandbyDock.tactile(b);
        return b;
    }

    private Button makeCircleIconButton(Context ctx, String glyph, String contentDesc) {
        Button b = new Button(ctx, null, 0, R.style.FruitAction);
        b.setText(glyph);
        b.setTextSize(22f);
        b.setPadding(0, 0, 0, 0);
        b.setMinWidth(dp(48));
        b.setMinimumWidth(dp(48));
        b.setMinHeight(dp(48));
        b.setMinimumHeight(dp(48));
        b.setBackgroundResource(R.drawable.gps_button);
        b.setTextColor(ctx.getColor(R.color.fruitInk));
        b.setContentDescription(contentDesc);
        StandbyDock.tactile(b);
        return b;
    }

    private int dp(int n) {
        return Math.round(n * density);
    }
}
