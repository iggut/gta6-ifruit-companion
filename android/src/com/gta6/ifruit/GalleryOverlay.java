// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import android.app.Activity;
import android.content.ContentValues;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.util.LruCache;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.GridView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Full-screen Snapmatic photo gallery overlay with bounded cache, lightbox, save, and wallpaper actions. */
final class GalleryOverlay {
    interface Callbacks {
        void onWallpaperChanged(Bitmap bitmap, String name);
    }

    private static final String WALLPAPER_FILE = "standby_wallpaper.jpg";
    private final Activity activity;
    private final Callbacks callbacks;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService loader = Executors.newFixedThreadPool(2);
    private final LruCache<String, Bitmap> thumbCache;
    private final List<CompanionClient.PhotoItem> items = new ArrayList<>();

    private FrameLayout root;
    private FrameLayout viewer;
    private ImageView fullImage;
    private TextView statusLabel;
    private TextView viewerTitle;
    private BaseAdapter adapter;
    private CompanionClient client;
    private int currentIndex = -1;
    private float zoom = 1f;
    private float swipeStartX;
    private long lastTapMs;
    private ScaleGestureDetector scaleDetector;
    private boolean open, local, favourites, crop, mono, saving;
    private int generation, turns;
    private volatile int albumEpoch;
    private Bitmap source, edited;
    private Button album, filter;
    private android.widget.ImageButton heart;
    private final Button[] editTools = new Button[4];
    private TextView caption;
    private final int gold;
    private final List<CompanionClient.PhotoItem> library = new ArrayList<>();

    private String key(CompanionClient.PhotoItem item) {
        return item.name + "_" + item.modifiedMs + "_" + item.size;
    }

    private boolean favourite(CompanionClient.PhotoItem item) {
        return activity.getSharedPreferences("gallery_hearts", 0).getBoolean(key(item), false);
    }

    private void refresh() {
        items.clear();
        for (CompanionClient.PhotoItem item : library)
            if (!favourites || favourite(item)) items.add(item);
        adapter.notifyDataSetChanged();
        statusLabel.setText(items.size() == 1 ? "1 photo" : items.size() + " photos");
        filter.setText(favourites ? "♥ Favourites" : "All photos");
    }

    void back() {
        if (viewer != null && viewer.isShown()) {
            generation++;
            viewer.setVisibility(View.GONE);
            source = edited = null;
            fullImage.setImageDrawable(null);
            refresh();
        } else close();
    }

    GalleryOverlay(Activity activity, Callbacks callbacks) {
        this.activity = activity;
        this.callbacks = callbacks;
        this.gold = activity.getColor(R.color.cameraGold);
        int cacheKb = (int)Math.max(2048, Math.min(12288, Runtime.getRuntime().maxMemory() / 16384L));
        this.thumbCache = new LruCache<String, Bitmap>(cacheKb) {
            @Override protected int sizeOf(String key, Bitmap value) {
                return value.getByteCount() / 1024;
            }
        };
    }

    static Bitmap loadCachedWallpaper(Activity activity) {
        File file = new File(activity.getFilesDir(), WALLPAPER_FILE);
        if (!file.isFile()) return null;
        return BitmapFactory.decodeFile(file.getAbsolutePath());
    }

    static void clearCachedWallpaper(Activity activity) {
        File file = new File(activity.getFilesDir(), WALLPAPER_FILE);
        if (file.exists()) file.delete();
        Config.setWallpaperPhoto(activity, "");
    }

    boolean isOpen() { return open; }

    void close() {
        if (viewer != null) viewer.setVisibility(View.GONE);
        if (root != null) root.setVisibility(View.GONE);
        open = false;
        albumEpoch++;
        items.clear();
        library.clear();
        if (adapter != null) adapter.notifyDataSetInvalidated();
        thumbCache.trimToSize(2048);
        generation++;
        source = edited = null;
        if (fullImage != null) fullImage.setImageDrawable(null);
    }

    void trim() {
        if (!open) albumEpoch++;
        thumbCache.evictAll();
    }

    void destroy() {
        loader.shutdownNow();
        thumbCache.evictAll();
    }

    private void ensureViews() {
        if (root != null) return;
        float d = activity.getResources().getDisplayMetrics().density;
        int pad = Math.round(12 * d);

        root = new FrameLayout(activity);
        root.setBackgroundColor(0xF5070711);
        root.setClickable(true);
        root.setVisibility(View.GONE);

        LinearLayout listCol = new LinearLayout(activity);
        listCol.setOrientation(LinearLayout.VERTICAL);
        listCol.setPadding(pad, pad, pad, pad);

        LinearLayout header = new LinearLayout(activity);
        header.setOrientation(LinearLayout.HORIZONTAL);
        header.setGravity(Gravity.CENTER_VERTICAL);
        TextView title = new TextView(activity, null, 0, R.style.FruitHeadline);
        title.setText("Photos");
        title.setTextSize(20);
        header.addView(title, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        statusLabel = new TextView(activity, null, 0, R.style.Hint);
        statusLabel.setTextSize(13);
        statusLabel.setPadding(0, 0, Math.round(4 * d), 0);
        header.addView(statusLabel);
        Button closeBtn = new Button(activity, null, 0, R.style.FruitAction);
        closeBtn.setText("×");
        closeBtn.setContentDescription("Close photos");
        closeBtn.setTextColor(activity.getColor(R.color.fruitInk));
        closeBtn.setTextSize(22);
        closeBtn.setPadding(0, 0, 0, 0);
        StandbyDock.tactile(closeBtn);
        closeBtn.setOnClickListener(v -> close());
        header.addView(closeBtn, new LinearLayout.LayoutParams(Math.round(48 * d), Math.round(48 * d)));
        listCol.addView(header);

        LinearLayout albums = new LinearLayout(activity);
        LinearLayout.LayoutParams albumsLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        albumsLp.topMargin = Math.round(8 * d);
        albumsLp.bottomMargin = Math.round(8 * d);
        album = actionButton("Snapmatic", v -> new android.app.AlertDialog.Builder(activity)
                .setTitle("Photo library").setItems(new String[]{"Snapmatic · PC", "On iFruit · Phone"},
                        (dialog, index) -> { local = index == 1; open(client); })
                .setNegativeButton("Cancel", null).show());
        filter = actionButton("All photos", v -> { favourites = !favourites; refresh(); });
        albums.addView(album);
        albums.addView(filter);
        listCol.addView(albums, albumsLp);
        GridView grid = new GridView(activity);
        grid.setNumColumns(3);
        grid.setHorizontalSpacing(Math.round(6 * d));
        grid.setVerticalSpacing(Math.round(6 * d));
        adapter = new BaseAdapter() {
            @Override public int getCount() { return items.size(); }
            @Override public Object getItem(int position) { return items.get(position); }
            @Override public long getItemId(int position) { return position; }
            @Override public View getView(int position, View convertView, ViewGroup parent) {
                ImageView iv = (convertView instanceof ImageView) ? (ImageView) convertView : new ImageView(activity);
                int size = Math.max(Math.round(96 * d), parent.getWidth() / 3 - Math.round(6 * d));
                iv.setLayoutParams(new GridView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, size));
                iv.setScaleType(ImageView.ScaleType.CENTER_CROP);
                CompanionClient.PhotoItem item = items.get(position);
                String id = key(item);
                iv.setContentDescription(item.name + (favourite(item) ? ", favourite" : ""));
                iv.setClipToOutline(true);
                iv.setBackgroundResource(R.drawable.button);
                iv.setTag(id);
                Bitmap cached = thumbCache.get(key(item));
                iv.setImageBitmap(cached);
                if (cached == null && client != null) {
                    int epoch = albumEpoch;
                    CompanionClient activeClient = client;
                    loader.execute(() -> {
                        try {
                            if (epoch != albumEpoch) return;
                            byte[] data = GalleryCopies.read(activity.getContentResolver(), activeClient, item);
                            if (epoch != albumEpoch) return;
                            Bitmap bm = decodeSampled(data, 360);
                            if (bm == null) return;
                            main.post(() -> {
                                if (epoch != albumEpoch) return;
                                thumbCache.put(id, bm);
                                if (id.equals(iv.getTag())) iv.setImageBitmap(bm);
                            });
                        } catch (Exception ignored) {}
                    });
                }
                return iv;
            }
        };
        grid.setAdapter(adapter);
        grid.setOnItemClickListener((p, v, pos, id) -> showViewer(pos));
        listCol.addView(grid, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        root.addView(listCol, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Fullscreen photo viewer overlay
        viewer = new FrameLayout(activity);
        viewer.setBackgroundColor(Color.BLACK);
        viewer.setClickable(true);
        viewer.setVisibility(View.GONE);

        LinearLayout vCol = new LinearLayout(activity);
        vCol.setOrientation(LinearLayout.VERTICAL);
        vCol.setPadding(0, pad, 0, pad);

        LinearLayout vHead = new LinearLayout(activity);
        vHead.setOrientation(LinearLayout.HORIZONTAL);
        vHead.setGravity(Gravity.CENTER_VERTICAL);
        vHead.setPadding(pad,0,pad,0);
        icon(vHead, R.drawable.photo_back, "Back to photos", v -> back());
        viewerTitle = new TextView(activity,null,0,R.style.FruitHeadline);
        viewerTitle.setGravity(Gravity.CENTER);
        viewerTitle.setMaxLines(1);
        vHead.addView(viewerTitle, new LinearLayout.LayoutParams(0,-2,1));
        icon(vHead, R.drawable.photo_more, "Photo options", v -> options());
        vCol.addView(vHead);
        LinearLayout navRow = new LinearLayout(activity);
        navRow.setGravity(Gravity.CENTER_VERTICAL);
        navRow.setPadding(pad,0,pad,0);
        icon(navRow, R.drawable.photo_share, "Share", v -> saveCurrentPhoto(true));
        heart = icon(navRow, R.drawable.photo_heart, "Add favourite", v -> {
            CompanionClient.PhotoItem item = items.get(currentIndex);
            boolean enabled = !favourite(item);
            activity.getSharedPreferences("gallery_hearts",0).edit().putBoolean(key(item),enabled).apply();
            updateHeart(item);
        });
        View spacer = new View(activity);
        navRow.addView(spacer,new LinearLayout.LayoutParams(0,1,1));
        Button save = actionButton("Save copy", v -> saveCurrentPhoto(false));
        save.setBackgroundResource(R.drawable.call_button);
        save.setBackgroundTintList(android.content.res.ColorStateList.valueOf(gold));
        save.setTextColor(activity.getColor(R.color.fruitPrimaryInk));
        navRow.addView(save, new LinearLayout.LayoutParams(Math.round(116 * d), Math.round(48 * d)));

        fullImage = new ImageView(activity);
        fullImage.setScaleType(ImageView.ScaleType.FIT_CENTER);
        scaleDetector = new ScaleGestureDetector(activity, new ScaleGestureDetector.SimpleOnScaleGestureListener() {
            @Override public boolean onScale(ScaleGestureDetector detector) {
                setZoom(zoom * detector.getScaleFactor());
                return true;
            }
        });
        fullImage.setOnTouchListener((v, ev) -> {
            scaleDetector.onTouchEvent(ev);
            if (scaleDetector.isInProgress()) return true;
            if (ev.getActionMasked() == MotionEvent.ACTION_DOWN) {
                long t = System.currentTimeMillis();
                if (t - lastTapMs < 280) {
                    setZoom(zoom > 1.05f ? 1f : 2.2f);
                    lastTapMs = 0;
                    return true;
                }
                lastTapMs = t;
                swipeStartX = ev.getX();
            } else if (ev.getActionMasked() == MotionEvent.ACTION_UP && zoom <= 1.05f) {
                float dx = ev.getX() - swipeStartX;
                if (Math.abs(dx) > 64 * d) {
                    showViewer(currentIndex + (dx < 0 ? 1 : -1));
                }
            }
            return true;
        });
        vCol.addView(fullImage, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        LinearLayout strip = new LinearLayout(activity);
        strip.setGravity(Gravity.CENTER);
        icon(strip,R.drawable.photo_back,"Previous photo",v -> showViewer(currentIndex-1));
        caption = new TextView(activity,null,0,R.style.Hint);
        caption.setGravity(Gravity.CENTER);
        caption.setTextSize(13);
        strip.addView(caption,new LinearLayout.LayoutParams(Math.round(160*d),-2));
        icon(strip,R.drawable.photo_next,"Next photo",v -> showViewer(currentIndex+1));
        vCol.addView(strip);
        LinearLayout tools = new LinearLayout(activity);
        tools.setBackgroundResource(R.drawable.cam_pill);
        tools.setGravity(Gravity.CENTER);
        String[] names = {"Rotate","Crop","Mono","Reset"};
        int[] glyphs = {R.drawable.photo_rotate,R.drawable.photo_crop,R.drawable.photo_mono,R.drawable.photo_reset};
        for (int i=0; i<names.length; i++) {
            final int command = i;
            Button b = actionButton(names[i], v -> edit(command));
            b.setBackground(null);
            b.setAutoSizeTextTypeWithDefaults(TextView.AUTO_SIZE_TEXT_TYPE_NONE);
            b.setTextSize(12);
            b.setCompoundDrawablesWithIntrinsicBounds(0,glyphs[i],0,0);
            b.setCompoundDrawablePadding(Math.round(4*d));
            tools.addView(b);
            editTools[i] = b;
        }
        LinearLayout.LayoutParams bar = new LinearLayout.LayoutParams(-1, Math.round(68*d));
        bar.setMargins(pad,0,pad,pad);
        vCol.addView(tools,bar);
        vCol.addView(navRow);

        viewer.addView(vCol, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        root.addView(viewer, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        View.OnApplyWindowInsetsListener insetPadding = (view, insets) -> {
            android.view.DisplayCutout cutout = insets.getDisplayCutout();
            int left = Math.max(insets.getSystemWindowInsetLeft(), cutout == null ? 0 : cutout.getSafeInsetLeft());
            int right = Math.max(insets.getSystemWindowInsetRight(), cutout == null ? 0 : cutout.getSafeInsetRight());
            int top = Math.max(insets.getSystemWindowInsetTop(), cutout == null ? 0 : cutout.getSafeInsetTop());
            int bottom = Math.max(insets.getSystemWindowInsetBottom(),
                    Math.max(cutout == null ? 0 : cutout.getSafeInsetBottom(),
                            insets.getMandatorySystemGestureInsets().bottom));
            int h = view == vCol ? 0 : pad;
            view.setPadding(h + left, pad + top, h + right, pad + bottom);
            return insets;
        };
        listCol.setOnApplyWindowInsetsListener(insetPadding);
        vCol.setOnApplyWindowInsetsListener(insetPadding);

        ViewGroup decor = activity.findViewById(android.R.id.content);
        decor.addView(root, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        listCol.requestApplyInsets();
        vCol.requestApplyInsets();
    }

    private android.widget.ImageButton icon(LinearLayout parent, int glyph, String name, View.OnClickListener click) {
        android.widget.ImageButton button = new android.widget.ImageButton(activity);
        button.setBackground(null);
        button.setImageResource(glyph);
        button.setContentDescription(name);
        button.setTooltipText(name);
        button.setOnClickListener(click);
        StandbyDock.tactile(button);
        int side = Math.round(48*activity.getResources().getDisplayMetrics().density);
        parent.addView(button,new LinearLayout.LayoutParams(side,side));
        return button;
    }

    private void options() {
        new android.app.AlertDialog.Builder(activity).setTitle("Wallpaper")
                .setItems(new String[]{"Use original photo", "Restore default"}, (dialog, choice) -> {
                    if (choice == 0) setCurrentWallpaper();
                    else {
                        clearCachedWallpaper(activity);
                        callbacks.onWallpaperChanged(null, "");
                        Toast.makeText(activity, "Wallpaper reset", Toast.LENGTH_SHORT).show();
                    }
                }).setNegativeButton("Cancel",null).show();
    }

    private void updateTools() {
        boolean[] active = {turns != 0, crop, mono, false};
        for (int i=0; i<editTools.length; i++) {
            int color = active[i] ? gold : activity.getColor(R.color.fruitInk);
            editTools[i].setTextColor(color);
            editTools[i].setCompoundDrawableTintList(android.content.res.ColorStateList.valueOf(color));
            editTools[i].setSelected(active[i]);
        }
    }

    private Button actionButton(String label, View.OnClickListener click) {
        float d = activity.getResources().getDisplayMetrics().density;
        Button b = new Button(activity, null, 0, R.style.FruitAction);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, -2, 1);
        int gap = Math.round(3 * d);
        lp.setMargins(gap, gap, gap, gap);
        b.setLayoutParams(lp);
        b.setMinWidth(0);
        b.setMinHeight(Math.round(48 * d));
        int hPad = Math.round(10 * d);
        b.setPadding(hPad, 0, hPad, 0);
        b.setTextSize(14);
        b.setBackgroundResource(R.drawable.button);
        StandbyDock.tactile(b);
        b.setText(label);
        b.setAllCaps(false);
        b.setTextColor(activity.getColor(R.color.fruitInk));
        b.setMaxLines(1);
        b.setAutoSizeTextTypeUniformWithConfiguration(10, 15, 1, android.util.TypedValue.COMPLEX_UNIT_SP);
        b.setOnClickListener(click);
        return b;
    }

    private void setZoom(float next) {
        zoom = Math.max(1f, Math.min(3.5f, next));
        fullImage.setScaleX(zoom);
        fullImage.setScaleY(zoom);
    }

    void open(CompanionClient activeClient) {
        if (activeClient == null) return;
        ensureViews();
        client = activeClient;
        open = true;
        albumEpoch++;
        int request = ++generation;
        boolean phone = local;
        library.clear();
        thumbCache.evictAll();
        refresh();
        album.setText(phone ? "On iFruit ▾" : "Snapmatic ▾");
        viewer.setVisibility(View.GONE);
        root.setVisibility(View.VISIBLE);
        statusLabel.setText("Loading…");
        loader.execute(() -> {
            try {
                List<CompanionClient.PhotoItem> list = phone
                        ? GalleryCopies.list(activity.getContentResolver(), activity.getPackageName())
                        : activeClient.gallery();
                main.post(() -> {
                    if (!open || request != generation) return;
                    library.addAll(list);
                    refresh();
                });
            } catch (Exception e) {
                main.post(() -> {
                    if (open && request == generation) statusLabel.setText("Gallery unavailable");
                });
            }
        });
    }

    private void showViewer(int index) {
        if (items.isEmpty() || client == null) return;
        currentIndex = (index + items.size()) % items.size();
        CompanionClient.PhotoItem item = items.get(currentIndex);
        final int request = ++generation;
        source = edited = null;
        crop = mono = false;
        turns = 0;
        updateHeart(item);
        viewerTitle.setText((local ? "On iFruit" : "Snapmatic") + "  ·  " + (currentIndex+1) + " of " + items.size());
        caption.setText("Loading…");
        updateTools();
        setZoom(1f);
        fullImage.setImageBitmap(thumbCache.get(key(item)));
        viewer.setVisibility(View.VISIBLE);
        fullImage.setAlpha(.45f);
        fullImage.animate().alpha(1f).setDuration(220).start();
        CompanionClient activeClient = client;
        loader.execute(() -> {
            try {
                byte[] data = GalleryCopies.read(activity.getContentResolver(), activeClient, item);
                Bitmap bm = decodeSampled(data, 1600);
                if (bm == null) return;
                main.post(() -> {
                    if (open && viewer.isShown() && generation == request && currentIndex >= 0 && currentIndex < items.size()
                            && items.get(currentIndex).name.equals(item.name)) {
                        source = edited = bm;
                        caption.setText(bm.getWidth() + " × " + bm.getHeight());
                        fullImage.setImageBitmap(bm);
                    }
                });
            } catch (Exception ignored) {}
        });
    }

    private void updateHeart(CompanionClient.PhotoItem item) {
        heart.setColorFilter(favourite(item) ? 0xffff4167 : Color.WHITE);
        heart.setContentDescription(favourite(item) ? "Remove favourite" : "Add favourite");
    }

    private void edit(int command) {
        if (source == null) return;
        if (command == 0) turns = (turns + 1) % 4;
        if (command == 1) crop = !crop;
        if (command == 2) mono = !mono;
        if (command == 3) { turns = 0; crop = mono = false; }
        setZoom(1);
        int request = ++generation;
        Bitmap input = source;
        int rotation = turns;
        boolean square = crop, grey = mono;
        edited = null;
        loader.execute(() -> {
            Bitmap result = GalleryCopies.render(input, rotation, square, grey);
            main.post(() -> {
                if (generation != request || !open || !viewer.isShown()) return;
                edited = result;
                displayEdit();
            });
        });
    }

    private void displayEdit() {
        fullImage.setImageBitmap(edited);
        fullImage.setAlpha(.65f);
        fullImage.animate().alpha(1f).setDuration(170).start();
        updateTools();
        caption.setText((edited == source ? "" : "Edited · ") +
                edited.getWidth() + " × " + edited.getHeight());
    }

    private void saveCurrentPhoto(boolean share) {
        if (saving || edited == null) {
            Toast.makeText(activity,"Please wait for the photo",Toast.LENGTH_SHORT).show();
            return;
        }
        if (share) {
            new android.app.AlertDialog.Builder(activity).setTitle("Save and share a copy?")
                    .setMessage("A JPEG will be saved in Pictures/iFruit before you choose where to share it.")
                    .setNegativeButton("Cancel", null)
                    .setPositiveButton("Continue", (d,w) -> export(true)).show();
        } else export(false);
    }

    private void export(boolean share) {
        if (!open || saving || edited == null) return;
        saving = true;
        int request = generation;
        Bitmap copy = edited;
        boolean original = copy == source;
        CompanionClient.PhotoItem item = items.get(currentIndex);
        CompanionClient activeClient = client;
        loader.execute(() -> {
            try {
                byte[] data = original ? GalleryCopies.read(activity.getContentResolver(), activeClient, item) : null;
                Uri uri = GalleryCopies.save(activity.getContentResolver(),copy,data);
                main.post(() -> {
                    saving = false;
                    if (!open || request != generation || !activity.hasWindowFocus()) return;
                    Toast.makeText(activity,"Saved to Pictures/iFruit",Toast.LENGTH_SHORT).show();
                    if (share) {
                        android.content.Intent intent = new android.content.Intent(android.content.Intent.ACTION_SEND)
                                .setType("image/jpeg").putExtra(android.content.Intent.EXTRA_STREAM,uri)
                                .addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION);
                        activity.startActivity(android.content.Intent.createChooser(intent,"Share photo"));
                    }
                });
            } catch (Exception e) {
                main.post(() -> {
                    saving = false;
                    if (open) Toast.makeText(activity,"Could not save photo",Toast.LENGTH_SHORT).show();
                });
            }
        });
    }

    private void setCurrentWallpaper() {
        if (currentIndex < 0 || currentIndex >= items.size() || client == null) return;
        CompanionClient.PhotoItem item = items.get(currentIndex);
        CompanionClient activeClient = client;
        loader.execute(() -> {
            try {
                byte[] data = GalleryCopies.read(activity.getContentResolver(), activeClient, item);
                File dst = new File(activity.getFilesDir(), WALLPAPER_FILE);
                try (FileOutputStream out = new FileOutputStream(dst)) {
                    out.write(data);
                }
                Bitmap bm = decodeSampled(data, 1600);
                Config.setWallpaperPhoto(activity, item.name);
                main.post(() -> {
                    callbacks.onWallpaperChanged(bm, item.name);
                    Toast.makeText(activity, "Standby wallpaper updated", Toast.LENGTH_SHORT).show();
                });
            } catch (Exception e) {
                main.post(() -> Toast.makeText(activity, "Could not set wallpaper", Toast.LENGTH_SHORT).show());
            }
        });
    }

    private static Bitmap decodeSampled(byte[] data, int maxEdge) {
        BitmapFactory.Options bounds = new BitmapFactory.Options();
        bounds.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(data, 0, data.length, bounds);
        int sample = 1;
        while (bounds.outWidth / sample > maxEdge || bounds.outHeight / sample > maxEdge) {
            sample *= 2;
        }
        BitmapFactory.Options opts = new BitmapFactory.Options();
        opts.inSampleSize = sample;
        return BitmapFactory.decodeByteArray(data, 0, data.length, opts);
    }
}
