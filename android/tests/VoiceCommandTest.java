package com.gta6.ifruit;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

public final class VoiceCommandTest {
    private static void require(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }

    public static void main(String[] args) {
        VoiceCommand.Result r1 = VoiceCommand.parse("Navigate to my garage!");
        require(r1.kind == VoiceCommand.Kind.NAVIGATE_FAVOURITE && "garage".equals(r1.target), "fav garage");

        VoiceCommand.Result r2 = VoiceCommand.parse("Take me to the nearest gas");
        require(r2.kind == VoiceCommand.Kind.NAVIGATE_NEAREST && "gas".equals(r2.target), "nearest gas");

        VoiceCommand.Result r3 = VoiceCommand.parse("Route to favorite 2");
        require(r3.kind == VoiceCommand.Kind.NAVIGATE_FAVOURITE && "favourite 2".equals(r3.target), "US spelling");

        VoiceCommand.Result r4 = VoiceCommand.parse("Go to work");
        require(r4.kind == VoiceCommand.Kind.NAVIGATE_FAVOURITE && "work".equals(r4.target), "go to work");

        VoiceCommand.Result r5 = VoiceCommand.parse("Navigate to nearest gas station");
        require(r5.kind == VoiceCommand.Kind.NAVIGATE_NEAREST && "gas".equals(r5.target), "gas station synonym");

        VoiceCommand.Result r6 = VoiceCommand.parse("Drive to nearest safehouse");
        require(r6.kind == VoiceCommand.Kind.NAVIGATE_NEAREST && "safe house".equals(r6.target), "safehouse synonym");

        VoiceCommand.Result r7 = VoiceCommand.parse("Go to nearest store");
        require(r7.kind == VoiceCommand.Kind.NAVIGATE_NEAREST && "shop".equals(r7.target), "store synonym");

        require(VoiceCommand.parse("Answer call").kind == VoiceCommand.Kind.CALL_ANSWER, "answer");
        require(VoiceCommand.parse("Decline").kind == VoiceCommand.Kind.CALL_DECLINE, "decline");
        require(VoiceCommand.parse("End call.").kind == VoiceCommand.Kind.CALL_HANGUP, "hangup");
        require(VoiceCommand.parse("Hangup").kind == VoiceCommand.Kind.CALL_HANGUP, "hangup single word");
        require(VoiceCommand.parse("Clear waypoint").kind == VoiceCommand.Kind.CLEAR_PIN, "clear pin");
        require(VoiceCommand.parse("Next station").kind == VoiceCommand.Kind.STATION_NEXT, "next station");
        require(VoiceCommand.parse("Previous radio").kind == VoiceCommand.Kind.STATION_PREV, "prev station");

        require(VoiceCommand.parse("press alt f4").kind == VoiceCommand.Kind.UNKNOWN, "reject arbitrary keys");
        require(VoiceCommand.parse("delete my save").kind == VoiceCommand.Kind.UNKNOWN, "reject destructive phrase");
        require(VoiceCommand.parse("teleport to home").kind == VoiceCommand.Kind.UNKNOWN, "reject teleport");
        require(VoiceCommand.parse("press enter").kind == VoiceCommand.Kind.UNKNOWN, "reject press enter");
        require(VoiceCommand.parse("run script").kind == VoiceCommand.Kind.UNKNOWN, "reject run script");
        require(VoiceCommand.parse("").kind == VoiceCommand.Kind.UNKNOWN, "reject empty");
        require(VoiceCommand.parse(null).kind == VoiceCommand.Kind.UNKNOWN, "reject null");

        VoiceCommand.Result best = VoiceCommand.parseBest(Arrays.asList("um static", "clear pin"));
        require(best.kind == VoiceCommand.Kind.UNKNOWN, "lower-ranked command cannot override an unknown top result");
        require(VoiceCommand.parseBest(Arrays.asList("answer call", "decline call")).kind
                == VoiceCommand.Kind.UNKNOWN, "conflicting call commands require a retry");
        require(VoiceCommand.parseBest(Arrays.asList("navigate to home", "navigate to work")).kind
                == VoiceCommand.Kind.UNKNOWN, "conflicting destinations require a retry");
        require(VoiceCommand.parseBest(Arrays.asList("clear pin", "cancel route")).kind
                == VoiceCommand.Kind.CLEAR_PIN, "equivalent commands agree");
        require(VoiceCommand.parseBest(Arrays.asList("press enter", "bad audio")).kind == VoiceCommand.Kind.UNKNOWN,
                "parseBest unknown when all invalid");
        require(VoiceCommand.parseBest(null).kind == VoiceCommand.Kind.UNKNOWN, "parseBest null");

        require(VoiceCommand.favouriteSlotIndex("home") == 0, "slot home");
        require(VoiceCommand.favouriteSlotIndex("garage") == 1, "slot garage");
        require(VoiceCommand.favouriteSlotIndex("work") == 2, "slot work");
        require(VoiceCommand.favouriteSlotIndex("favourite 1") == 3, "slot fav 1");
        require(VoiceCommand.favouriteSlotIndex("favourite 2") == 4, "slot fav 2");
        require(VoiceCommand.favouriteSlotIndex("favourite 3") == 5, "slot fav 3");
        require(VoiceCommand.favouriteSlotIndex("casino") == -1, "slot unknown");

        List<VoiceCommand.PlaceCandidate> places = Arrays.asList(
                new VoiceCommand.PlaceCandidate("★ Garage", "", 5, 5),
                new VoiceCommand.PlaceCandidate("Police Station", "police_station", 10, 0),
                new VoiceCommand.PlaceCandidate("Radio Station", "radio", 15, 0),
                new VoiceCommand.PlaceCandidate("Vice Customs", "garage", 120, 90),
                new VoiceCommand.PlaceCandidate("West Auto Repair", "repair", 40, 30),
                new VoiceCommand.PlaceCandidate("Ron Fuel", "gas", 200, 100),
                new VoiceCommand.PlaceCandidate("LTD Gas", "fuel", 80, 60),
                new VoiceCommand.PlaceCandidate("Binco Clothing", "clothes", 50, 50),
                new VoiceCommand.PlaceCandidate("24/7 Market", "shop", 20, 20),
                new VoiceCommand.PlaceCandidate("Ocean View Apartment", "safehouse", 90, 90),
                new VoiceCommand.PlaceCandidate("Downtown Hideout", "house", 30, 40)
        );
        require(VoiceCommand.findNearestIndex("garage", places) == 4, "nearest garage skips saved star");
        require(VoiceCommand.findNearestIndex("gas", places) == 6, "nearest gas ignores police/radio station");
        require(VoiceCommand.findNearestIndex("shop", places) == 8, "nearest shop");
        require(VoiceCommand.findNearestIndex("safe house", places) == 10, "nearest safe house");
        require(VoiceCommand.findNearestIndex("gas", Collections.singletonList(
                new VoiceCommand.PlaceCandidate("Police Station", "police", 10, 10))) == -1, "no false gas match");
        require(VoiceCommand.findNearestIndex("unknown", places) == -1, "unknown category");
    }
}
