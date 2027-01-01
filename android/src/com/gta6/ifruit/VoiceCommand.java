package com.gta6.ifruit;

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

    private VoiceCommand() {}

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
        if (norm.equals("hang up") || norm.equals("end call")) {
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
        for (String prefix : new String[] {"navigate to ", "take me to ", "drive to ", "route to "}) {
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
