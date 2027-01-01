package com.gta6.ifruit;

import android.content.Context;
import android.net.nsd.NsdManager;
import android.net.nsd.NsdServiceInfo;
import android.os.Build;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

/** Android NsdManager browser for `_ifruit._tcp.` (API 29–35+ safe, P1). */
final class NsdDiscovery {
    static final String SERVICE_TYPE = "_ifruit._tcp.";

    interface Listener {
        void onHostsChanged(List<LanDiscovery.DiscoveredHost> hosts);
    }

    private final Object lock = new Object();
    private final Map<String, LanDiscovery.DiscoveredHost> byService = new LinkedHashMap<>();
    private final Map<String, NsdManager.ServiceInfoCallback> api34Callbacks = new HashMap<>();
    private NsdManager manager;
    private NsdManager.DiscoveryListener discovery;
    private ExecutorService executor;
    private Listener listener;
    private boolean active;

    private static LanDiscovery.DiscoveredHost fromInfo(NsdServiceInfo info) {
        if (info == null) return null;
        String ip = null;
        if (Build.VERSION.SDK_INT >= 34) {
            List<InetAddress> addrs = info.getHostAddresses();
            for (InetAddress addr : addrs) {
                if (addr instanceof Inet4Address) {
                    ip = addr.getHostAddress();
                    break;
                }
            }
        } else {
            InetAddress addr = info.getHost();
            if (addr instanceof Inet4Address) ip = addr.getHostAddress();
        }
        if (ip == null) return null;
        Map<String, byte[]> attrs = info.getAttributes();
        if (attrs == null || attrs.isEmpty()) return null;
        Map<String, String> txt = new HashMap<>(attrs.size());
        for (Map.Entry<String, byte[]> entry : attrs.entrySet()) {
            if (entry.getKey() == null || entry.getValue() == null) continue;
            txt.put(entry.getKey(), new String(entry.getValue(), StandardCharsets.UTF_8));
        }
        return LanDiscovery.parseTxt(ip, txt);
    }

    /** Blocking bounded scan for background reconnect recovery; always cleans up. */
    static List<LanDiscovery.DiscoveredHost> discoverOnce(Context context, long timeoutMs) {
        long clamped = Math.max(500L, Math.min(timeoutMs, 3500L));
        List<LanDiscovery.DiscoveredHost> snapshot = new ArrayList<>();
        CountDownLatch done = new CountDownLatch(1);
        NsdDiscovery browser = new NsdDiscovery();
        try {
            browser.start(context, hosts -> {
                synchronized (snapshot) {
                    snapshot.clear();
                    snapshot.addAll(hosts);
                }
                if (!hosts.isEmpty()) {
                    // Wait briefly for sibling LAN PCs to answer before returning.
                    new Thread(() -> {
                        try { Thread.sleep(350L); } catch (InterruptedException ignored) {}
                        done.countDown();
                    }, "ifruit-nsd-settle").start();
                }
            });
            done.await(clamped, TimeUnit.MILLISECONDS);
        } catch (InterruptedException ignored) {
            Thread.currentThread().interrupt();
        } finally {
            browser.stop();
        }
        synchronized (snapshot) {
            return Collections.unmodifiableList(new ArrayList<>(snapshot));
        }
    }

    void start(Context context, Listener callback) {
        stop();
        if (context == null || callback == null) return;
        try {
            NsdManager nsd = (NsdManager) context.getApplicationContext().getSystemService(Context.NSD_SERVICE);
            if (nsd == null) return;
            ExecutorService exec = Executors.newSingleThreadExecutor(r -> {
                Thread t = new Thread(r, "ifruit-nsd");
                t.setDaemon(true);
                return t;
            });
            NsdManager.DiscoveryListener dl = new NsdManager.DiscoveryListener() {
                @Override public void onStartDiscoveryFailed(String serviceType, int errorCode) { stop(); }
                @Override public void onStopDiscoveryFailed(String serviceType, int errorCode) {}
                @Override public void onDiscoveryStarted(String serviceType) {}
                @Override public void onDiscoveryStopped(String serviceType) {}
                @Override public void onServiceFound(NsdServiceInfo info) {
                    if (info == null || info.getServiceName() == null) return;
                    resolve(info);
                }
                @Override public void onServiceLost(NsdServiceInfo info) {
                    if (info == null || info.getServiceName() == null) return;
                    remove(info.getServiceName());
                }
            };
            synchronized (lock) {
                manager = nsd;
                discovery = dl;
                executor = exec;
                listener = callback;
                active = true;
                byService.clear();
            }
            nsd.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, dl);
        } catch (RuntimeException ignored) {
            stop();
        }
    }

    private void resolve(NsdServiceInfo info) {
        NsdManager nsd;
        ExecutorService exec;
        String name = info.getServiceName();
        synchronized (lock) {
            if (!active || manager == null) return;
            nsd = manager;
            exec = executor;
        }
        try {
            if (Build.VERSION.SDK_INT >= 34 && exec != null) {
                NsdManager.ServiceInfoCallback cb = new NsdManager.ServiceInfoCallback() {
                    @Override public void onServiceInfoCallbackRegistrationFailed(int errorCode) {}
                    @Override public void onServiceUpdated(NsdServiceInfo updated) {
                        LanDiscovery.DiscoveredHost host = fromInfo(updated);
                        if (host != null) put(name, host);
                    }
                    @Override public void onServiceLost() { remove(name); }
                    @Override public void onServiceInfoCallbackUnregistered() {}
                };
                synchronized (lock) {
                    if (!active) return;
                    NsdManager.ServiceInfoCallback prev = api34Callbacks.put(name, cb);
                    if (prev != null) {
                        try { nsd.unregisterServiceInfoCallback(prev); } catch (RuntimeException ignored) {}
                    }
                }
                nsd.registerServiceInfoCallback(info, exec, cb);
            } else {
                nsd.resolveService(info, new NsdManager.ResolveListener() {
                    @Override public void onResolveFailed(NsdServiceInfo serviceInfo, int errorCode) {}
                    @Override public void onServiceResolved(NsdServiceInfo resolved) {
                        LanDiscovery.DiscoveredHost host = fromInfo(resolved);
                        if (host != null) put(name, host);
                    }
                });
            }
        } catch (RuntimeException ignored) {
            // Fail open: caller keeps saved endpoint.
        }
    }

    private void put(String name, LanDiscovery.DiscoveredHost host) {
        Listener cb;
        List<LanDiscovery.DiscoveredHost> copy;
        synchronized (lock) {
            if (!active) return;
            byService.put(name, host);
            cb = listener;
            copy = new ArrayList<>(byService.values());
        }
        if (cb != null) cb.onHostsChanged(Collections.unmodifiableList(copy));
    }

    private void remove(String name) {
        Listener cb;
        List<LanDiscovery.DiscoveredHost> copy;
        synchronized (lock) {
            if (!active || byService.remove(name) == null) return;
            cb = listener;
            copy = new ArrayList<>(byService.values());
        }
        if (cb != null) cb.onHostsChanged(Collections.unmodifiableList(copy));
    }

    void stop() {
        NsdManager nsd;
        NsdManager.DiscoveryListener dl;
        ExecutorService exec;
        List<NsdManager.ServiceInfoCallback> cbs;
        synchronized (lock) {
            if (!active && manager == null) return;
            active = false;
            nsd = manager;
            dl = discovery;
            exec = executor;
            cbs = new ArrayList<>(api34Callbacks.values());
            api34Callbacks.clear();
            byService.clear();
            manager = null;
            discovery = null;
            executor = null;
            listener = null;
        }
        if (nsd != null) {
            if (Build.VERSION.SDK_INT >= 34) {
                for (NsdManager.ServiceInfoCallback cb : cbs) {
                    try { nsd.unregisterServiceInfoCallback(cb); } catch (RuntimeException ignored) {}
                }
            }
            if (dl != null) {
                try { nsd.stopServiceDiscovery(dl); } catch (RuntimeException ignored) {}
            }
        }
        if (exec != null) exec.shutdownNow();
    }
}
