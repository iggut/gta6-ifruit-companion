package com.gta6.ifruit;

import android.app.AlertDialog;
import android.app.Dialog;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.drawable.ColorDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.widget.FrameLayout;
import android.widget.SeekBar;
import android.widget.TextView;
import android.widget.Toast;

import com.gta6.ifruit.GpsMapProjection.Fix;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.IOException;

/** One explicit download, one in-memory map for this activity, pairing and game process. */
final class GpsBackground implements SharedPreferences.OnSharedPreferenceChangeListener {
    static final String MAP_SETUP = "Zoom out and pan across the in-game map once";
    interface Markers { void draw(Canvas canvas, float metresPerPixel); }

    private final View anchor;
    private final Context context;
    private final Runnable redraw;
    private final Markers markers;
    private final Paint image = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final Paint capturePoint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF bounds = new RectF();
    private CompanionClient connection;
    private Bitmap saved;
    private GpsMapProjection projection;
    private Fix current, aligning;
    private GpsPlan sample;
    private Dialog dialog;
    private View preview;

    GpsBackground(View anchor, Runnable redraw, Markers markers) {
        this.anchor = anchor;
        this.context = anchor.getContext();
        this.redraw = redraw;
        this.markers = markers;
        // SharedPreferences holds only a weak reference to the listener.
        context.getSharedPreferences("ifruit", Context.MODE_PRIVATE)
                .registerOnSharedPreferenceChangeListener(this);
    }

    @Override public void onSharedPreferenceChanged(SharedPreferences prefs, String key) {
        if (key == null || key.equals("host") || key.equals("token") || key.equals("pin")
                || key.equals("cert") || key.equals("legacy_query")) {
            connection = null;
            forget();
        }
    }

    void pair(CompanionClient client) {
        if (connection != null && (!connection.base.equals(client.base)
                || !connection.authHeader.equals(client.authHeader))) forget();
        connection = client;
    }

    private void cancel() {
        Dialog previous = dialog;
        dialog = null;
        preview = null;
        aligning = null;
        if (previous != null && previous.isShowing()) previous.dismiss();
    }

    private void forget() {
        cancel();
        saved = null;
        projection = null;
        redraw.run();
    }

    /** Keep the last aligned image drawable without offering any capture actions. */
    void interrupt() {
        sample = null;
        cancel();
    }

    void pause() {
        interrupt();
        current = null;
    }

    void update(JSONObject value, GpsPlan plan) {
        sample = plan;
        Object origin = value.opt("origin");
        JSONArray offset = value.optJSONArray("offset");
        current = origin instanceof String && offset != null && offset.length() == 2
                && offset.opt(0) instanceof Number && offset.opt(1) instanceof Number
                ? GpsMapProjection.fix((String)origin, offset.optDouble(0), offset.optDouble(1)) : null;
        if (projection != null && !projection.compatible(current)) {
            forget();
            message("Game changed. Download a new map when ready.");
        } else if (aligning != null && !aligning.stationary(current)) {
            cancel();
            message("Player moved. Capture a new centered map while stopped.");
        }
        if (preview != null) preview.invalidate();
    }

    private boolean available() {
        return current != null && sample != null && sample.fresh(PhoneSound.nowMs());
    }

    boolean hasImage() { return projection != null; }

    float fit(float width) { return projection == null ? width : projection.fit(width); }

    /** Draw in the same north-up player-centred space as the route and place markers. */
    void draw(Canvas canvas, float scale) {
        if (projection == null || !projection.compatible(current)) return;
        float half = projection.size(scale) / 2;
        float x = projection.x(current, scale), y = projection.y(current, scale);
        bounds.set(x - half, y - half, x + half, y + half);
        image.setAlpha(195);
        canvas.drawBitmap(saved, null, bounds, image);
        // At close zoom on a regional map the captured arrow's footprint
        // can exceed the viewport. Dim it, but keep roads under it visible.
        float footprint = half * .036f;
        float radius = Math.min(footprint, 12 * anchor.getResources().getDisplayMetrics().density);
        if (footprint > radius) {
            capturePoint.setColor(0x54191a31);
            canvas.drawCircle(x, y, footprint, capturePoint);
        }
        capturePoint.setColor(0xff191a31);
        canvas.drawCircle(x, y, radius, capturePoint);
        capturePoint.setColor(0xffa5a8b2);
        canvas.drawCircle(x, y, radius * .42f, capturePoint);
    }

    private void message(String text) {
        Toast.makeText(context, text, Toast.LENGTH_LONG).show();
    }

    void show(Runnable fullMap, boolean setup) {
        // Older hosts provide only the original single-image workflow.
        if (fullMap == null) {
            imageOptions();
            return;
        }
        Dialog options = new Dialog(context, R.style.FruitSheetDialog);
        options.setContentView(R.layout.gps_layers);
        options.setCanceledOnTouchOutside(true);
        View doneBtn = options.findViewById(R.id.gpsLayersDone);
        FruitMotion.tactile(doneBtn);
        doneBtn.setOnClickListener(v -> options.dismiss());
        TextView hint = options.findViewById(R.id.gpsFullMapHint);
        if (setup) hint.setText(MAP_SETUP);
        View fullMapBtn = options.findViewById(R.id.gpsFullMap);
        FruitMotion.tactile(fullMapBtn, 0.97f);
        fullMapBtn.setOnClickListener(v -> {
            options.dismiss();
            fullMap.run();
        });
        TextView still = options.findViewById(R.id.gpsStillMap);
        if (saved != null) still.setText("Saved map");
        FruitMotion.tactile(still, 0.97f);
        still.setOnClickListener(v -> {
            options.dismiss();
            imageOptions();
        });
        Window window = options.getWindow();
        window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        window.setGravity(Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        FruitMotion.polishDialogWindow(window, 20, 0.46f, false);
        window.setWindowAnimations(R.style.FruitSheetMotion);
        int width = Math.round(460 * context.getResources().getDisplayMetrics().density);
        window.setLayout(Math.min(width, anchor.getRootView().getWidth()), ViewGroup.LayoutParams.WRAP_CONTENT);
        own(options);
        options.show();
    }

    private void imageOptions() {
        if (saved == null) {
            confirmDownload();
            return;
        }
        own(new AlertDialog.Builder(context).setTitle("Saved map")
                .setItems(new String[]{"Adjust width", "Download another map", "Forget map"}, (d, i) -> {
                    if (i == 2) {
                        forget();
                        message("Map removed from this phone.");
                    } else if (i == 1) confirmDownload();
                    else if (available()) align(saved, projection);
                    else message("Wait for the game position.");
                }).setNegativeButton("Cancel", null).show());
    }

    private void confirmDownload() {
        if (connection == null || !connection.base.startsWith("https://")) {
            message("Pair with the PC over HTTPS to download a map.");
            return;
        }
        if (!available()) {
            message("Wait for a live position from a compatible game plugin.");
            return;
        }
        aligning = current;
        AlertDialog confirm = new AlertDialog.Builder(context).setTitle("Download one map?")
                .setMessage("Capture and approve a north-up 2D map on the PC with your player centered. "
                        + "Stay in that position until alignment is complete.\n\n"
                        + "This downloads one still image. It stays in memory for this game session.")
                .setPositiveButton("Download", (d, i) -> download())
                .setNegativeButton("Cancel", null).show();
        own(confirm);
    }

    private void own(Dialog active) {
        dialog = active;
        active.setOnDismissListener(d -> { if (dialog == d) cancel(); });
    }

    private void download() {
        if (!available() || connection == null || aligning == null || !aligning.stationary(current)) return;
        CompanionClient owner = connection;
        Fix center = aligning;
        AlertDialog loading = new AlertDialog.Builder(context).setMessage("Downloading map…")
                .setNegativeButton("Cancel", null).show();
        own(loading);
        new Thread(() -> {
            Bitmap result = null;
            boolean denied = false;
            String error = "Map unavailable. Check the connection and the approved PC image.";
            try {
                byte[] jpeg = owner.gpsBackground();
                BitmapFactory.Options options = new BitmapFactory.Options();
                options.inJustDecodeBounds = true;
                BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length, options);
                if (GpsMapProjection.validJpeg(options.outWidth, options.outHeight, options.outMimeType)) {
                    options.inJustDecodeBounds = false;
                    result = BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length, options);
                }
            } catch (CompanionClient.HttpException e) {
                if (e.code == 404) error = "No approved map. Capture and approve one on the PC first.";
                denied = e.code == 401 || e.code == 403;
            } catch (IOException | RuntimeException ignored) { }
            Bitmap map = result;
            boolean unpaired = denied;
            String problem = error;
            anchor.post(() -> {
                // A detached panel, stopped game or later download supersedes this request.
                if (dialog != loading || !loading.isShowing() || connection != owner) return;
                cancel();
                if (unpaired) {
                    forget();
                    message("Check the pairing with the PC.");
                } else if (!available() || !center.stationary(current)) message("Position expired. Try again while stopped.");
                else if (map == null) message(problem);
                else align(map, new GpsMapProjection(center, projection == null ? 680 : projection.metres));
            });
        }, "ifruit-gps-map").start();
    }

    private void align(Bitmap bitmap, GpsMapProjection frame) {
        aligning = current;
        Dialog sheet = new Dialog(context, R.style.FruitTheme);
        sheet.setContentView(R.layout.gps_align);
        SeekBar slider = sheet.findViewById(R.id.gpsAlignScale);
        TextView width = sheet.findViewById(R.id.gpsAlignWidth);
        class Preview extends View {
            int metres = frame.metres;
            Preview() { super(GpsBackground.this.context); }
            void adjust(int value) {
                metres = Math.max(GpsMapProjection.MIN, Math.min(GpsMapProjection.MAX, value));
                width.setText("Map width · " + metres + " m");
                slider.setProgress(GpsMapProjection.progress(metres));
                invalidate();
            }
            @Override protected void onDraw(Canvas c) {
                if (!frame.compatible(current)) return;
                float side = Math.min(getWidth(), getHeight());
                if (side <= 0) return;
                float scale = metres / side;
                c.translate(getWidth() / 2f, getHeight() / 2f);
                bounds.set(-side / 2, -side / 2, side / 2, side / 2);
                image.setAlpha(255);
                c.drawBitmap(bitmap, null, bounds, image);
                c.clipRect(bounds);
                c.translate(-frame.x(current, scale), -frame.y(current, scale));
                markers.draw(c, scale);
            }
        }
        Preview view = new Preview();
        preview = view;
        ((FrameLayout)sheet.findViewById(R.id.gpsAlignPreview)).addView(view);
        slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onStartTrackingTouch(SeekBar s) {}
            public void onStopTrackingTouch(SeekBar s) {}
            public void onProgressChanged(SeekBar s, int value, boolean user) {
                if (user) view.adjust(GpsMapProjection.width(value));
            }
        });
        view.adjust(frame.metres);
        sheet.findViewById(R.id.gpsAlignNarrow).setOnClickListener(v -> view.adjust(Math.round(view.metres * .99f)));
        sheet.findViewById(R.id.gpsAlignWiden).setOnClickListener(v -> view.adjust(Math.round(view.metres * 1.01f)));
        sheet.findViewById(R.id.gpsAlignCancel).setOnClickListener(v -> sheet.dismiss());
        sheet.findViewById(R.id.gpsAlignUse).setOnClickListener(v -> {
            if (!available() || aligning == null || !aligning.stationary(current)) return;
            saved = bitmap;
            projection = new GpsMapProjection(frame.center, view.metres);
            sheet.dismiss();
            redraw.run();
        });
        own(sheet);
        sheet.show();
    }
}
