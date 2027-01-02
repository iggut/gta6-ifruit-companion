package com.gta6.ifruit;

import android.app.Activity;
import android.app.Dialog;
import android.view.Gravity;
import android.view.Window;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/** User-requested PengVIn projections. Never calls scripts or sends a gameplay command. */
final class ModHub {
    private final Activity activity;
    private final GpsOverlay gps;
    private final StandbyNotices notices;
    private Dialog panel;
    private LinearLayout list;
    private final Runnable watch = this::check;

    ModHub(Activity activity, GpsOverlay gps, StandbyNotices notices) {
        this.activity = activity;
        this.gps = gps;
        this.notices = notices;
    }

    private int dp(int n) { return Math.round(activity.getResources().getDisplayMetrics().density*n); }

    private void check() {
        if (panel == null) return;
        if (notices.prompting() || !activity.findViewById(R.id.standby).isShown()) close();
        else list.postDelayed(watch, 350);
    }

    void close() {
        if (panel != null) panel.dismiss();
        if (list != null) list.removeCallbacks(watch);
        panel = null;
    }

    private TextView line(String value, boolean title) {
        TextView text = new TextView(activity,null,0,title ? R.style.FruitHeadline : R.style.Label);
        text.setText(value);
        text.setTextColor(activity.getColor(title ? R.color.fruitMint : R.color.fruitInk));
        text.setPadding(dp(12),dp(title ? 14 : 10),dp(12),dp(title ? 6 : 10));
        if (!title) text.setBackgroundResource(R.drawable.notice);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(title ? 10 : 6);
        list.addView(text, lp);
        return text;
    }

    private Button button(String label, Runnable task) {
        Button b = new Button(activity,null,0,R.style.FruitAction);
        b.setText(label);
        b.setAllCaps(false);
        b.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
        b.setPadding(dp(12), 0, dp(12), 0);
        b.setOnClickListener(v -> task.run());
        list.addView(b,-1,-2);
        return b;
    }

    private Button rowButton(String label, Runnable task) {
        Button b = new Button(activity, null, 0, R.style.FruitAction);
        b.setText(label);
        b.setAllCaps(false);
        b.setBackgroundResource(R.drawable.menu_row);
        b.setTextColor(activity.getColor(R.color.fruitInk));
        b.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        b.setPadding(dp(14), dp(8), dp(14), dp(8));
        StandbyDock.tactile(b);
        b.setOnClickListener(v -> task.run());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(6);
        list.addView(b, lp);
        return b;
    }

    void show(CompanionClient client) {
        if (client == null || notices.prompting()) return;
        close();
        Dialog current = new Dialog(activity,R.style.FruitAlert);
        panel = current;
        current.requestWindowFeature(Window.FEATURE_NO_TITLE);
        ScrollView scroll = new ScrollView(activity);
        list = new LinearLayout(activity);
        list.setOrientation(LinearLayout.VERTICAL);
        list.setPadding(dp(12),dp(12),dp(12),dp(16));
        scroll.addView(list);
        android.view.View grabber = new android.view.View(activity);
        grabber.setBackgroundResource(R.drawable.gps_handle);
        grabber.setImportantForAccessibility(android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams grabLp = new LinearLayout.LayoutParams(dp(38), dp(4));
        grabLp.gravity = Gravity.CENTER_HORIZONTAL;
        grabLp.bottomMargin = dp(10);
        list.addView(grabber, grabLp);
        LinearLayout header = new LinearLayout(activity);
        header.setOrientation(LinearLayout.HORIZONTAL);
        header.setGravity(Gravity.CENTER_VERTICAL);
        header.setPadding(dp(12), dp(2), dp(4), dp(4));
        TextView title = new TextView(activity, null, 0, R.style.FruitHeadline);
        title.setText("Game apps");
        title.setTextColor(activity.getColor(R.color.fruitMint));
        title.setTextSize(24);
        header.addView(title, new LinearLayout.LayoutParams(0, -2, 1f));
        Button doneBtn = new Button(activity, null, 0, R.style.FruitAction);
        doneBtn.setText("Done");
        doneBtn.setAllCaps(false);
        doneBtn.setBackgroundResource(R.drawable.gps_button);
        doneBtn.setTextColor(activity.getColor(R.color.fruitInk));
        doneBtn.setMinHeight(dp(48));
        doneBtn.setPadding(dp(16), 0, dp(16), 0);
        FruitMotion.tactile(doneBtn);
        doneBtn.setOnClickListener(v -> close());
        header.addView(doneBtn, new LinearLayout.LayoutParams(-2, dp(48)));
        list.addView(header, new LinearLayout.LayoutParams(-1, -2));
        TextView status = line("Reading saved data…",false);
        current.setContentView(scroll);
        current.setCanceledOnTouchOutside(true);
        current.setOnDismissListener(d -> { if (panel == current) { list.removeCallbacks(watch); panel = null; } });
        Window w = current.getWindow();
        w.setWindowAnimations(R.style.IslandMotion);
        w.setBackgroundDrawableResource(R.drawable.sheet);
        FruitMotion.polishDialogWindow(w, 22, 0.48f);
        w.setLayout(Math.min(dp(430),activity.getWindow().getDecorView().getWidth()-dp(24)),-2);
        current.show();
        check();
        new Thread(() -> {
            JSONObject data = null;
            try { data = client.modCards(); } catch (Exception ignored) {}
            JSONObject result = data;
            activity.runOnUiThread(() -> {
                if (panel != current || !current.isShowing()) return;
                status.setText(result == null ? "Connect to PengVIn with build 101 or newer." : "Saved data · PengVIn");
                int before = list.getChildCount();
                Button refreshBtn = button("Refresh", () -> show(client));
                FruitMotion.tactile(refreshBtn);
                if (result != null) populate(result);
                FruitMotion.revealChildrenStaggered(list, before, 10f);
            });
        },"ifruit-game-apps").start();
    }

    private static String number(JSONObject object,String key) {
        return object.has(key) ? String.format(Locale.US,"%,d",object.optLong(key)) : "—";
    }

    private void populate(JSONObject data) {
        JSONObject jobs = data.optJSONObject("jobs");
        if (jobs != null) {
            line("The Contractor",true);
            line("Earned   $" + number(jobs,"earned") + "     Owed   $" + number(jobs,"owed")
                    + "\nCompleted   " + number(jobs,"done") + "     Failed   " + number(jobs,"failed")
                    + "\nStreak   " + number(jobs,"streak") + "     Silent Assassin   " + number(jobs,"sa")
                    + (jobs.has("last") ? "\nLast job   " + jobs.optString("last") : ""),false);
        }
        JSONArray lots = data.optJSONArray("lots");
        if (lots != null && lots.length()>0) {
            line("Real Garages VI",true);
            line("Choose a first parking bay to preview in GPS. Prices are listings, not ownership.",false);
            for (int i=0;i<Math.min(32,lots.length());i++) {
                JSONObject lot = lots.optJSONObject(i);
                if (lot == null) continue;
                String name = lot.optString("name");
                GpsMapProjection.World point = GpsMapProjection.World.at(lot.optDouble("x"),lot.optDouble("y"));
                if (point == null || name.isEmpty()) continue;
                rowButton(name + "  ·  $" + number(lot,"price") + "  ›", () -> {
                    close();
                    gps.previewLot(point,name);
                });
            }
        }
        JSONArray stations = data.optJSONArray("radio");
        if (stations != null && stations.length()>0) {
            line("ViceDrive · Stations",true);
            for (int i=0;i<Math.min(48,stations.length());i++) {
                JSONObject station = stations.optJSONObject(i);
                if (station != null) line(station.optString("name")+"   ·   "+station.optString("genre"),false);
            }
        }
        for (ModCardSchema.ModCard card : ModCardSchema.parseCards(data.optJSONArray("cards"))) {
            line(card.title, true);
            if (!card.summary.isEmpty()) line(card.summary, false);
            for (ModCardSchema.Item item : card.items) {
                String label = item.secondary.isEmpty() ? item.primary : item.primary + "  ·  " + item.secondary;
                if (item.pin == null) line(label, false);
                else rowButton(label + "  ›", () -> preview(item.pin, item.primary));
            }
            for (ModCardSchema.Action action : card.actions) {
                if (action.pin != null) rowButton(action.label + "  ›", () -> preview(action.pin, action.label));
            }
        }
        if (list.getChildCount()==4) line("No supported mod data found.",false);
    }

    private void preview(ModCardSchema.Pin pin, String name) {
        GpsMapProjection.World point = GpsMapProjection.World.at(pin.x, pin.y);
        if (point == null) return;
        close();
        gps.previewCardPin(point, name);
    }
}
