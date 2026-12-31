package com.gta6.ifruit;

import android.app.AlertDialog;
import android.app.Dialog;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.MotionEvent;
import android.view.View;
import android.widget.*;
import java.util.ArrayList;
import java.util.concurrent.Executor;
import org.json.JSONArray;
import org.json.JSONObject;

/** Authenticated, foreground-only navigation. No location permission or background capture. */
final class GpsOverlay {
    private final View link;
    private final Executor sender;
    private final Context context;
    private final GpsBackground background;
    private final Runnable expire = this::lost;
    private final Runnable staleDirections = () -> showDirections(null);
    private Dialog panel;
    private AlertDialog alert;
    private Runnable refreshResults;
    private MapView map;
    // Keep completed blocks across Done → GPS, never across standby connections.
    private GpsRoads roads;
    private final GpsPlan.PinTracker pinTracker = new GpsPlan.PinTracker();
    private boolean pinResetPending;
    private TextView instruction;
    private volatile WsClient active;
    private WsClient standby;
    private Handset.Drive reading;
    private boolean miles;
    private GpsVoice voice;

    GpsOverlay(View link, Executor sender) {
        this.link = link;
        context = link.getContext();
        this.sender = sender;
        background = new GpsBackground(link, () -> { if (map != null) map.fitMap(); },
                (c, scale) -> { if (map != null) map.drawAlignment(c, scale); });
        link.setOnClickListener(v -> open());
    }

    void pair(CompanionClient connection) { background.pair(connection); }

    void status(WsClient socket, CompanionClient.Status status) {
        if (!status.interactiveGps || status.phoneVisible || status.stowing || status.viewer
                || status.callHandoff || status.promptPresent || status.gameCall != null || (status.notice != null && status.notice.call)) {
            stop();
            return;
        }
        if (standby != socket) roads = new GpsRoads();
        standby = socket;
        link.setVisibility(View.VISIBLE);
        long left = status.driveDeadline() - android.os.SystemClock.elapsedRealtime();
        link.removeCallbacks(staleDirections);
        showDirections(left > 0 ? status.drive : null);
        if (left > 0) link.postDelayed(staleDirections, left);
    }

    void stop() {
        standby = null;
        roads = null;
        link.setVisibility(View.GONE);
        if (panel != null) panel.dismiss();
        close();
        reading = null;
        link.removeCallbacks(staleDirections);
    }

    private void close() {
        if (roads != null) roads.pause();
        background.pause();
        active = null;
        link.removeCallbacks(poll);
        link.removeCallbacks(expire);
        if (alert != null) alert.dismiss();
        alert = null;
        refreshResults = null;
        panel = null;
        map = null;
        pinTracker.clear();
        pinResetPending = false;
        voice(false);
    }

    private final Runnable poll = new Runnable() {
        public void run() {
            WsClient owner = active;
            if (owner == null || !owner.isOpen()) return;
            String request = roads.request(map.world, map.fresh() && !background.hasImage());
            sender.execute(() -> {
                if (owner == active) owner.sendText(request);
            });
            link.postDelayed(this, 500);
        }
    };

    private void open() {
        if (standby == null || !standby.isOpen() || panel != null) return;
        active = standby;
        miles = context.getSharedPreferences("ifruit", Context.MODE_PRIVATE).getBoolean("drive_miles", false);
        panel = new Dialog(context, android.R.style.Theme_Material_NoActionBar);
        panel.setContentView(R.layout.gps);
        panel.setOnDismissListener(d -> { if (d == panel) close(); });
        ((FrameLayout)panel.findViewById(R.id.gpsCanvas)).addView(map = new MapView(context), 0);
        instruction = panel.findViewById(R.id.gpsInstruction);
        panel.findViewById(R.id.gpsMap).setOnClickListener(v -> background.show());
        panel.findViewById(R.id.gpsDone).setOnClickListener(v -> panel.dismiss());
        panel.findViewById(R.id.gpsOut).setOnClickListener(v -> map.zoom(2));
        panel.findViewById(R.id.gpsIn).setOnClickListener(v -> map.zoom(.5f));
        panel.findViewById(R.id.gpsPlaces).setOnClickListener(v -> places());
        panel.findViewById(R.id.gpsClear).setOnClickListener(v -> {
            if (map.fresh() && map.pin) confirm(map.plan.clear(PhoneSound.nowMs()), "");
        });
        ((CheckBox)panel.findViewById(R.id.gpsVoice)).setOnCheckedChangeListener((v, on) -> voice(on));
        lost();
        panel.show();
        poll.run();
    }

    private void voice(boolean enabled) {
        if (voice != null) voice.close();
        pinTracker.clear();
        pinResetPending = false;
        voice = enabled ? new GpsVoice(context, miles) : null;
        if (enabled) message("Voice on · Drive toward a turn for directions");
    }

    private void showDirections(Handset.Drive current) {
        reading = current;
        if (map == null) return;
        boolean fresh = map.fresh();
        boolean reset = fresh && (!map.pin || pinResetPending);
        if (fresh) pinResetPending = false;
        if (voice != null) voice.update(fresh && map.pin ? current : null, reset);
        if (!fresh) {
            instruction.setText("Waiting for the game… Keep iFruit stowed.");
            return;
        }
        if (current == null) {
            instruction.setText(map.pin ? "Game waypoint active" : "Tap the map or choose a nearby place.");
            return;
        }
        Handset.Drive.Display d = new Handset.Drive.Display(current, miles);
        instruction.setText(d.symbol == Handset.Drive.Display.Symbol.PIN ? "Tap the map to set a waypoint." : d.notice);
    }

    void receive(WsClient owner, JSONObject value, long started) {
        if (active != owner || !owner.isOpen() || map == null) return;
        long left = value.optLong("ttl_ms", 0) - (PhoneSound.nowMs() - started);
        if (left <= 0 || left > 1600 || value.optLong("revision", 0) == 0) {
            lost();
            return;
        }
        map.update(value, started);
        if (refreshResults != null) refreshResults.run();
        link.removeCallbacks(expire);
        link.postDelayed(expire, left);
        panel.findViewById(R.id.gpsClear).setEnabled(map.pin);
        panel.findViewById(R.id.gpsPlaces).setEnabled(!map.items.isEmpty());
        showDirections(reading);
    }

    private void lost() {
        if (map == null) return;
        background.pause();
        if (alert != null) alert.dismiss();
        panel.findViewById(R.id.gpsClear).setEnabled(false);
        panel.findViewById(R.id.gpsPlaces).setEnabled(false);
        map.plan = null;
        map.position(null);
        map.invalidate();
        showDirections(reading);
    }

    private void message(String text) {
        Toast.makeText(context, text, Toast.LENGTH_SHORT).show();
    }

    void stale(WsClient owner) {
        if (owner == active) message("Map changed. Select your destination again.");
    }

    private void confirm(GpsPlan.Change change, String title) {
        if (change == null || !map.fresh()) { stale(active); return; }
        String distance = Handset.Drive.range(Math.hypot(change.x, change.y), miles);
        String question = change.clear ? "Remove the game waypoint?" :
                (map.pin ? "Replace the game waypoint?" : "Set a game waypoint?");
        AlertDialog dialog = new AlertDialog.Builder(context)
            .setTitle(question)
            .setMessage(change.clear ? "This also clears the pin on the game map."
                    : title + " · " + Handset.direction(Math.toDegrees(Math.atan2(change.x, change.y)))
                            + " " + distance + " away")
            .setNegativeButton("Cancel", null)
            .setPositiveButton(change.clear ? "Clear pin" : "Set pin", (d, which) -> {
                WsClient owner = active;
                if (owner == null || map == null || !map.fresh()) return;
                sender.execute(() -> {
                    String json = change.json(PhoneSound.nowMs());
                    if (owner != active) return;
                    if (json == null || owner.sendText(json) != WsClient.Delivery.SENT)
                        link.post(() -> stale(owner));
                });
            }).show();
        alert = dialog;
        link.postDelayed(() -> {
            if (dialog.isShowing() && change.json(PhoneSound.nowMs()) == null) {
                dialog.dismiss();
                stale(active);
            }
        }, 4000);
    }

    private final class Place {
        final GpsPlan origin;
        final String title;
        final int x, y;
        Place(String title, int x, int y) { origin = map.plan; this.title = title; this.x = x; this.y = y; }
        @Override public String toString() {
            String direction = Handset.direction(Math.toDegrees(Math.atan2(x, y)));
            return title + "   " + direction + "   " + Handset.Drive.range(Math.hypot(x, y), miles);
        }
    }
    private void places() {
        if (!map.fresh()) return;
        EditText search = new EditText(context);
        search.setSingleLine();
        search.setHint("Search nearby places");
        search.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        ArrayAdapter<Place> list = new ArrayAdapter<>(context, android.R.layout.simple_list_item_1);
        AlertDialog results = new AlertDialog.Builder(context).setCustomTitle(search).setNegativeButton("Cancel", null)
                .setAdapter(list, (d,i) -> {
                    if (map == null || i < 0 || i >= list.getCount()) return;
                    Place p = list.getItem(i);
                    confirm(p.origin.select(p.x,p.y,PhoneSound.nowMs()), p.title);
                }).show();
        // Refresh while typing. Never replace the visible rows beneath a held finger.
        Runnable refresh = () -> {
            if (!results.isShowing() || results.getListView().isPressed() || map == null) return;
            list.setNotifyOnChange(false);
            list.clear();
            for (Place item : map.items)
                if (GpsPlan.matches(item.title, search.getText().toString())) list.add(item);
            list.notifyDataSetChanged();
        };
        search.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            public void onTextChanged(CharSequence s, int start, int before, int count) { refresh.run(); }
            public void afterTextChanged(Editable s) {}
        });
        results.setOnDismissListener(d -> { if (refreshResults == refresh) refreshResults = null; });
        refreshResults = refresh;
        alert = results;
        refresh.run();
    }

    /** A relative route diagram, deliberately independent of external map tiles. */
    private final class MapView extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path = new Path();
        private final GpsPlan.Labels labels = new GpsPlan.Labels();
        private final float unit = getResources().getDisplayMetrics().density;
        private float widthMetres = background.fit(1200), heading;
        private GpsMapProjection.World world;
        private int pinX, pinY;
        private boolean pin;
        private final ArrayList<Place> items = new ArrayList<>();
        private GpsPlan plan;
        private int[] route = new int[0];

        MapView(Context context) {
            super(context);
            setContentDescription("North-up route diagram. Use Nearby for a list of destinations.");
            setBackgroundColor(0xff191a31);
            paint.setStrokeJoin(Paint.Join.ROUND);
            paint.setStrokeCap(Paint.Cap.ROUND);
            setOnTouchListener((v, event) -> {
                if (event.getActionMasked() == MotionEvent.ACTION_DOWN && fresh()) {
                    select(event.getX(), event.getY());
                    return true;
                }
                return false;
            });
        }
        void fitMap() {
            widthMetres = background.fit(widthMetres);
            invalidate();
        }
        void zoom(float by) {
            widthMetres = Math.max(150, Math.min(19200, widthMetres * by));
            invalidate();
        }
        private float scale() {
            return widthMetres / Math.max(1, Math.min(getWidth(),getHeight()));
        }
        boolean fresh() { return plan != null && plan.fresh(PhoneSound.nowMs()); }

        void position(GpsMapProjection.World fix) {
            world = fix;
            TextView coordinates = panel.findViewById(R.id.gpsWorld);
            coordinates.setVisibility(fix == null ? GONE : VISIBLE);
            String label = fix == null ? "" : fix.label();
            if (!label.contentEquals(coordinates.getText())) coordinates.setText(label);
        }

        void update(JSONObject value, long started) {
            JSONArray point = value.optJSONArray("world");
            position(point != null && point.length() == 2 && point.opt(0) instanceof Number
                    && point.opt(1) instanceof Number
                    ? GpsMapProjection.World.at(point.optDouble(0), point.optDouble(1)) : null);
            plan = new GpsPlan(value.optLong("revision", 0), started, value.optLong("ttl_ms", 0));
            roads.update(value, world);
            heading = value.optInt("heading", 0);
            JSONArray target = value.optJSONArray("pin");
            pin = target != null && target.length() == 2;
            if (pin) {
                pinX = target.optInt(0);
                pinY = target.optInt(1);
            }
            JSONArray offset = value.optJSONArray("offset");
            boolean hasOffset = offset != null && offset.length() == 2;
            if (pinTracker.resetNeeded(value.optString("origin", ""), pin, hasOffset,
                    hasOffset ? offset.optInt(0) : 0, hasOffset ? offset.optInt(1) : 0, pinX, pinY)) {
                pinResetPending = true;
                reading = null;
            }
            JSONArray line = value.optJSONArray("route");
            route = new int[line == null ? 0 : Math.min(121, line.length()) * 2];
            for (int i = 0; i < route.length; i += 2) {
                JSONArray p = line.optJSONArray(i/2);
                if (p == null || p.length() != 2) { route = new int[0]; break; }
                route[i] = p.optInt(0);
                route[i+1] = p.optInt(1);
            }
            items.clear();
            JSONArray places = value.optJSONArray("places");
            if (places != null) for (int i = 0; i < Math.min(80, places.length()); i++) {
                JSONObject p = places.optJSONObject(i);
                if (p != null && p.has("x") && p.has("y"))
                    items.add(new Place(p.optString("name","Place"),p.optInt("x"),p.optInt("y")));
            }
            background.update(value, plan);
            invalidate();
        }

        private void drawAlignment(Canvas c, float scale) {
            paint.setStyle(Paint.Style.FILL);
            for (Place item : items) {
                paint.setColor(0xff18152b);
                c.drawCircle(item.x/scale, -item.y/scale, 5*unit, paint);
                paint.setColor(0xffd8b2ff);
                c.drawCircle(item.x/scale, -item.y/scale, 3.5f*unit, paint);
            }
            if (pin) {
                paint.setColor(0xffff7197);
                c.drawCircle(pinX/scale, -pinY/scale, 6*unit, paint);
            }
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(3*unit);
            paint.setColor(0xff73f6d6);
            c.drawCircle(0, 0, 9*unit, paint);
        }

        private void select(float x, float y) {
            float best = 18 * unit;
            Place choice = null;
            for (Place item : items) {
                float d = (float)Math.hypot(getWidth()/2f + item.x/scale() - x,
                        getHeight()/2f - item.y/scale() - y);
                if (d < best) { best = d; choice = item; }
            }
            if (choice != null)
                confirm(plan.select(choice.x,choice.y,PhoneSound.nowMs()),choice.title);
            else
                confirm(plan.pick(x,y,getWidth(),getHeight(),scale(),PhoneSound.nowMs()),"Dropped pin");
        }

        @Override protected void onDraw(Canvas c) {
            if (!fresh()) return;
            float w = getWidth()/2f, h = getHeight()/2f, scale = scale();
            c.translate(w,h);
            if (background.hasImage()) background.draw(c, scale);
            else roads.draw(c, world, scale);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(unit);
            paint.setColor(0xff34384b);
            float step = widthMetres / 4, grid = step / scale;
            float gx = world == null ? 0 : world.gridX(step, scale);
            float gy = world == null ? 0 : world.gridY(step, scale);
            for (float x = gx - grid * (1 + (float)Math.ceil(w/grid)); x <= w; x += grid)
                c.drawLine(x, -h, x, h, paint);
            for (float y = gy - grid * (1 + (float)Math.ceil(h/grid)); y <= h; y += grid)
                c.drawLine(-w, y, w, y, paint);
            paint.setColor(0xffaca8cc);
            for (int i = 1; i <= 2; i++) c.drawCircle(0,0,grid*i,paint);
            labels.reset(w, h, unit);
            if (pin) {
                path.reset();
                path.moveTo(0,0);
                float lastX = 0, lastY = 0;
                for (int i = 0; i < route.length; i += 2) {
                    float x = route[i]/scale, y = -route[i+1]/scale;
                    path.lineTo(x, y);
                    labels.route(lastX, lastY, x, y);
                    lastX = x;
                    lastY = y;
                }
                paint.setColor(0xff73f6d6);
                paint.setStrokeWidth(4*unit);
                c.drawPath(path,paint);
                paint.setPathEffect(new android.graphics.DashPathEffect(new float[]{5*unit,5*unit},0));
                paint.setStrokeWidth(2*unit);
                c.drawLine(lastX, lastY, pinX/scale, -pinY/scale, paint);
                labels.route(lastX, lastY, pinX/scale, -pinY/scale);
                labels.dot(pinX/scale, -pinY/scale, 8);
                paint.setPathEffect(null);
            }
            paint.setStyle(Paint.Style.FILL);
            paint.setTextSize(12*unit);
            paint.setColor(0xffe4d4ff);
            for (Place item : items) {
                float x = item.x/scale, y = -item.y/scale;
                if (Math.abs(x)>w || Math.abs(y)>h) continue;
                c.drawCircle(x,y,4*unit,paint);
                labels.dot(x, y, 4);
            }
            int names = 0;
            for (Place item : items) {
                float x = item.x/scale, y = -item.y/scale;
                if (Math.abs(x)>w || Math.abs(y)>h) continue;
                float width = paint.measureText(item.title);
                float left = labels.place(x, y, width);
                if (Float.isNaN(left)) continue;
                paint.setColor(0xff292943);
                c.drawRoundRect(left-4*unit, y-9*unit, left+width+4*unit, y+9*unit, 4*unit, 4*unit, paint);
                paint.setColor(0xffefe9ff);
                c.drawText(item.title, left, y+4*unit, paint);
                if (++names == 4) break;
            }
            if (pin) {
                paint.setColor(0xffff7197);
                c.drawCircle(pinX/scale,-pinY/scale,8*unit,paint);
            }
            paint.setColor(0xffffffff);
            c.drawText("N ↑", -w+12*unit,-h+20*unit,paint);
            c.drawText(Handset.Drive.range(widthMetres/4, miles) + " per grid square", -w+12*unit,h-12*unit,paint);
            c.rotate(heading);
            paint.setColor(0xff74ffda);
            path.reset();
            path.moveTo(0,-15*unit);
            path.lineTo(-10*unit,10*unit);
            path.lineTo(0,6*unit);
            path.lineTo(10*unit,10*unit);
            path.close();
            c.drawPath(path,paint);
            paint.setColor(0xff111b37);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(2*unit);
            c.drawPath(path,paint);
        }
    }
}
