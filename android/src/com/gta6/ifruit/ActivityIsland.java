package com.gta6.ifruit;

import android.app.Dialog;
import android.content.Context;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/** Standby activity summary and a local, read-only view of recent alerts. */
final class ActivityIsland {
    private final TextView chip, navigation;
    private final View map;
    private final NoticeInbox inbox;
    private final Context context;
    private Dialog panel;
    private String previous;
    private boolean driving, ringing;

    ActivityIsland(View root, NoticeInbox inbox) {
        this.inbox = inbox;
        context = root.getContext();
        chip = root.findViewById(R.id.standbyBrand);
        map = root.findViewById(R.id.standbyNavPill);
        navigation = root.findViewById(R.id.standbyNavText);
        chip.setOnTouchListener(new View.OnTouchListener() {
            private float start;
            @Override public boolean onTouch(View view, android.view.MotionEvent event) {
                switch (event.getActionMasked()) {
                    case android.view.MotionEvent.ACTION_DOWN:
                        start = event.getRawY();
                        chip.animate().cancel();
                        if (FruitMotion.enabled()) {
                            chip.animate().scaleX(.93f).scaleY(.93f).setDuration(85)
                                    .setInterpolator(FruitMotion.PRESS_DOWN).start();
                        } else {
                            chip.setScaleX(.93f);
                            chip.setScaleY(.93f);
                        }
                        break;
                    case android.view.MotionEvent.ACTION_UP:
                    case android.view.MotionEvent.ACTION_CANCEL:
                        chip.animate().cancel();
                        if (FruitMotion.enabled()) {
                            chip.animate().scaleX(1).scaleY(1).setDuration(260)
                                    .setInterpolator(FruitMotion.SPRING_POP).start();
                        } else {
                            chip.setScaleX(1);
                            chip.setScaleY(1);
                        }
                        if (event.getActionMasked() == android.view.MotionEvent.ACTION_UP
                                && event.getRawY() - start > dp(36)) {
                            chip.setPressed(false);
                            chip.performClick();
                            return true;
                        }
                }
                return false;
            }
        });
        chip.setOnClickListener(v -> open());
        update(false, false);
    }

    void update(boolean driving, boolean ringing) {
        this.driving = driving;
        this.ringing = ringing;
        int count = inbox.items().size();
        String label = ringing ? "Call" : driving ? "Driving" : "iFruit";
        if (count > 0) label += "   ·   " + count;
        if (label.equals(previous)) return;
        previous = label;
        chip.setText(label);
        chip.setContentDescription("Notification Centre, " + label);
        chip.setCompoundDrawablesRelativeWithIntrinsicBounds(ringing ? R.drawable.notice_call
                : driving ? R.drawable.nav_arrow_badge : R.drawable.standby_fruit, 0, 0, 0);
        if (chip.isShown() && FruitMotion.enabled()) {
            chip.animate().cancel();
            chip.setScaleX(.88f);
            chip.setScaleY(.88f);
            chip.animate().scaleX(1).scaleY(1).setDuration(300)
                    .setInterpolator(FruitMotion.SPRING_POP).start();
        }
    }

    void close() {
        if (panel != null) panel.dismiss();
        panel = null;
    }

    void reset() {
        close();
        inbox.clear();
        update(false, false);
    }

    private int dp(int value) {
        return Math.round(value * context.getResources().getDisplayMetrics().density);
    }

    private TextView text(LinearLayout parent, int style, String value) {
        TextView view = new TextView(context, null, 0, style);
        view.setText(value);
        view.setSaveEnabled(false);
        parent.addView(view);
        return view;
    }

    private void action(LinearLayout parent, String label, Runnable run) {
        Button button = new Button(context, null, 0, R.style.FruitAction);
        button.setText(label);
        FruitMotion.tactile(button);
        button.setOnClickListener(v -> { close(); run.run(); });
        parent.addView(button, -1, -2);
    }

    private void open() {
        close();
        panel = new Dialog(context, R.style.FruitAlert);
        panel.requestWindowFeature(Window.FEATURE_NO_TITLE);
        ScrollView scroll = new ScrollView(context);
        LinearLayout list = new LinearLayout(context);
        list.setOrientation(LinearLayout.VERTICAL);
        list.setPadding(dp(16), dp(12), dp(16), dp(10));
        scroll.addView(list);
        View grabber = new View(context);
        grabber.setBackgroundResource(R.drawable.gps_handle);
        grabber.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams grabLp = new LinearLayout.LayoutParams(dp(38), dp(4));
        grabLp.gravity = Gravity.CENTER_HORIZONTAL;
        grabLp.bottomMargin = dp(10);
        list.addView(grabber, grabLp);
        TextView title = text(list, R.style.FruitHeadline, "Notification Centre");
        title.setTextSize(22);
        title.setGravity(Gravity.CENTER);
        if (map.isShown()) action(list, navigation.getText() + "  ›", () -> {
            if (map.isShown()) map.performClick();
        });
        if (inbox.items().isEmpty()) {
            TextView empty = text(list, R.style.Hint, "No recent notifications");
            empty.setGravity(Gravity.CENTER);
            empty.setPadding(0, dp(24), 0, dp(24));
        }
        for (CompanionClient.Notice notice : inbox.items()) {
            LinearLayout row = new LinearLayout(context);
            row.setOrientation(LinearLayout.VERTICAL);
            row.setBackgroundResource(R.drawable.notice);
            row.setPadding(dp(16), dp(12), dp(16), dp(12));
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
            lp.topMargin = dp(8);
            list.addView(row, lp);
            text(row, R.style.FruitHeadline, notice.name);
            text(row, R.style.Label, notice.body);
        }
        if (!inbox.items().isEmpty()) action(list, "Clear All", () -> {
            inbox.clear();
            update(driving, ringing);
        });
        action(list, "Done", () -> {});
        panel.setContentView(scroll);
        panel.setCanceledOnTouchOutside(true);
        Window window = panel.getWindow();
        window.setGravity(Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        window.setWindowAnimations(R.style.IslandMotion);
        window.setBackgroundDrawableResource(R.drawable.sheet);
        FruitMotion.polishDialogWindow(window, 22, 0.48f);
        window.setLayout(Math.min(dp(420), chip.getRootView().getWidth() - dp(32)), -2);
        panel.show();
        FruitMotion.revealChildrenStaggered(list, 1, 10f);
    }
}
