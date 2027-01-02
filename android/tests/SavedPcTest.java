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
        // Test replaceInactive: add new named session, replace with custom name, replace inheriting old name, reject active/stale.
        Config.Pc.activate(prefs, "https://192.168.2.9:9768", "desk", "1122", false, "cert-desk", "a1b2c3");
        check(Config.Pc.list(prefs).size() == 2);
        check(Config.Pc.replaceInactive(prefs, null, "  Living Room  "));
        check(Config.Pc.list(prefs).size() == 2);
        check(Config.Pc.list(prefs).get(0).name.equals("Living Room"));
        // Activate a third session so we have two inactive entries.
        Config.Pc.activate(prefs, "https://192.168.2.10:9768", "laptop", "3344", false, "cert-laptop", "d4e5f6");
        check(Config.Pc.list(prefs).size() == 3);
        Config.Pc activeNow = Config.Pc.list(prefs).get(0);
        check(!Config.Pc.replaceInactive(prefs, activeNow, "Bad"));
        check(Config.Pc.list(prefs).size() == 3 && Config.Pc.list(prefs).get(0).name.isEmpty());
        Config.Pc livingRoom = null, vodkaOld = null;
        for (Config.Pc item : Config.Pc.list(prefs)) {
            if ("desk".equals(item.token)) livingRoom = item;
            if ("vodka".equals(item.token)) vodkaOld = item;
        }
        check(livingRoom != null && vodkaOld != null);
        // Replace vodkaOld with a custom name; livingRoom must remain.
        check(Config.Pc.replaceInactive(prefs, vodkaOld, "New Desktop"));
        check(Config.Pc.list(prefs).size() == 2);
        check(Config.Pc.list(prefs).get(0).name.equals("New Desktop"));
        check("desk".equals(Config.Pc.list(prefs).get(1).token));
        // Stale reference to removed vodkaOld must fail closed.
        check(!Config.Pc.replaceInactive(prefs, vodkaOld, "Stale"));
        // Activate a fourth session and replace livingRoom with blank name -> inherits "Living Room".
        Config.Pc.activate(prefs, "https://192.168.2.11:9768", "fourth", "5566", false, "cert-4", "778899");
        check(Config.Pc.replaceInactive(prefs, livingRoom, "   "));
        check(Config.Pc.list(prefs).size() == 2);
        check(Config.Pc.list(prefs).get(0).name.equals("Living Room"));
        check("laptop".equals(Config.Pc.list(prefs).get(1).token));
        check(CompanionClient.modelHeader("SM-F966B").equals("X-iFruit-Device: SM-F966B\r\n"));
        check(CompanionClient.modelHeader("Value\r\nBad: header").isEmpty());
        check(CompanionClient.modelHeader(null).isEmpty());
        // A verified nearby PC can be inactive and have both a new IP and a rotated leaf.
        SharedPreferences moved = storage();
        String leaf = "a".repeat(64), key = "b".repeat(64), nextLeaf = "c".repeat(64);
        Config.Pc.activate(moved, address, "desk", "1234", false, leaf, "123abc");
        moved.edit().putString("spki", key).putString("pc_name", "Desk").apply();
        Config.Pc.activate(moved, address, "other", "4321", false, "other-cert", "");
        Config.Pc desk = Config.Pc.list(moved).get(1);
        String newAddress = "https://192.168.2.10:9768";
        LanDiscovery.Resolution candidate = new LanDiscovery.Resolution(
                newAddress, nextLeaf, key, "desk-id", true);
        check(!desk.activateRecovered(moved, candidate, "d".repeat(64)));
        check(Config.Pc.list(moved).get(0).token.equals("other"));
        check(desk.activateRecovered(moved, candidate, key));
        check(Config.Pc.list(moved).size() == 2);
        Config.Pc selected = Config.Pc.list(moved).get(0);
        check(selected.token.equals("desk") && selected.host.equals(newAddress) && selected.cert.equals(nextLeaf));
        check(selected.name.equals("Desk") && selected.reference.equals("123abc")
                && selected.spki.equals(key) && selected.hostId.equals("desk-id"));
        check(Config.Pc.list(moved).get(1).token.equals("other"));
        check(!desk.activateRecovered(moved, candidate, key)); // stale selection
        System.out.println("Saved PC tests passed");
    }
}
