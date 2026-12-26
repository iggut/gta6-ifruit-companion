package com.gta6.ifruit;

public final class EditorTest {
    private static CompanionClient.Status field(long route) {
        CompanionClient.Status s = new CompanionClient.Status();
        s.routeId = route;
        s.ws = s.gameHooked = s.phoneVisible = s.batchInput = s.frameRoutes = s.scopedInput = true;
        s.textInput = s.viewOnly = true;
        return s;
    }

    public static void main(String[] args) {
        for (int i = 0; i < 11; i++) {
            CompanionClient.Status bad = field(5);
            bad.textClear = true;
            switch (i) {
                case 0: bad.touch = true; break;
                case 1: bad.camera = true; break;
                case 2: bad.managedApp = true; break;
                case 3: bad.routeId = 0; break;
                case 4: bad.stowing = true; break;
                case 5: bad.viewer = false; break;
                case 6: bad.viewOnly = false; break;
                case 7: bad.frameRoutes = false; break;
                case 8: bad.ws = false; break;
                case 9: bad.appControls = 4; break;
                case 10: bad.promptPresent = true; break;
            }
            bad.normalizeControls();
            if (bad.textInput || bad.textClear) throw new AssertionError("conflicting field " + i);
        }
        PhoneSession s = new PhoneSession("", "", "");
        CompanionClient.Status edit = field(5);
        edit.normalizeControls();
        if (edit.textClear) throw new AssertionError("default field cannot clear");
        s.updateStatus(edit, 1);
        if (!s.stageFrame(5, 2) || s.canEdit(5, 3)) throw new AssertionError("not drawn");
        s.presented(5, 4);
        if (!s.canEdit(5, 5) || s.canEdit(4, 5) || s.allowsInput(5) || s.acceptsGesture(5)
                || s.controlPhase(5) != PhoneSession.ControlPhase.TEXT) throw new AssertionError("isolation");
        if (s.canEdit(5, 5000)) throw new AssertionError("stale");
        if (!s.stageFrame(6, 6) || s.canEdit(5, 7)) throw new AssertionError("staged replacement");
        if (!PhoneSession.validInsert("café 水 📱") || !PhoneSession.validInsert("📱".repeat(64)))
            throw new AssertionError("printable Unicode");
        for (String bad : new String[]{"", "a\nb", "a\u2028b", "\t", "\udc00", "c".repeat(65)}) {
            if (PhoneSession.validInsert(bad)) throw new AssertionError("invalid insert");
        }
        System.out.println("Phone editor requires its own rendered field and printable text");
    }
}
