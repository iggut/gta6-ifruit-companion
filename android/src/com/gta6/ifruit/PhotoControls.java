package com.gta6.ifruit;

import android.app.AlertDialog;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.graphics.*;
import android.net.Uri;
import android.os.SystemClock;
import android.provider.MediaStore;
import android.view.View;
import android.widget.*;
import java.io.OutputStream;
import java.util.Locale;

/** Local square viewfinder and still exports. Never modify shared stream frames. */
final class PhotoControls {
    private final View host;
    private final Paint ink = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float dp;
    private final String[] styles = {"Natural", "Warm", "Cool", "Mono"};
    private int style;
    private float ev, x, y, sliderX;
    private long marked, transition;
    private boolean saving;
    private final Runnable expire = this::expireMark;
    private void expireMark() {
        marked = 0;
        host.invalidate();
    }
    private void showMark() {
        marked = SystemClock.uptimeMillis();
        host.removeCallbacks(expire);
        host.postDelayed(expire, 4200);
    }
    private ColorMatrixColorFilter filter;
    private String readout;

    PhotoControls(View host) {
        this.host = host;
        dp = host.getResources().getDisplayMetrics().density;
        ink.setStrokeWidth(1.4f * dp);
        ink.setTextSize(13 * dp);
        ink.setShadowLayer(3 * dp, 0, dp, Color.BLACK);
        ink.setTextAlign(Paint.Align.CENTER);
    }

    void reset() {
        style = 0;
        ev = 0;
        filter = null;
        marked = transition = 0;
        host.invalidate();
    }

    private void adjust(float value) {
        ev = Math.max(-2, Math.min(2, value));
        readout = String.format(Locale.US,"%s   %+.1f EV",styles[style],ev);
        filter = new ColorMatrixColorFilter(PhotoTone.matrix(ev, style));
        host.invalidate();
    }

    void meter(Bitmap image, RectF box, float px, float py) {
        if (image == null || image.getWidth() != 512 || image.getHeight() != 1024
                || !box.contains(px, py)) return;
        int u = Math.min(511, (int)((px-box.left)*512/box.width()));
        int v = Math.min(511, (int)((py-box.top)*512/box.height()));
        x = px;
        y = py;
        sliderX = px + (px + 80*dp < box.right ? 54 : -54)*dp;
        showMark();
        adjust(PhotoTone.meter(image.getPixel(u, v)));
    }

    boolean slider(float px, float py) {
        return marked != 0 && SystemClock.uptimeMillis()-marked < 4200
                && Math.abs(px-sliderX) < 24*dp && Math.abs(py-y) < 75*dp;
    }

    void slide(float py) {
        showMark();
        adjust((y-py)/(26*dp));
    }

    void lens() {
        transition = SystemClock.uptimeMillis();
        marked = 0;
        host.invalidate();
    }

    void frame(Canvas canvas, Bitmap source, Rect square, RectF bounds, Paint paint) {
        paint.setColorFilter(filter);
        canvas.drawBitmap(source, square, bounds, paint);
        paint.setColorFilter(null);
    }

    void overlay(Canvas c, RectF b) {
        long now = SystemClock.uptimeMillis();
        if (transition != 0 && now-transition < 240) {
            ink.setStyle(Paint.Style.FILL);
            ink.setColor(Color.argb((int)(88*(1-(now-transition)/240f)), 0, 0, 0));
            c.drawRect(b, ink);
            host.postInvalidateOnAnimation();
        }
        ink.setColor(host.getContext().getColor(R.color.cameraGold));
        if (marked != 0 && now-marked < 4200) {
            float radius = dp*(33 + 16*Math.max(0, 1-(now-marked)/200f));
            c.save();
            c.clipRect(b);
            ink.setStyle(Paint.Style.STROKE);
            c.drawRoundRect(x-radius,y-radius,x+radius,y+radius,4*dp,4*dp,ink);
            c.drawLine(sliderX,y-52*dp,sliderX,y+52*dp,ink);
            ink.setStyle(Paint.Style.FILL);
            c.drawCircle(sliderX,y-26*dp*ev,6*dp,ink);
            c.restore();
            if (now-marked < 200) host.postInvalidateOnAnimation();

        }
        if (filter != null) {
            ink.setStyle(Paint.Style.FILL);
            c.drawText(readout,
                    b.centerX(), b.bottom-14*dp, ink);
        }
    }

    void edit(Bitmap image, Rect square) {
        if (saving || image == null || image.getWidth()!=512 || image.getHeight()!=1024) return;
        Bitmap still = Bitmap.createBitmap(image, 0, 0, 512, 512);
        android.content.Context context = host.getContext();
        LinearLayout body = new LinearLayout(context);
        body.setOrientation(LinearLayout.VERTICAL);
        int pad = (int)(18*dp);
        body.setPadding(pad,0,pad,0);
        ImageView preview = new ImageView(context);
        preview.setImageBitmap(still);
        preview.setScaleType(ImageView.ScaleType.CENTER_CROP);
        preview.setClipToOutline(true);
        preview.setBackgroundResource(R.drawable.button);
        LinearLayout.LayoutParams previewLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, Math.min(host.getHeight() / 3, (int) (260 * dp)));
        previewLp.topMargin = (int) (12 * dp);
        body.addView(preview, previewLp);
        TextView value = new TextView(context, null, 0, R.style.FruitHeadline);
        value.setPadding(0, (int) (12 * dp), 0, 0);
        body.addView(value);
        SeekBar slider = new SeekBar(context);
        slider.setMax(40);
        slider.setProgress(Math.round(ev*10)+20);
        body.addView(slider,-1,(int)(48*dp));
        Spinner looks = new Spinner(context);
        ArrayAdapter<String> lookAdapter = new ArrayAdapter<>(context, R.layout.fruit_spinner_item, styles);
        lookAdapter.setDropDownViewResource(R.layout.fruit_spinner_dropdown_item);
        looks.setAdapter(lookAdapter);
        looks.setSelection(style);
        LinearLayout.LayoutParams looksLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, (int) (48 * dp));
        looksLp.topMargin = (int) (8 * dp);
        body.addView(looks, looksLp);
        Runnable refresh = () -> {
            preview.setColorFilter(filter);
            value.setText(String.format(Locale.US,"Exposure   %+.1f EV",ev));
        };
        refresh.run();
        slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onStartTrackingTouch(SeekBar v) {}
            public void onStopTrackingTouch(SeekBar v) {}
            public void onProgressChanged(SeekBar v,int n,boolean user) {
                if (user) { adjust((n-20)/10f); refresh.run(); }
            }
        });
        looks.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
            public void onNothingSelected(AdapterView<?> parent) {}
            public void onItemSelected(AdapterView<?> parent,View view,int position,long id) {
                if (position != style) { style = position; adjust(ev); refresh.run(); }
            }
        });
        ScrollView scroll = new ScrollView(context);
        scroll.addView(body);
        new AlertDialog.Builder(context).setTitle("Local photo · 512 × 512").setView(scroll)
                .setNegativeButton("Reset",(d,w) -> reset()).setNeutralButton("Done",null)
                .setPositiveButton("Save copy",(d,w) -> {
                    Bitmap out = Bitmap.createBitmap(512,512,Bitmap.Config.ARGB_8888);
                    frame(new Canvas(out),still,square,new RectF(square),new Paint());
                    save(out);
                }).show();
    }

    private void save(Bitmap image) {
        saving = true;
        ContentResolver resolver = host.getContext().getContentResolver();
        new Thread(() -> {
            Uri uri = null;
            boolean done = false;
            try {
                ContentValues values = new ContentValues();
                values.put(MediaStore.MediaColumns.DISPLAY_NAME,"iFruit_"+System.currentTimeMillis()+".jpg");
                values.put(MediaStore.MediaColumns.RELATIVE_PATH,"Pictures/iFruit");
                values.put(MediaStore.MediaColumns.MIME_TYPE,"image/jpeg");
                values.put(MediaStore.MediaColumns.IS_PENDING,1);
                uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI,values);
                if (uri == null) throw new java.io.IOException();
                try (OutputStream out = resolver.openOutputStream(uri)) {
                    if (out == null || !image.compress(Bitmap.CompressFormat.JPEG,96,out))
                        throw new java.io.IOException();
                }
                values.clear();
                values.put(MediaStore.MediaColumns.IS_PENDING,0);
                done = resolver.update(uri,values,null,null) == 1;
            } catch (Exception ignored) {
                // Remove incomplete exports below.
            } finally {
                if (!done && uri != null) {
                    try { resolver.delete(uri,null,null); } catch (RuntimeException ignored) {}
                }
                String result = done ? "Saved to Pictures/iFruit" : "Could not save photo";
                host.post(() -> {
                    saving = false;
                    Toast.makeText(host.getContext(),result,Toast.LENGTH_SHORT).show();
                });
            }
        },"ifruit-photo").start();
    }
}
