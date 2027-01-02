package com.gta6.ifruit;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.drawable.Drawable;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.DisplayCutout;
import android.view.HapticFeedbackConstants;
import android.view.LayoutInflater;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.animation.PathInterpolator;
import android.view.inputmethod.InputMethodManager;
import android.widget.ArrayAdapter;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.ListView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** Search the current game snapshot without replacing the map or changing its centre. */
final class GpsPlaces {
    interface Entry {
        String name();
        default String keywords() { return name(); }
        String subtitle();
        Drawable icon(int pixels);
        boolean select(boolean longPress);
        boolean sameRow(Entry other);
    }

    private final View root, body, backdrop, handle, voice, mic, clear, close, guidance, rail, recenter;
    private final View dock, actions, waypoint, readout, follow;
    private final CockpitView cockpit;
    private final TextView open, empty, confirm, pointName, pointDetail;
    private final EditText search;
    private final ListView results;
    private final InputMethodManager keyboard;
    private final ArrayAdapter<Entry> rows;
    private final ArrayList<Entry> displayed = new ArrayList<>();
    private final int slop;
    private List<? extends Entry> entries = Collections.emptyList();
    private ValueAnimator transition;
    private int cockpitWidth;
    private boolean stackedCockpit;
    private float downY;
    private int dragStartHeight, lastDragHeight;
    private boolean expanded, touchingList, confirming, micVisible, draggingHandle;
    private static final android.view.animation.PathInterpolator EASE = FruitMotion.FLUID_OUT;

    GpsPlaces(View sheet) {
        root = sheet.findViewById(R.id.gpsRoot);
        Context context = root.getContext();
        keyboard = context.getSystemService(InputMethodManager.class);
        slop = ViewConfiguration.get(context).getScaledTouchSlop();
        guidance = root.findViewById(R.id.gpsGuidance);
        rail = root.findViewById(R.id.gpsRail);
        cockpit = root.findViewById(R.id.cockpitPane);
        recenter = root.findViewById(R.id.gpsRecenter);
        follow = root.findViewById(R.id.gpsFollow);
        readout = root.findViewById(R.id.gpsReadout);
        dock = root.findViewById(R.id.gpsDock);
        actions = root.findViewById(R.id.gpsActions);
        waypoint = root.findViewById(R.id.gpsWaypoint);
        confirm = root.findViewById(R.id.gpsConfirm);
        pointName = root.findViewById(R.id.gpsPointName);
        pointDetail = root.findViewById(R.id.gpsPointDetail);
        body = root.findViewById(R.id.gpsResultsBody);
        backdrop = root.findViewById(R.id.gpsBackdrop);
        handle = root.findViewById(R.id.gpsGrab);
        voice = root.findViewById(R.id.gpsVoice);
        mic = root.findViewById(R.id.gpsMic);
        clear = root.findViewById(R.id.gpsClear);
        open = root.findViewById(R.id.gpsPlaces);
        close = root.findViewById(R.id.gpsCollapsePlaces);
        empty = root.findViewById(R.id.gpsEmpty);
        search = root.findViewById(R.id.gpsSearch);
        results = root.findViewById(R.id.gpsResults);

        rows = new ArrayAdapter<Entry>(context, R.layout.gps_place_row, displayed) {
            @Override public View getView(int index, View row, ViewGroup parent) {
                if (row == null) row = LayoutInflater.from(context).inflate(R.layout.gps_place_row, parent, false);
                Entry item = getItem(index);
                ((ImageView) row.findViewById(R.id.placeIcon)).setImageDrawable(item.icon(dp(36)));
                ((TextView) row.findViewById(R.id.placeName)).setText(item.name());
                ((TextView) row.findViewById(R.id.placeMeta)).setText(item.subtitle());
                // Bind actions to the exact displayed revision even during a moving refresh.
                row.setTag(item);
                return row;
            }
        };
        results.setAdapter(rows);
        results.setEmptyView(empty);
        results.setOnItemClickListener((parent, row, position, id) -> select(row, false));
        results.setOnItemLongClickListener((parent, row, position, id) -> select(row, true));
        results.setOnTouchListener((v, event) -> {
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    touchingList = true;
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    touchingList = false;
                    break;
            }
            return false;
        });
        search.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence text, int start, int count, int after) {}
            public void onTextChanged(CharSequence text, int start, int before, int count) {
                refresh();
                results.setSelection(0);
            }
            public void afterTextChanged(Editable text) {}
        });
        search.setOnEditorActionListener((v, action, event) -> { hideKeyboard(); return true; });
        open.setOnClickListener(v -> expand(true));
        close.setOnClickListener(v -> dismiss());
        backdrop.setOnClickListener(v -> dismiss());
        handle.setOnClickListener(v -> {
            if (confirming) waypoint.findViewById(R.id.gpsCancel).performClick();
            else if (!dismiss()) expand(false);
        });
        handle.setOnTouchListener((v, event) -> {
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    downY = event.getRawY();
                    dragStartHeight = body.getVisibility() == View.GONE ? 0 : Math.max(0, body.getLayoutParams().height);
                    lastDragHeight = dragStartHeight;
                    draggingHandle = false;
                    if (!confirming && transition != null) {
                        transition.cancel();
                        transition = null;
                    }
                    break;
                case MotionEvent.ACTION_MOVE:
                    if (confirming) break;
                    float dy = event.getRawY() - downY;
                    if (!draggingHandle && Math.abs(dy) >= slop && (open.isEnabled() || expanded)) {
                        draggingHandle = true;
                        body.setVisibility(View.VISIBLE);
                        backdrop.setVisibility(View.VISIBLE);
                        if (!expanded) {
                            refresh();
                        }
                    }
                    if (draggingHandle) {
                        int max = maxHeight();
                        int raw = Math.round(dragStartHeight - dy);
                        int clamped;
                        if (raw <= 0) clamped = 0;
                        else if (raw <= max) clamped = raw;
                        else clamped = max + Math.round((raw - max) * 0.22f);
                        lastDragHeight = clamped;
                        setHeight(clamped);
                    }
                    break;
                case MotionEvent.ACTION_UP:
                    if (confirming || !draggingHandle) {
                        float dyUp = event.getRawY() - downY;
                        if (confirming || Math.abs(dyUp) < slop) v.performClick();
                        else if (dyUp > 0) dismiss();
                        else expand(false);
                    } else {
                        draggingHandle = false;
                        int max = maxHeight();
                        float dyEnd = event.getRawY() - downY;
                        boolean openTarget = lastDragHeight > max * 0.35f || dyEnd < -dp(36);
                        if (openTarget && open.isEnabled()) {
                            transition(true);
                            refresh();
                        } else {
                            hideKeyboard();
                            transition(false);
                        }
                    }
                    break;
                case MotionEvent.ACTION_CANCEL:
                    if (draggingHandle) {
                        draggingHandle = false;
                        transition(expanded);
                    }
                    break;
            }
            return true;
        });
        root.addOnLayoutChangeListener((view, l, t, r, b, oldL, oldT, oldR, oldB) -> {
            positionControls();
            if (expanded && (oldB - oldT != b - t)) {
                if (transition != null) transition.cancel();
                setHeight(maxHeight());
            }
        });
        guidance.addOnLayoutChangeListener((view, l, t, r, b, oldL, oldT, oldR, oldB) -> {
            if (stackedCockpit && b - t != oldB - oldT) positionControls();
        });
        sheet.addOnLayoutChangeListener((view, l, t, r, b, oldL, oldT, oldR, oldB) -> {
            if (l != oldL || r != oldR) positionControls();
        });
    }

    void reserveCockpitSpace(int width, boolean stacked) {
        stacked &= width > 0;
        if (cockpitWidth == width && stackedCockpit == stacked) return;
        cockpitWidth = width;
        stackedCockpit = stacked;
        positionControls();
    }

    private void positionControls() {
        int margin = dp(12);
        WindowInsets insets = root.getRootWindowInsets();
        DisplayCutout cutout = insets == null ? null : insets.getDisplayCutout();
        int edge = margin;
        if (cutout != null) {
            View sheet = (View) root.getParent();
            View host = sheet != null && sheet.getParent() instanceof View ? (View) sheet.getParent() : null;
            FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) sheet.getLayoutParams();
            int hostW = host == null ? 0 : host.getWidth();
            boolean fullSpan = lp.width == ViewGroup.LayoutParams.MATCH_PARENT || hostW <= 0;
            boolean touchesLeft = fullSpan || lp.leftMargin <= 0;
            boolean touchesRight = fullSpan || lp.width <= 0 || lp.leftMargin + lp.width >= hostW;
            boolean rtl = root.getLayoutDirection() == View.LAYOUT_DIRECTION_RTL;
            edge += rtl
                    ? (touchesLeft ? cutout.getSafeInsetLeft() : 0)
                    : (touchesRight ? cutout.getSafeInsetRight() : 0);
        }
        endMargin(rail, edge);
        // Reserve the narrow edge lane before laying out the floating cards.
        int cockpitInset = edge + rail.getLayoutParams().width + margin;
        int reserve = cockpitWidth == 0 ? 0 : cockpitWidth + cockpitInset;
        int width = Math.max(1, Math.min(dp(560),
                root.getWidth() - 2 * margin - (stackedCockpit ? 0 : reserve)));
        positionCard(guidance, width, android.view.Gravity.TOP);
        positionCard(dock, width, android.view.Gravity.BOTTOM);
        endMargin(cockpit, cockpitInset);
        FrameLayout.LayoutParams cockpitParams = (FrameLayout.LayoutParams) cockpit.getLayoutParams();
        int top = stackedCockpit ? guidance.getHeight() + 2 * margin : margin;
        if (cockpitParams.topMargin != top) {
            cockpitParams.topMargin = top;
            cockpit.setLayoutParams(cockpitParams);
        }
        cockpit.setHeightLimit(stackedCockpit ? Math.max(dp(64), root.getHeight() - top - dp(92)) : 0);
        // On short displays, tracking buttons share the rail's vertical space.
        boolean shortMap = root.getHeight() < dp(560);
        int tracking = !shortMap ? edge : cockpitWidth == 0 ? cockpitInset : margin + reserve;
        endMargin(recenter, tracking);
        endMargin(follow, tracking);
        FrameLayout.LayoutParams readoutParams = (FrameLayout.LayoutParams) readout.getLayoutParams();
        int readoutBottom = dp(shortMap && cockpitWidth > 0 ? 154 : 104);
        if (readoutParams.bottomMargin != readoutBottom) {
            readoutParams.bottomMargin = readoutBottom;
            readout.setLayoutParams(readoutParams);
        }
    }

    private void positionCard(View view, int width, int verticalGravity) {
        FrameLayout.LayoutParams params = (FrameLayout.LayoutParams) view.getLayoutParams();
        int gravity = verticalGravity | (cockpitWidth == 0 || stackedCockpit
                ? android.view.Gravity.CENTER_HORIZONTAL : android.view.Gravity.START);
        if (params.width == width && params.gravity == gravity) return;
        params.width = width;
        params.gravity = gravity;
        view.setLayoutParams(params);
    }

    private static void endMargin(View view, int margin) {
        FrameLayout.LayoutParams params = (FrameLayout.LayoutParams) view.getLayoutParams();
        if (params.getMarginEnd() == margin) return;
        params.setMarginEnd(margin);
        view.setLayoutParams(params);
    }

    private int dp(float units) { return Math.round(units * root.getResources().getDisplayMetrics().density); }

    private static void size(View view, int width, int height) {
        ViewGroup.LayoutParams params = view.getLayoutParams();
        if (params.width == width && params.height == height) return;
        params.width = width;
        params.height = height;
        view.setLayoutParams(params);
    }

    private int maxHeight() {
        // Keep at least the search field and one row usable when the IME resizes the window.
        int height = root.getHeight();
        return Math.max(0, Math.min(dp(410), Math.min(height - dp(108),
                Math.max(dp(112), Math.round(height * .47f)))));
    }

    private void setHeight(int height) {
        size(body, ViewGroup.LayoutParams.MATCH_PARENT, height);
        backdrop.setAlpha(Math.min(1f, height / (float) Math.max(1, maxHeight())));
    }

    private void transition(boolean show) {
        if (transition != null) transition.cancel();
        int from = body.getVisibility() == View.GONE ? 0 : Math.max(0, body.getLayoutParams().height);
        int to = show ? maxHeight() : 0;
        expanded = show;
        controls();
        if (!FruitMotion.enabled()) {
            if (show) {
                body.setVisibility(View.VISIBLE);
                backdrop.setVisibility(View.VISIBLE);
                setHeight(to);
            } else {
                finishClose();
            }
            return;
        }
        body.setVisibility(View.VISIBLE);
        backdrop.setVisibility(View.VISIBLE);
        setHeight(from);
        transition = ValueAnimator.ofInt(from, to);
        transition.setDuration(show ? 300 : 210);
        transition.setInterpolator(EASE);
        transition.addUpdateListener(a -> setHeight((int) a.getAnimatedValue()));
        transition.addListener(new AnimatorListenerAdapter() {
            @Override public void onAnimationEnd(Animator a) {
                if (a != transition) return;
                transition = null;
                if (!expanded) finishClose();
            }
        });
        transition.start();
    }

    void setMicVisible(boolean visible) {
        micVisible = visible;
        if (mic != null) mic.setVisibility(visible && !expanded ? View.VISIBLE : View.GONE);
    }

    private void controls() {
        int resting = expanded ? View.GONE : View.VISIBLE;
        int searching = expanded ? View.VISIBLE : View.GONE;
        search.setVisibility(searching);
        close.setVisibility(searching);
        open.setVisibility(resting);
        voice.setVisibility(resting);
        if (mic != null) mic.setVisibility(micVisible && !expanded ? View.VISIBLE : View.GONE);
        clear.setVisibility(clear.isEnabled() ? resting : View.GONE);
        handle.setContentDescription(expanded ? "Collapse places" : "Browse nearby places");
        int importance = expanded ? View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
                : View.IMPORTANT_FOR_ACCESSIBILITY_AUTO;
        guidance.setImportantForAccessibility(importance);
        recenter.setImportantForAccessibility(importance);
        follow.setImportantForAccessibility(importance);
        rail.setImportantForAccessibility(importance);
    }

    private void expand(boolean type) {
        if (expanded || confirming || !open.isEnabled()) return;
        transition(true);
        refresh();
        if (type) {
            search.requestFocus();
            search.post(() -> {
                if (expanded && search.hasFocus() && keyboard != null)
                    keyboard.showSoftInput(search, InputMethodManager.SHOW_IMPLICIT);
            });
        }
    }

    private void hideKeyboard() {
        if (!search.hasFocus()) return;
        if (keyboard != null) keyboard.hideSoftInputFromWindow(search.getWindowToken(), 0);
        search.clearFocus();
    }

    boolean dismiss() {
        if (!expanded) return false;
        hideKeyboard();
        transition(false);
        return true;
    }

    void showWaypoint(String name, String detail, boolean remove) {
        if (expanded) dismiss();
        pointName.setText(name);
        pointDetail.setText(detail);
        confirm.setText(remove ? "Clear pin" : "Set pin");
        confirm.setBackgroundResource(remove ? R.drawable.gps_danger : R.drawable.gps_voice_on);
        confirm.setTextColor(remove ? 0xffffadb4 : 0xff0d332e);
        HapticPlayer.feedback(waypoint, HapticFeedbackConstants.CONTEXT_CLICK);
        swapActions(true, true);
    }

    void hideWaypoint(boolean animate) {
        if (confirming) swapActions(false, animate);
    }

    private void swapActions(boolean show, boolean animate) {
        int delta = dp(56); // Extra height of the selected point row plus its bottom inset.
        boolean entering = show && !confirming;
        confirming = show;
        actions.setVisibility(show ? View.GONE : View.VISIBLE);
        waypoint.setVisibility(show ? View.VISIBLE : View.GONE);
        handle.setContentDescription(show ? "Cancel waypoint" : "Browse nearby places");
        View incoming = show ? waypoint : actions;
        incoming.animate().cancel();
        dock.animate().cancel();
        boolean runAnim = animate && FruitMotion.enabled();
        incoming.setAlpha(runAnim ? .24f : 1f);
        incoming.setTranslationY(runAnim ? dp(8) : 0f);
        dock.setTranslationY(runAnim ? (entering ? delta : show ? 0f : -delta) : 0f);
        if (runAnim) {
            incoming.animate().alpha(1f).translationY(0f).setDuration(180).setInterpolator(EASE).start();
            dock.animate().translationY(0f).setDuration(245).setInterpolator(EASE).start();
        }
        for (View control : new View[]{readout, follow, recenter}) {
            control.animate().cancel();
            if (runAnim) control.animate().translationY(show ? -delta : 0f)
                    .setDuration(245).setInterpolator(EASE).start();
            else control.setTranslationY(show ? -delta : 0f);
        }
    }

    void reset() {
        hideWaypoint(false);
        entries = Collections.emptyList();
        clear.setEnabled(false);
        clear.setVisibility(View.GONE);
        open.setEnabled(false);
        handle.setEnabled(false);
        if (transition != null) transition.cancel();
        hideKeyboard();
        expanded = false;
        controls();
        finishClose();
    }

    private void finishClose() {
        touchingList = false;
        body.setVisibility(View.GONE);
        backdrop.setVisibility(View.GONE);
        if (search.length() > 0) search.setText("");
        rows.clear();
    }

    void update(List<? extends Entry> items, boolean pin) {
        entries = items;
        open.setEnabled(true);
        handle.setEnabled(true);
        clear.setEnabled(pin);
        clear.setVisibility(pin && !expanded ? View.VISIBLE : View.GONE);
        refresh(false);
    }

    void refresh() { refresh(true); }

    private void refresh(boolean redraw) {
        if (!expanded || touchingList) return;
        String query = search.getText().toString();
        int count = 0;
        for (Entry entry : entries) {
            if (!GpsPlan.matches(entry.keywords(), query)) continue;
            if (count == displayed.size()) {
                displayed.add(entry);
                redraw = true;
            } else if (!entry.sameRow(displayed.set(count, entry))) {
                redraw = true;
            }
            count++;
        }
        if (displayed.size() > count) {
            displayed.subList(count, displayed.size()).clear();
            redraw = true;
        }
        String label = entries.isEmpty() ? "No places nearby" : "No matching places";
        if (!label.contentEquals(empty.getText())) empty.setText(label);
        if (redraw) {
            rows.notifyDataSetChanged();
        } else {
            // A new snapshot normally has the same places. Keep their tap revisions
            // fresh without rebuilding the list, icons and accessibility tree.
            int first = results.getFirstVisiblePosition();
            for (int i = 0; i < results.getChildCount() && first + i < count; i++) {
                if (first >= 0) results.getChildAt(i).setTag(displayed.get(first + i));
            }
        }
    }

    private boolean select(View row, boolean longPress) {
        if (!expanded || !(row.getTag() instanceof Entry)) return false;
        if (!((Entry) row.getTag()).select(longPress)) return false;
        if (longPress) HapticPlayer.feedback(row, HapticFeedbackConstants.LONG_PRESS);
        dismiss();
        return true;
    }
}
