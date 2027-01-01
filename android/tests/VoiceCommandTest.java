package com.gta6.ifruit;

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

        require(VoiceCommand.parse("Answer call").kind == VoiceCommand.Kind.CALL_ANSWER, "answer");
        require(VoiceCommand.parse("Decline").kind == VoiceCommand.Kind.CALL_DECLINE, "decline");
        require(VoiceCommand.parse("End call.").kind == VoiceCommand.Kind.CALL_HANGUP, "hangup");
        require(VoiceCommand.parse("Clear waypoint").kind == VoiceCommand.Kind.CLEAR_PIN, "clear pin");
        require(VoiceCommand.parse("Next station").kind == VoiceCommand.Kind.STATION_NEXT, "next station");
        require(VoiceCommand.parse("Previous radio").kind == VoiceCommand.Kind.STATION_PREV, "prev station");

        require(VoiceCommand.parse("press alt f4").kind == VoiceCommand.Kind.UNKNOWN, "reject arbitrary keys");
        require(VoiceCommand.parse("delete my save").kind == VoiceCommand.Kind.UNKNOWN, "reject destructive phrase");
        require(VoiceCommand.parse("").kind == VoiceCommand.Kind.UNKNOWN, "reject empty");
        require(VoiceCommand.parse(null).kind == VoiceCommand.Kind.UNKNOWN, "reject null");
    }
}
