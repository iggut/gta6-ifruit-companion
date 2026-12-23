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

    private void test() {
        TouchController touch = new TouchController(this, 2f);
        touch.onDown(0,0,0);
        touch.onUp(0,80,180,0,0,true);
        expect("last segment of swipe", "DOWN");
        touch.onDown(0,0,0);
        touch.onUp(3,0,370,0,0,true);
        expect("tap just short of long press", "tap");
        touch.onDown(0,0,0);
        touch.onPointerDown(2);
        touch.onUp(200,0,90,1500,0,true);
        expect("two-finger release must never flick");
        touch.onDown(0,0,0);
        touch.onPointerDown(3);
        touch.onUp(1,1,130,0,0,true);
        expect("extra fingers");
        touch.onDown(0,0,0);
        touch.onMove(0,90,true);
        touch.onPointerDown(2);
        touch.onUp(0,0,120,0,0,true);
        expect("adding a finger mid-drag", "DOWN");
        touch.onDown(0,0,0);
        touch.onPointerDown(2);
        touch.onUp(1,2,120,0,0,true);
        expect("two-finger back", "back");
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
        touch.setNaturalScroll(true);
        touch.onDown(0,0,0);
        touch.onUp(0,42,80,0,650,true);
        expect("natural flick", "UP");
        if (failures != 0) throw new AssertionError(failures + " touch regressions");
        System.out.println("Touch tests passed");
    }
    public static void main(String[] args) { new TouchTest().test(); }
}
