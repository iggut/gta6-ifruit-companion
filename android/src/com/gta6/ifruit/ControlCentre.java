package com.gta6.ifruit;

import android.app.Activity;
import android.app.Dialog;
import android.content.SharedPreferences;
import android.graphics.Typeface;
import android.os.BatteryManager;
import android.view.*;
import android.widget.*;
import java.util.function.BooleanSupplier;

/** App-window controls only. No system settings or background services. */
final class ControlCentre {
    private final Activity activity;
    private final SharedPreferences prefs;
    private final View root, trigger;
    private final TextView battery, clock, shortcut;
    private final StandbyNotices notices;
    private final BooleanSupplier available;
    private final Runnable updateSound;
    private final float density;
    private Dialog dialog;
    Runnable gameApps;
    private boolean candidate;
    private float startX, startY;
    private static final String[] SHORTCUTS = {"None", "Photos", "Messages", "Setup"};
    private static final int[] TARGETS = {0,R.id.standbyGallery,R.id.standbyMessages,R.id.standbySetup};
    private static final String[] CLOCKS = {"Classic", "Mint", "Sunset"};
    private static final int[] TINTS = {0xfffafaff,0xff9dffe4,0xffffd4ab};

    ControlCentre(Activity a, View standby, StandbyNotices notices, SharedPreferences prefs,
                  BooleanSupplier available, Runnable updateSound) {
        activity = a;
        this.prefs = prefs;
        this.notices = notices;
        this.available = available;
        this.updateSound = updateSound;
        root = standby;
        density = root.getResources().getDisplayMetrics().density;
        battery = root.findViewById(R.id.standbyBattery);
        trigger = root.findViewById(R.id.standbyCentre);
        clock = root.findViewById(R.id.standbyClock);
        shortcut = root.findViewById(R.id.standbyShortcut);
        trigger.setOnClickListener(v -> open());
        battery.setOnClickListener(v -> open());
        clock.setOnLongClickListener(v -> { open(); return true; });
        StandbyDock.tactile(trigger);
        StandbyDock.tactile(shortcut);
        root.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob) -> {
            if (b-t != ob-ot || r-l != or-ol) style();
        });
        style();
    }

    private int dp(int n) { return Math.round(n*density); }

    private void style() {
        int face = Math.floorMod(prefs.getInt("lock_face",0),CLOCKS.length);
        clock.setTextColor(TINTS[face]);
        clock.setTypeface(Typeface.create(face == 2 ? "serif" : face == 1 ? "sans-serif-light" : "sans-serif-medium",0));
        int id = Math.floorMod(prefs.getInt("lock_shortcut",0),TARGETS.length);
        shortcut.setText(SHORTCUTS[id] + "   ›");
        shortcut.setVisibility(id != 0 && root.getHeight() >= dp(710) && !notices.prompting()
                && !root.findViewById(R.id.driveInfo).isShown() ? View.VISIBLE : View.GONE);
        shortcut.setOnClickListener(v -> { if (id != 0 && available.getAsBoolean()) root.findViewById(TARGETS[id]).performClick(); });
    }

    private final Runnable tick = new Runnable() {
        @Override public void run() {
            if (root.isShown()) {
                BatteryManager manager = activity.getSystemService(BatteryManager.class);
                int level = manager == null ? -1 : manager.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY);
                String label = level < 0 || level > 100 ? "" : (manager.isCharging() ? "⚡ " : "") + level + "%";
                if (!label.contentEquals(battery.getText())) battery.setText(label);
                if (notices.prompting() || root.findViewById(R.id.driveInfo).isShown()) shortcut.setVisibility(View.GONE);
                else if (shortcut.getVisibility() == View.GONE && prefs.getInt("lock_shortcut",0)!=0
                        && root.getHeight() >= dp(710)) style();
            }
            if (dialog != null && !available.getAsBoolean()) close();
            root.postDelayed(this, 1000);
        }
    };

    void resume() {
        root.removeCallbacks(tick);
        tick.run();
    }

    void pause() {
        root.removeCallbacks(tick);
        close();
    }

    private void close() {
        if (dialog != null) dialog.dismiss();
        dialog = null;
    }

    boolean pull(MotionEvent e) {
        int action = e.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            startX = e.getX();
            startY = e.getY();
            candidate = available.getAsBoolean() && startX > root.getWidth()*.72f
                    && startY < dp(108);
        } else if (candidate && action == MotionEvent.ACTION_UP) {
            candidate = false;
            return e.getY()-startY > dp(52) && Math.abs(e.getX()-startX) < dp(90)
                    && available.getAsBoolean();
        } else if (action == MotionEvent.ACTION_POINTER_DOWN || action == MotionEvent.ACTION_CANCEL)
            candidate = false;
        return false;
    }

    private Button tile(LinearLayout row, String title) {
        Button b = new Button(activity,null,0,R.style.FruitAction);
        b.setBackgroundResource(R.drawable.button);
        b.setTextColor(activity.getColor(R.color.fruitInk));
        b.setText(title);
        b.setTextSize(15);
        b.setPadding(dp(6),dp(4),dp(6),dp(4));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0,LinearLayout.LayoutParams.MATCH_PARENT,1);
        lp.setMargins(dp(4),dp(4),dp(4),dp(4));
        row.addView(b,lp);
        StandbyDock.tactile(b);
        return b;
    }

    private LinearLayout row(LinearLayout list) {
        LinearLayout row = new LinearLayout(activity);
        row.setBaselineAligned(false);
        list.addView(row,-1,-2);
        return row;
    }

    private void toggle(LinearLayout row, String title, String key, boolean fallback) {
        Button b = tile(row,title);
        Runnable refresh = () -> {
            boolean on = prefs.getBoolean(key,fallback);
            b.setText(title + (on ? " · On" : " · Off"));
            b.setTextColor(activity.getColor(on ? R.color.fruitMint : R.color.fruitSecondary));
        };
        refresh.run();
        b.setOnClickListener(v -> {
            prefs.edit().putBoolean(key,!prefs.getBoolean(key,fallback)).apply();
            if ("drive_miles".equals(key)) {
                DriveDashboard dashboard = root.findViewById(R.id.driveInfo);
                dashboard.refreshUnits();
            } else if ("phone_sounds".equals(key) || "haptics".equals(key)) updateSound.run();
            refresh.run();
        });
    }

    private void cycle(LinearLayout row, String label, String key, String[] options) {
        Button b = tile(row,label);
        Runnable refresh = () -> b.setText(label + "\n" + options[Math.floorMod(prefs.getInt(key,0),options.length)]);
        refresh.run();
        b.setOnClickListener(v -> {
            prefs.edit().putInt(key, Math.floorMod(prefs.getInt(key,0)+1,options.length)).apply();
            refresh.run();
            style();
        });
    }

    private void open() {
        if (!available.getAsBoolean()) return;
        close();
        dialog = new Dialog(activity,R.style.FruitAlert);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        ScrollView scroll = new ScrollView(activity);
        LinearLayout list = new LinearLayout(activity);
        list.setOrientation(LinearLayout.VERTICAL);
        list.setPadding(dp(12),dp(20),dp(12),dp(12));
        scroll.addView(list);
        TextView heading = new TextView(activity,null,0,R.style.FruitHeadline);
        heading.setText("Control Centre");
        heading.setTextSize(23);
        heading.setGravity(Gravity.CENTER);
        list.addView(heading,-1,-2);
        TextView status = new TextView(activity,null,0,R.style.Hint);
        status.setGravity(Gravity.CENTER);
        status.setText((notices.linked() ? "Connected" : "Standby") + "   ·   Battery " + battery.getText());
        status.setPadding(0,dp(5),0,dp(12));
        list.addView(status,-1,-2);
        LinearLayout first = row(list);
        toggle(first,"Sounds","phone_sounds",true);
        toggle(first,"Haptics","haptics",true);
        LinearLayout second = row(list);
        toggle(second,"Stabilise","smooth_camera",true);
        toggle(second,"Miles","drive_miles",false);
        TextView brightnessTitle = new TextView(activity,null,0,R.style.Hint);
        brightnessTitle.setText("iFruit brightness");
        brightnessTitle.setPadding(dp(9),dp(8),0,0);
        list.addView(brightnessTitle);
        LinearLayout light = row(list);
        Button system = tile(light,"Auto");
        SeekBar brightness = new SeekBar(activity);
        brightness.setContentDescription("iFruit brightness");
        brightness.setMax(100);
        float current = activity.getWindow().getAttributes().screenBrightness;
        brightness.setProgress(current < 0 ? 50 : Math.round(current*100));
        light.addView(brightness,new LinearLayout.LayoutParams(0,dp(56),2));
        brightness.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onStartTrackingTouch(SeekBar v) {}
            public void onStopTrackingTouch(SeekBar v) {}
            public void onProgressChanged(SeekBar v,int level,boolean user) {
                if (user) { brightness(Math.max(.08f,level/100f)); system.setText("Auto"); }
            }
        });
        system.setText(current < 0 ? "Auto ✓" : "Auto");
        system.setOnClickListener(v -> { brightness(-1); system.setText("Auto ✓"); brightness.setProgress(50); });
        LinearLayout look = row(list);
        cycle(look,"Clock","lock_face",CLOCKS);
        cycle(look,"Shortcut","lock_shortcut",SHORTCUTS);
        tile(row(list),"Game apps   ›").setOnClickListener(v -> {
            close();
            root.post(() -> { if (available.getAsBoolean()) gameApps.run(); });
        });
        LinearLayout apps = row(list);
        launch(apps,"Photos",R.id.standbyGallery);
        launch(apps,"Share screen",R.id.standbyShare);
        launch(apps,"Setup",R.id.standbySetup);
        Button done = new Button(activity, null, 0, R.style.FruitAction);
        done.setText("Done");
        done.setOnClickListener(v -> close());
        LinearLayout.LayoutParams doneLp = new LinearLayout.LayoutParams(-1, -2);
        doneLp.topMargin = dp(4);
        list.addView(done, doneLp);
        dialog.setOnDismissListener(d -> { if (dialog == d) dialog = null; });
        dialog.setContentView(scroll);
        dialog.setCanceledOnTouchOutside(true);
        Window win = dialog.getWindow();
        win.setGravity(Gravity.TOP|Gravity.CENTER_HORIZONTAL);
        win.setWindowAnimations(R.style.IslandMotion);
        win.setBackgroundDrawableResource(R.drawable.sheet);
        win.setLayout(Math.min(dp(420),root.getWidth()-dp(24)),-2);
        dialog.show();
    }

    private void launch(LinearLayout row, String label, int id) {
        Button b = tile(row,label);
        View target = root.findViewById(id);
        b.setEnabled(target.isShown() && target.isEnabled());
        b.setOnClickListener(v -> {
            close();
            root.post(() -> {
                if (available.getAsBoolean() && target.isShown() && target.isEnabled()) target.performClick();
            });
        });
    }

    private void brightness(float level) {
        for (Window window : new Window[]{activity.getWindow(),dialog.getWindow()}) {
            WindowManager.LayoutParams attrs = window.getAttributes();
            attrs.screenBrightness = level;
            window.setAttributes(attrs);
        }
    }
}
