package com.gta6.ifruit;

import java.util.List;
import java.util.Locale;

/** Strict allowlisted local voice command parser — never emits arbitrary desktop keys (P8). */
final class VoiceCommand {
    enum Kind {
        UNKNOWN,
        NAVIGATE_FAVOURITE,
        NAVIGATE_NEAREST,
        CLEAR_PIN,
        CALL_ANSWER,
        CALL_DECLINE,
        CALL_HANGUP,
        STATION_NEXT,
        STATION_PREV
    }

    static final class Result {
        final Kind kind;
        final String target;

        Result(Kind kind, String target) {
            this.kind = kind;
            this.target = target;
        }
    }

    static final class PlaceCandidate {
        final String title;
        final String sprite;
        final int x;
        final int y;

        PlaceCandidate(String title, String sprite, int x, int y) {
            this.title = title == null ? "" : title;
            this.sprite = sprite == null ? "" : sprite;
            this.x = x;
            this.y = y;
        }
    }

    private static final String[] GARAGE_KEYWORDS = {
            "garage", "pay n spray", "customs", "mechanic", "repair", "auto", "carwash", "impound", "parking"
    };
    private static final String[] GAS_KEYWORDS = {
            "gas station", "fuel station", "gas", "fuel", "petrol"
    };
    private static final String[] SHOP_KEYWORDS = {
            "shop", "store", "market", "ammunation", "ammo", "gun", "cloth", "barber", "tattoo",
            "24/7", "liquor", "mart", "convenience", "pharmacy", "diner", "burger", "pizza", "cafe", "bakery"
    };
    private static final String[] SAFE_HOUSE_KEYWORDS = {
            "safehouse", "safe house", "house", "home", "apartment", "motel", "hotel",
            "condo", "hideout", "crib", "villa", "penthouse"
    };

    private VoiceCommand() {}

    static Result parseBest(List<String> transcripts) {
        if (transcripts == null || transcripts.isEmpty()) return new Result(Kind.UNKNOWN, "");
        Result best = parse(transcripts.get(0));
        if (best.kind == Kind.UNKNOWN) return best;
        for (int i = 1; i < transcripts.size(); i++) {
            Result candidate = parse(transcripts.get(i));
            if (candidate.kind != Kind.UNKNOWN
                    && (candidate.kind != best.kind || !candidate.target.equals(best.target))) {
                return new Result(Kind.UNKNOWN, "");
            }
        }
        return best;
    }

    static int favouriteSlotIndex(String target) {
        if (target == null) return -1;
        switch (target) {
            case "home": return 0;
            case "garage": return 1;
            case "work": return 2;
            case "favourite 1":
            case "favorite 1": return 3;
            case "favourite 2":
            case "favorite 2": return 4;
            case "favourite 3":
            case "favorite 3": return 5;
            default: return -1;
        }
    }

    static boolean matchesNearestCategory(String category, String title, String sprite) {
        if (category == null) return false;
        String text = ((title == null ? "" : title) + " " + (sprite == null ? "" : sprite))
                .toLowerCase(Locale.ROOT)
                .replaceAll("[^a-z0-9/ ]", " ")
                .replaceAll("\\s+", " ")
                .trim();
        if (text.isEmpty()) return false;
        String[] keywords;
        switch (category) {
            case "garage": keywords = GARAGE_KEYWORDS; break;
            case "gas":
                if (text.contains("police station") || text.contains("fire station")
                        || text.contains("radio station")) {
                    return containsAnyWord(text, GAS_KEYWORDS);
                }
                keywords = GAS_KEYWORDS;
                break;
            case "shop": keywords = SHOP_KEYWORDS; break;
            case "safe house": keywords = SAFE_HOUSE_KEYWORDS; break;
            default: return false;
        }
        return containsAnyWord(text, keywords);
    }

    private static boolean containsAnyWord(String haystack, String[] needles) {
        for (String needle : needles) {
            if (needle.indexOf(' ') >= 0 || needle.indexOf('/') >= 0) {
                if (haystack.contains(needle)) return true;
                continue;
            }
            int idx = haystack.indexOf(needle);
            while (idx >= 0) {
                boolean startOk = idx == 0 || haystack.charAt(idx - 1) == ' ';
                int end = idx + needle.length();
                boolean endOk = end == haystack.length() || haystack.charAt(end) == ' ';
                if (startOk && endOk) return true;
                if (needle.equals("cloth") && startOk) return true;
                idx = haystack.indexOf(needle, idx + 1);
            }
        }
        return false;
    }

    static int findNearestIndex(String category, List<PlaceCandidate> candidates) {
        if (category == null || candidates == null || candidates.isEmpty()) return -1;
        int bestIdx = -1;
        long bestDistSq = Long.MAX_VALUE;
        for (int i = 0; i < candidates.size(); i++) {
            PlaceCandidate c = candidates.get(i);
            if (c == null || c.title.startsWith("★")) continue;
            if (!matchesNearestCategory(category, c.title, c.sprite)) continue;
            long dx = c.x;
            long dy = c.y;
            long distSq = dx * dx + dy * dy;
            if (distSq < bestDistSq) {
                bestDistSq = distSq;
                bestIdx = i;
            }
        }
        return bestIdx;
    }

    static Result parse(String transcript) {
        if (transcript == null) return new Result(Kind.UNKNOWN, "");
        String norm = transcript.toLowerCase(Locale.ROOT)
                .replaceAll("[^a-z0-9 ]", " ")
                .replaceAll("\\s+", " ")
                .trim();
        if (norm.isEmpty()) return new Result(Kind.UNKNOWN, "");

        if (norm.equals("answer") || norm.equals("answer call") || norm.equals("pick up")) {
            return new Result(Kind.CALL_ANSWER, "");
        }
        if (norm.equals("decline") || norm.equals("decline call") || norm.equals("reject call")) {
            return new Result(Kind.CALL_DECLINE, "");
        }
        if (norm.equals("hang up") || norm.equals("hangup") || norm.equals("end call")) {
            return new Result(Kind.CALL_HANGUP, "");
        }
        if (norm.equals("clear pin") || norm.equals("clear waypoint") || norm.equals("cancel route")) {
            return new Result(Kind.CLEAR_PIN, "");
        }
        if (norm.equals("next station") || norm.equals("next radio")) {
            return new Result(Kind.STATION_NEXT, "");
        }
        if (norm.equals("previous station") || norm.equals("prev station") || norm.equals("previous radio")) {
            return new Result(Kind.STATION_PREV, "");
        }

        String dest = null;
        for (String prefix : new String[] {"navigate to ", "take me to ", "drive to ", "route to ", "go to "}) {
            if (norm.startsWith(prefix)) {
                dest = norm.substring(prefix.length()).trim();
                break;
            }
        }
        if (dest != null) {
            if (dest.startsWith("the ")) dest = dest.substring(4);
            if (dest.startsWith("my ")) dest = dest.substring(3);
            if (dest.startsWith("nearest ")) {
                String place = dest.substring(8).trim();
                if ("gas station".equals(place)) place = "gas";
                else if ("safehouse".equals(place)) place = "safe house";
                else if ("store".equals(place)) place = "shop";
                if ("garage".equals(place) || "gas".equals(place) || "shop".equals(place) || "safe house".equals(place)) {
                    return new Result(Kind.NAVIGATE_NEAREST, place);
                }
                return new Result(Kind.UNKNOWN, "");
            }
            if ("home".equals(dest) || "garage".equals(dest) || "work".equals(dest)
                    || "favourite 1".equals(dest) || "favourite 2".equals(dest) || "favourite 3".equals(dest)
                    || "favorite 1".equals(dest) || "favorite 2".equals(dest) || "favorite 3".equals(dest)) {
                return new Result(Kind.NAVIGATE_FAVOURITE, dest.replace("favorite", "favourite"));
            }
        }
        return new Result(Kind.UNKNOWN, "");
    }
}
