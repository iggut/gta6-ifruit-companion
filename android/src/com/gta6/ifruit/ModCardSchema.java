package com.gta6.ifruit;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONObject;

/** Strict parser for declarative `ifruit-card.v1` mod cards served by `/api/mods` (P6). */
final class ModCardSchema {
    static final String SCHEMA_ID = "ifruit-card.v1";
    static final int MAX_CARDS = 16;
    static final int MAX_ITEMS = 32;
    static final int MAX_ACTIONS = 8;
    private static final double MIN_X = -10500.0, MAX_X = 8000.0;
    private static final double MIN_Y = -9000.0, MAX_Y = 10500.0;

    static final class Pin {
        final double x;
        final double y;
        Pin(double x, double y) { this.x = x; this.y = y; }
    }

    static final class Item {
        final String kind;
        final String primary;
        final String secondary;
        final Pin pin;

        Item(String kind, String primary, String secondary, Pin pin) {
            this.kind = kind;
            this.primary = primary;
            this.secondary = secondary;
            this.pin = pin;
        }
    }

    static final class Action {
        final String kind;
        final String label;
        final Pin pin;
        final long routeId;

        Action(String kind, String label, Pin pin, long routeId) {
            this.kind = kind;
            this.label = label;
            this.pin = pin;
            this.routeId = routeId;
        }
    }

    static final class ModCard {
        final String modId;
        final String title;
        final String version;
        final String summary;
        final List<Item> items;
        final List<Action> actions;

        ModCard(String modId, String title, String version, String summary,
                List<Item> items, List<Action> actions) {
            this.modId = modId;
            this.title = title;
            this.version = version;
            this.summary = summary;
            this.items = Collections.unmodifiableList(items);
            this.actions = Collections.unmodifiableList(actions);
        }
    }

    private ModCardSchema() {}

    private static boolean validText(String s, int max, boolean allowEmpty) {
        return s != null && (allowEmpty || !s.codePoints().allMatch(
                c -> Character.isWhitespace(c) || Character.isSpaceChar(c) || c == 0x85))
                && s.getBytes(StandardCharsets.UTF_8).length <= max
                && s.codePoints().noneMatch(c -> Character.isISOControl(c)
                        || c >= Character.MIN_SURROGATE && c <= Character.MAX_SURROGATE);
    }

    private static boolean validModId(String id) {
        if (id == null || id.isEmpty() || id.length() > 32) return false;
        char first = id.charAt(0);
        if (!((first >= 'a' && first <= 'z') || (first >= '0' && first <= '9'))) return false;
        for (int i = 1; i < id.length(); i++) {
            char c = id.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '_';
            if (!ok) return false;
        }
        return true;
    }

    private static String asString(Object value, String fallback) {
        return value instanceof String ? (String) value : fallback;
    }

    private static double asDouble(Object value) {
        if (value instanceof Number) return ((Number) value).doubleValue();
        return Double.NaN;
    }

    private static String optionalText(Map<?, ?> obj, String field) {
        return obj.containsKey(field) ? asString(obj.get(field), null) : "";
    }

    private static boolean onlyFields(Map<?, ?> obj, String... allowed) {
        return Set.of(allowed).containsAll(obj.keySet());
    }

    private static Pin parsePinMap(Object raw) {
        if (!(raw instanceof Map)) return null;
        Map<?, ?> map = (Map<?, ?>) raw;
        if (!onlyFields(map, "x", "y")) return null;
        double x = asDouble(map.get("x"));
        double y = asDouble(map.get("y"));
        if (!Double.isFinite(x) || !Double.isFinite(y)) return null;
        if (x < MIN_X || x > MAX_X || y < MIN_Y || y > MAX_Y) return null;
        return new Pin(x, y);
    }

    static ModCard parseCardMap(Map<?, ?> obj) {
        if (obj == null || !SCHEMA_ID.equals(asString(obj.get("schema"), ""))) return null;
        if (!onlyFields(obj, "schema", "mod_id", "title", "version", "summary", "items", "actions"))
            return null;
        String modId = asString(obj.get("mod_id"), "");
        String title = asString(obj.get("title"), "");
        String version = optionalText(obj, "version");
        String summary = optionalText(obj, "summary");
        if (!validModId(modId) || !validText(title, 80, false)
                || !validText(version, 32, true) || !validText(summary, 160, true)) {
            return null;
        }
        List<Item> items = new ArrayList<>();
        Object rawItemsObj = obj.get("items");
        if (obj.containsKey("items") && !(rawItemsObj instanceof List)) return null;
        if (rawItemsObj instanceof List) {
            List<?> rawItems = (List<?>) rawItemsObj;
            if (rawItems.size() > MAX_ITEMS) return null;
            for (Object entry : rawItems) {
                if (!(entry instanceof Map)) return null;
                Map<?, ?> it = (Map<?, ?>) entry;
                String kind = asString(it.get("kind"), "");
                if ("stat".equals(kind)) {
                    if (!onlyFields(it, "kind", "label", "value")) return null;
                    String label = asString(it.get("label"), "");
                    String val = asString(it.get("value"), "");
                    if (!validText(label, 80, false) || !validText(val, 80, false)) return null;
                    items.add(new Item(kind, label, val, null));
                } else if ("row".equals(kind)) {
                    if (!onlyFields(it, "kind", "title", "subtitle", "pin")) return null;
                    String rowTitle = asString(it.get("title"), "");
                    String sub = optionalText(it, "subtitle");
                    if (!validText(rowTitle, 80, false) || !validText(sub, 160, true)) return null;
                    Pin pin = null;
                    if (it.containsKey("pin") && it.get("pin") != null) {
                        pin = parsePinMap(it.get("pin"));
                        if (pin == null) return null;
                    }
                    items.add(new Item(kind, rowTitle, sub, pin));
                } else if ("station".equals(kind)) {
                    if (!onlyFields(it, "kind", "name", "genre")) return null;
                    String name = asString(it.get("name"), "");
                    String genre = optionalText(it, "genre");
                    if (!validText(name, 80, false) || !validText(genre, 40, true)) return null;
                    items.add(new Item(kind, name, genre, null));
                } else {
                    return null;
                }
            }
        }
        List<Action> actions = new ArrayList<>();
        Object rawActionsObj = obj.get("actions");
        if (obj.containsKey("actions") && !(rawActionsObj instanceof List)) return null;
        if (rawActionsObj instanceof List) {
            List<?> rawActions = (List<?>) rawActionsObj;
            if (rawActions.size() > MAX_ACTIONS) return null;
            for (Object entry : rawActions) {
                if (!(entry instanceof Map)) return null;
                Map<?, ?> act = (Map<?, ?>) entry;
                String kind = asString(act.get("kind"), "");
                String label = asString(act.get("label"), "");
                if (!validText(label, 80, false)) return null;
                if ("preview_pin".equals(kind)) {
                    if (!onlyFields(act, "kind", "label", "pin")) return null;
                    Pin pin = parsePinMap(act.get("pin"));
                    if (pin == null) return null;
                    actions.add(new Action(kind, label, pin, 0));
                } else if ("open_mod_route".equals(kind)) {
                    if (!onlyFields(act, "kind", "label", "route_id")) return null;
                    Object rawRouteId = act.get("route_id");
                    if (!(rawRouteId instanceof Integer || rawRouteId instanceof Long)) return null;
                    long routeId = ((Number) rawRouteId).longValue();
                    if (routeId <= 0 || routeId > 0xffffffffL) return null;
                    actions.add(new Action(kind, label, null, routeId));
                } else {
                    return null;
                }
            }
        }
        return new ModCard(modId, title.trim(), version.trim(), summary.trim(), items, actions);
    }

    static List<ModCard> parseCardsList(List<?> list) {
        if (list == null) return Collections.emptyList();
        List<ModCard> out = new ArrayList<>();
        Set<String> ids = new HashSet<>();
        for (int i = 0; i < Math.min(MAX_CARDS, list.size()); i++) {
            Object entry = list.get(i);
            if (entry instanceof Map) {
                ModCard card = parseCardMap((Map<?, ?>) entry);
                if (card != null && ids.add(card.modId)) out.add(card);
            }
        }
        return Collections.unmodifiableList(out);
    }

    private static Map<String, Object> toMap(JSONObject obj) {
        if (obj == null) return null;
        Map<String, Object> map = new LinkedHashMap<>();
        JSONArray names = obj.names();
        if (names == null) return map;
        for (int i = 0; i < names.length(); i++) {
            String key = names.optString(i);
            Object val = obj.opt(key);
            if (val == JSONObject.NULL) val = null;
            else if (val instanceof JSONObject) val = toMap((JSONObject) val);
            else if (val instanceof JSONArray) val = toList((JSONArray) val);
            map.put(key, val);
        }
        return map;
    }

    private static List<Object> toList(JSONArray array) {
        if (array == null) return null;
        List<Object> list = new ArrayList<>();
        for (int i = 0; i < array.length(); i++) {
            Object val = array.opt(i);
            if (val == JSONObject.NULL) val = null;
            else if (val instanceof JSONObject) val = toMap((JSONObject) val);
            else if (val instanceof JSONArray) val = toList((JSONArray) val);
            list.add(val);
        }
        return list;
    }

    static List<ModCard> parseCards(JSONArray array) {
        if (array == null) return Collections.emptyList();
        List<Map<String, Object>> entries = new ArrayList<>();
        for (int i = 0; i < Math.min(MAX_CARDS, array.length()); i++) {
            entries.add(toMap(array.optJSONObject(i)));
        }
        return parseCardsList(entries);
    }
}
