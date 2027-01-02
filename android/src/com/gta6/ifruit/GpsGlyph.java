package com.gta6.ifruit;

import java.util.HashMap;
import java.util.Locale;
import java.util.Map;

/**
 * Maps place titles to bundled original vector glyph keys ({@code map_glyph_<key>.xml}).
 * Pure Java with no Android imports so JVM unit tests run without generated {@code R}.
 */
final class GpsGlyph {
    static final String[] KEYS = {
        "food",
        "clothing",
        "weapons",
        "garage",
        "bank",
        "house",
        "boat_workshop",
        "respray",
        "fuel",
        "safehouse",
        "hospital",
        "barber",
        "tattoo",
        "police",
        "nightlife",
        "nightclub",
        "bar",
        "cinema",
        "airfield",
        "helipad",
        "marina",
        "dock",
        "pawnshop",
        "jeweller",
        "liquor",
        "mod_shop",
        "gym",
        "mission",
        "shop",
        "landmark",
        "poi",
        "favourite",
    };

    private static final Map<String, String> BY_TITLE = new HashMap<>();

    static {
        BY_TITLE.put("food", "food");
        BY_TITLE.put("clothing", "clothing");
        BY_TITLE.put("weapons", "weapons");
        BY_TITLE.put("garage", "garage");
        BY_TITLE.put("bank", "bank");
        BY_TITLE.put("house", "house");
        BY_TITLE.put("boat workshop", "boat_workshop");
        BY_TITLE.put("vehicle respray", "respray");
        BY_TITLE.put("fuel", "fuel");
        BY_TITLE.put("safehouse", "safehouse");
        BY_TITLE.put("hospital", "hospital");
        BY_TITLE.put("barber", "barber");
        BY_TITLE.put("tattoo", "tattoo");
        BY_TITLE.put("police", "police");
        BY_TITLE.put("nightlife", "nightlife");
        BY_TITLE.put("nightclub", "nightclub");
        BY_TITLE.put("bar", "bar");
        BY_TITLE.put("cinema", "cinema");
        BY_TITLE.put("airfield", "airfield");
        BY_TITLE.put("helipad", "helipad");
        BY_TITLE.put("marina", "marina");
        BY_TITLE.put("dock", "dock");
        BY_TITLE.put("pawnshop", "pawnshop");
        BY_TITLE.put("jeweller", "jeweller");
        BY_TITLE.put("liquor store", "liquor");
        BY_TITLE.put("mod shop", "mod_shop");
        BY_TITLE.put("gym", "gym");
        BY_TITLE.put("mission", "mission");
        BY_TITLE.put("shop or activity", "shop");
        BY_TITLE.put("landmark", "landmark");
    }

    private GpsGlyph() {}

    static String key(String title, String sprite) {
        if (title == null) return "poi";
        String s = title.trim();
        if (s.isEmpty()) return "poi";
        if (s.startsWith("\u2605")) return "favourite";
        if (s.startsWith("\u25c6")) return "mission";
        String mapped = BY_TITLE.get(s.toLowerCase(Locale.ROOT));
        if (mapped != null) return mapped;
        if (sprite != null) {
            String sp = sprite.toLowerCase(Locale.ROOT);
            if (sp.contains("mission") || sp.contains("objective")) return "mission";
        }
        return "poi";
    }
}
