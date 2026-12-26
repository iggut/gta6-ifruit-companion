package com.gta6.ifruit;

import java.util.ArrayList;
import java.util.List;

public class TouchTest implements TouchController.Callbacks {
    private final List<String> actions = new ArrayList<>();
    public void onTap(float x, float y) { actions.add("tap"); }
    public void onDirection(String direction, int ms, float x, float y) { actions.add(direction); }
    public void onAction(float x, float y) { actions.add("action"); }
    public void onBack(float x, float y) { actions.add("back"); }
    public void onWake() { actions.add("wake"); }

    private int failures;
    private void expect(String test, String... expected) {
        if (!actions.equals(List.of(expected))) {
            System.err.println(test + ": expected " + List.of(expected) + ", got " + actions);
            failures++;
        }
        actions.clear();
    }

    private void editorTap() {
        TouchController touch = new TouchController(this, 2f);
        touch.onDown(30, 50, 100);
        if (!touch.finishLocalTap(32, 54, 200) || touch.finishLocalTap(32, 54, 201))
            throw new AssertionError("a short tap should open the keyboard once");
        touch.onDown(30, 50, 100);
        touch.trackFirst(80, 50);
        if (touch.finishLocalTap(30, 50, 200)) throw new AssertionError("drag returned");
        touch.onDown(30, 50, 100);
        if (touch.finishLocalTap(30, 150, 200)) throw new AssertionError("swipe on lift");
        touch.onDown(30, 50, 100);
        if (touch.finishLocalTap(30, 50, 520)) throw new AssertionError("held too long");
        touch.onDown(30, 50, 100);
        touch.onCancel();
        if (touch.finishLocalTap(30, 50, 200)) throw new AssertionError("field changed");
        touch.onDown(30, 50, 100);
        touch.onSecondDown(30, 50, 60, 50, 120);
        if (touch.finishLocalTap(30, 50, 200)) throw new AssertionError("second finger");
        expect("local taps never send game commands");
    }

    private void directEdge() {
        TouchController touch = new TouchController(this, 3f);
        touch.onDown(15, 300, 0);
        if (touch.rawEdgeMove(138, 300) != TouchController.RawEdge.ARM
                || touch.rawEdgeMove(170, 310) != TouchController.RawEdge.WAIT
                || touch.rawLift(87, 300, 2232, true, 190, true) != TouchController.RawLift.CANCEL)
            throw new AssertionError("a partial reversal still triggered Back");
        touch.onDown(15, 300, 0);
        if (touch.rawEdgeMove(138, 300) != TouchController.RawEdge.ARM
                || touch.rawEdgeMove(138, 600) != TouchController.RawEdge.WAIT
                || touch.rawLift(138, 600, 2232, true, 190, true) != TouchController.RawLift.CANCEL)
            throw new AssertionError("a vertical turn replayed a press after arming Back");
        touch.onDown(15, 300, 0);
        touch.rawEdgeMove(138, 300);
        touch.onCancel();
        if (touch.rawLift(138, 300, 2232, true, 190, true) != TouchController.RawLift.CANCEL)
            throw new AssertionError("system cancellation produced a second Back");
        touch.onDown(15, 300, 0);
        if (touch.rawEdgeMove(15, 410) != TouchController.RawEdge.SCROLL
                || touch.rawLift(15, 470, 2232, true, 190, false) != TouchController.RawLift.DRAG)
            throw new AssertionError("ordinary vertical edge scroll lost");
        for (boolean menu : new boolean[]{false, true}) {
            touch.onDown(15, 300, 0);
            if (touch.rawLift(105, 378, 2232, menu, 190, true) != TouchController.RawLift.BACK)
                throw new AssertionError("coalesced Back at threshold");
            touch.onDown(15, 300, 0);
            if (touch.rawEdgeMove(138, 300) != TouchController.RawEdge.ARM
                    || touch.rawLift(180, 301, 2232, menu, 190, true) != TouchController.RawLift.BACK)
                throw new AssertionError("completed Back lost");
        }
        expect("raw feedback alone must not dispatch keys");
    }

    private void test() {
        editorTap();
        directEdge();
        TouchController touch = new TouchController(this, 2f);
        touch.onDown(12, 150, 0, true);
        touch.onMove(78, 148, true);
        touch.onMove(240, 152, true);
        expect("no controller command before the edge swipe ends");
        if (touch.onLongPressTimer(true)) throw new AssertionError("edge swipe became X");
        touch.onCancel(); // Android took the gesture and will issue its own Back
        touch.onUp(260, 150, 250, 1100, 0, true);
        expect("cancelled edge swipe cannot fire a second Back");
        touch.onDown(12, 150, 0, true);
        touch.onMove(105, 150, true);
        touch.onUp(170, 150, 300, 900, 0, true);
        expect("controller edge lift", "back");
        touch.onDown(12, 150, 0, true);
        touch.onUp(150, 151, 110, 1200, 0, true);
        expect("controller coalesced edge lift", "back");
        touch.onDown(12, 150, 0, true);
        touch.onMove(180, 150, true);
        touch.onUp(18, 150, 200, -1400, 0, true);
        expect("abandoned Back cannot become a tap or direction");
        touch.onDown(12, 150, 0, true);
        touch.onUp(12, 235, 130, 0, 1000, true);
        touch.onDown(12, 150, 0, true);
        touch.onUp(12, 150, 130, 0, 0, true);
        expect("edge vertical scroll and tap remain available", "DOWN", "tap");
        touch.setSideways(true);
        touch.onDown(100, 100, 0);
        touch.onUp(180, 100, 220, 0, 0, true);
        touch.onDown(100, 100, 0);
        touch.onUp(20, 100, 220, 0, 0, true);
        touch.onDown(100, 100, 0);
        touch.onUp(100, 180, 220, 0, 0, true);
        touch.onDown(100, 100, 0);
        touch.onUp(100, 60, 100, 0, -750, true);
        expect("controller drags and flicks with portrait lock", "UP", "DOWN", "RIGHT", "LEFT");
        if (!"RIGHT".equals(touch.displayDirection("UP")) || !"UP".equals(touch.displayDirection("LEFT")))
            throw new AssertionError("chevron should follow the packed page");
        touch.setNaturalScroll(true);
        touch.onDown(100, 100, 0);
        touch.onUp(180, 100, 220, 0, 0, true);
        touch.onDown(100, 100, 0);
        touch.onUp(100, 180, 220, 0, 0, true);
        expect("invert scrolling in the app's vertical direction", "DOWN", "RIGHT");
        touch.setNaturalScroll(false);
        touch.setSideways(false);
        touch.onDown(100, 100, 0);
        touch.trackFirst(100, 320);
        if (touch.rawLift(102, 101, 2160, true, 150, false) != TouchController.RawLift.CANCEL)
            throw new AssertionError("coalesced menu drag became a tap");
        touch.onDown(100, 100, 0);
        touch.trackFirst(140, 100);
        if (touch.rawLift(100, 103, 2160, false, 150, false) != TouchController.RawLift.CANCEL)
            throw new AssertionError("returned native drag became a tap");
        touch.onDown(100, 100, 0);
        touch.trackFirst(100, 125);
        if (touch.rawLift(100, 103, 800, true, 150, false) != TouchController.RawLift.CANCEL)
            throw new AssertionError("missed travel on a short landscape display");
        touch.onDown(100, 100, 0);
        if (touch.rawLift(100, 67, 800, true, 150, false) != TouchController.RawLift.DRAG)
            throw new AssertionError("short provider swipe lost on lift");
        touch.onDown(100, 100, 0);
        touch.trackFirst(95, 96);
        if (touch.rawLift(102, 104, 2160, true, 150, false) != TouchController.RawLift.TAP)
            throw new AssertionError("small finger jitter cancelled a tap");
        touch.onCancel();
        if (touch.rawLift(100, 100, 2160, true, 150, false) != TouchController.RawLift.CANCEL)
            throw new AssertionError("orphan lift");
        touch.onDown(10, 100, 1000);
        if (touch.rawLift(10, 100, 2232, true, 1150, true) != TouchController.RawLift.TAP
                || touch.rawLift(10, 100, 2232, true, 1800, true) != TouchController.RawLift.CANCEL
                || touch.rawLift(10, 100, 2232, false, 1950, true) != TouchController.RawLift.TAP)
            throw new AssertionError("edge strip must not synthesize a short tap for a menu hold");
        touch.onDown(10, 350, 1000);
        if (touch.rawLift(10, 100, 2232, true, 1950, true) != TouchController.RawLift.DRAG)
            throw new AssertionError("slow swipe at the edge was lost");
        touch.onDown(550, 777, 1000);
        touch.trackFirst(550, 795); // 9 dp of jitter, within tap slop but too far for a hold
        if (touch.rawLift(550, 777, 2232, true, 1950, false) != TouchController.RawLift.CANCEL)
            throw new AssertionError("rejected menu hold became a short tap on return");
        touch.onDown(550, 777, 1000);
        if (touch.rawLift(550, 795, 2232, true, 1950, false) != TouchController.RawLift.CANCEL)
            throw new AssertionError("jitter on lift downgraded a hold");
        touch.onDown(550, 777, 1000);
        if (touch.rawLift(550, 783, 2232, true, 1950, false) != TouchController.RawLift.TAP
                || touch.menuHoldMs(550, 783, 1950, true) != 950
                || touch.rawLift(550, 777, 2232, true, 31_001, false) != TouchController.RawLift.CANCEL)
            throw new AssertionError("stationary menu holds must carry their duration or cancel");
        touch.onDown(100, 100, 1000);
        if (touch.menuHoldMs(100, 100, 1799, true) != 0
                || touch.menuHoldMs(101, 101, 1800, true) != 800
                || touch.menuHoldMs(101, 101, 1928, true) != 928
                || touch.menuHoldMs(101, 101, 1928, false) != 0
                || touch.menuHoldMs(100, 100, 31_001, true) != 0)
            throw new AssertionError("only deliberate menu holds carry duration");
        touch.trackFirst(116, 100);
        if (touch.menuHoldMs(100, 100, 2000, true) != 0)
            throw new AssertionError("motion returning to origin became a hold");
        touch.onDown(100, 100, 2000);
        if (touch.menuHoldMs(100, 120, 3000, true) != 0)
            throw new AssertionError("movement on release became a hold");
        touch.onDown(100, 100, 3000);
        touch.onCancel();
        if (touch.menuHoldMs(100, 100, 4000, true) != 0)
            throw new AssertionError("cancelled hold");
        touch.onDown(100, 100, 4000);
        touch.onSecondDown(100, 100, 200, 200, 4100);
        if (touch.menuHoldMs(100, 100, 5000, true) != 0)
            throw new AssertionError("multi-touch hold");
        expect("menu holds never fire controller buttons");
        if (!CompanionClient.touchJson(.25f, .5f, false, false, 928, 0)
                .equals("{\"t\":\"touch\",\"x\":0.2500,\"y\":0.5000,\"down\":0,\"held_ms\":928}")
                || !CompanionClient.touchQuery(.25f, .5f, false, false, 928, 0)
                .equals("x=0.2500&y=0.5000&down=0&held_ms=928"))
            throw new AssertionError("hold wire formats");
        for (boolean down : new boolean[]{true, false}) {
            for (boolean cancel : new boolean[]{true, false}) {
                long duration = down || cancel ? 900 : 0;
                if (CompanionClient.touchQuery(0, 0, down, cancel, duration, 0).contains("held_ms")
                        || CompanionClient.touchJson(0, 0, down, cancel, duration, 0).contains("held_ms"))
                    throw new AssertionError("duration on press, cancel or short tap");
            }
        }
        touch.onDown(0,0,0);
        touch.onUp(0,80,180,0,0,true);
        expect("last segment of swipe", "DOWN");
        touch.onDown(0,0,0);
        touch.onUp(3,0,370,0,0,true);
        expect("tap just short of long press", "tap");
        touch.onDown(0,0,0);
        touch.onMove(0,44,true);
        touch.onUp(0,2,150,0,-800,true);
        expect("returning from a short drag cannot select");
        touch.onDown(0,0,0);
        touch.onMove(60,0,false);
        touch.onUp(2,0,170,-900,0,false);
        expect("returning from a short drag cannot wake");
        touch.onDown(0,0,0);
        touch.onSecondDown(0,0,200,0,60);
        touch.onTwoFingers(200,0,200,0,88,true);
        touch.onUp(200,0,90,1500,0,true);
        expect("two-finger release must never flick");
        touch.onDown(0,0,0);
        touch.onSecondDown(0,0,200,0,60);
        touch.onCancel(); // third finger, lost focus, or app handoff
        touch.onTwoFingers(1,1,201,0,120,true);
        touch.onUp(1,1,130,0,0,true);
        expect("extra fingers");
        touch.onDown(0,0,0);
        touch.onMove(0,90,true);
        touch.onSecondDown(0,90,200,0,80);
        touch.onTwoFingers(0,90,200,0,110,true);
        touch.onUp(0,0,120,0,0,true);
        expect("adding a finger mid-drag", "DOWN");
        touch.onDown(0,0,0);
        touch.onSecondDown(0,0,200,0,50);
        touch.onTwoFingers(1,2,199,2,100,false);
        touch.onTwoFingers(1,2,199,2,115,true);
        touch.onUp(1,2,120,0,0,true);
        expect("two-finger back", "back");
        touch.onDown(0,0,0);
        touch.trackFirst(0,80); // raw channel tracks travel without emitting arrows
        touch.trackFirst(0,0);
        touch.onSecondDown(0,0,200,0,90);
        touch.onTwoFingers(0,0,200,0,100,true);
        expect("adding a finger after dragging back to start");
        touch.onDown(0,0,0);
        touch.onSecondDown(0,0,200,0,280);
        touch.onTwoFingers(0,0,200,0,300,true);
        expect("late second finger");
        touch.onDown(0,0,0);
        touch.onSecondDown(0,0,200,0,100);
        touch.onTwoFingers(0,0,200,0,370,true);
        expect("hold measured from first contact");
        touch.onDown(0,0,0);
        touch.onSecondDown(0,0,200,0,50);
        touch.onTwoFingers(0,0,200,50,90,true);
        expect("second finger moved only on lift");
        touch.onDown(0,0,0);
        touch.onSecondDown(0,0,200,0,50);
        touch.onTwoFingers(0,50,200,0,90,true);
        expect("first finger moved only on lift");
        touch.onDown(0,0,0);
        touch.onMove(0,380,true);
        touch.onUp(0,380,300,0,0,true);
        expect("intentional drag", "DOWN","DOWN","DOWN","DOWN");
        touch.onDown(0,0,0);
        touch.onLongPressTimer(true);
        touch.onUp(1,1,470,0,0,true);
        expect("hold acts once", "action");
        touch.onDown(0,0,0);
        touch.onCancel();
        touch.onUp(1,1,120,0,0,true);
        expect("cancel");
        touch.onDown(100, 100, 0);
        touch.onCancel(); // Hardware Back while the first finger is still held.
        if (touch.onLongPressTimer(true)) throw new AssertionError("Back left a pending X");
        touch.onMove(300, 120, true);
        touch.onUp(300, 120, 490, 900, 0, true);
        expect("a drag after Back must not reach the previous page");
        touch.onDown(100, 100, 500);
        touch.onUp(100, 100, 590, 0, 0, true);
        expect("first new contact after Back", "tap");
        touch.setNaturalScroll(true);
        touch.onDown(0,0,0);
        touch.onUp(0,42,80,0,650,true);
        expect("natural flick", "UP");
        if (failures != 0) throw new AssertionError(failures + " touch regressions");
        System.out.println("Touch tests passed");
    }
    public static void main(String[] args) { new TouchTest().test(); }
}
