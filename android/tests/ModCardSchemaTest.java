package com.gta6.ifruit;

import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public final class ModCardSchemaTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    private static Map<String, Object> map(Object... kv) {
        Map<String, Object> m = new LinkedHashMap<>();
        for (int i = 0; i < kv.length; i += 2) {
            m.put((String) kv[i], kv[i + 1]);
        }
        return m;
    }

    public static void main(String[] args) {
        Map<String, Object> pinOk = map("x", 12.0, "y", -34.0);
        Map<String, Object> valid = map(
                "schema", "ifruit-card.v1",
                "mod_id", "vice-couriers",
                "title", "Vice Couriers",
                "version", "1.2.0",
                "items", Arrays.asList(
                        map("kind", "stat", "label", "Jobs", "value", "9"),
                        map("kind", "row", "title", "Dock", "subtitle", "$500", "pin", pinOk)),
                "actions", Arrays.asList(
                        map("kind", "preview_pin", "label", "Pin", "pin", pinOk),
                        map("kind", "open_mod_route", "label", "Open", "route_id", 42)));

        Map<String, Object> badPin = map(
                "schema", "ifruit-card.v1",
                "mod_id", "bad-pin",
                "title", "Bad Pin",
                "actions", Arrays.asList(
                        map("kind", "preview_pin", "label", "Pin", "pin", map("x", 99999.0, "y", 0.0))));

        Map<String, Object> badTitle = map(
                "schema", "ifruit-card.v1",
                "mod_id", "bad-title",
                "title", "Bad\nTitle");

        List<ModCardSchema.ModCard> cards = ModCardSchema.parseCardsList(
                Arrays.asList(valid, badPin, badTitle));
        require(cards.size() == 1, "only the valid card should survive");
        ModCardSchema.ModCard c = cards.get(0);
        require("vice-couriers".equals(c.modId) && c.items.size() == 2 && c.actions.size() == 2,
                "valid card contents preserved");
    }
}
