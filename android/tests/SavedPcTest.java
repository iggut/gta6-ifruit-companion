package com.gta6.ifruit;

import android.content.SharedPreferences;
import java.lang.reflect.Proxy;
import java.util.HashMap;
import java.util.Map;

/** A 1.0 pairing must survive a second game on the same address. */
public final class SavedPcTest {
    private static void check(boolean ok) {
        if (!ok) throw new AssertionError();
    }

    private static SharedPreferences storage() {
        Map<String,Object> values = new HashMap<>();
        return (SharedPreferences) Proxy.newProxyInstance(SavedPcTest.class.getClassLoader(),
                new Class<?>[]{SharedPreferences.class}, (p, m, a) -> {
            switch (m.getName()) {
                case "getAll": return new HashMap<>(values);
                case "getBoolean": case "getString": return values.getOrDefault(a[0], a[1]);
                case "edit":
                    Map<String,Object> changes = new HashMap<>();
                    return Proxy.newProxyInstance(SavedPcTest.class.getClassLoader(),
                            new Class<?>[]{SharedPreferences.Editor.class}, (e, method, args) -> {
                        switch (method.getName()) {
                            case "putString": case "putBoolean":
                                changes.put((String)args[0], args[1]); return e;
                            case "remove": changes.put((String)args[0], null); return e;
                            case "apply":
                                changes.forEach((k,v) -> { if (v == null) values.remove(k); else values.put(k,v); });
                                return null;
                            default: throw new AssertionError(method);
                        }
                    });
                default: throw new AssertionError(m);
            }
        });
    }

    public static void main(String[] args) {
        SharedPreferences prefs = storage();
        String address = "https://192.168.2.8:9768";
        prefs.edit().putString("host", address).putString("cert", "first")
                .putString("token", "pengvin").putString("pin","0077").putBoolean("handset", true).apply();
        Config.Pc old = Config.Pc.list(prefs).get(0);
        old.rename(prefs, "PengVIn");
        Config.Pc.activate(prefs, address, "vodka", "0011", false, "second", "1f6e45");
        check(Config.Pc.list(prefs).size() == 2);
        Config.Pc previous = Config.Pc.list(prefs).get(1);
        check(previous.name.equals("PengVIn") && previous.cert.equals("first") && previous.pin.equals("0077"));
        check(prefs.getString("token","").equals("vodka"));
        Config.Pc.activate(prefs, address, "pengvin", "0077", false, "first", "");
        Config.Pc other = Config.Pc.list(prefs).get(1);
        check(other.reference.equals("1f6e45") && other.cert.equals("second"));
        Config.Pc.activate(prefs, address, "vodka", "0011", false, "second", "");
        check(!other.removeIfInactive(prefs));
        check(Config.Pc.list(prefs).size() == 2);
        check(Config.Pc.list(prefs).get(0).reference.equals("1f6e45"));
        check(prefs.getString("cert","").equals("second") && prefs.getString("pin","").equals("0011"));
        Config.Pc.activate(prefs, address, "vodka", "0011", false, "second", "");
        check(Config.Pc.list(prefs).size() == 2);
        check(Config.Pc.list(prefs).get(1).removeIfInactive(prefs));
        check(Config.Pc.list(prefs).size() == 1 && prefs.getBoolean("handset",false));
        check(!prefs.getAll().containsValue("pengvin"));
        check(CompanionClient.modelHeader("SM-F966B").equals("X-iFruit-Device: SM-F966B\r\n"));
        check(CompanionClient.modelHeader("Value\r\nBad: header").isEmpty());
        check(CompanionClient.modelHeader(null).isEmpty());
        System.out.println("Saved PC tests passed");
    }
}
