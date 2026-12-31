package com.carharita.app;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.ServerSocket;
import java.net.Socket;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import org.json.JSONObject;

/** Ayni agdaki (ya da hotspot'taki) cihazlari bulur, eslesir, sifreli komut tasir. Internet gerekmez. */
final class Link {
    private static final int PORT = 47115;
    private static final String MAGIC = "carHarita1";

    static final class Peer { final String id; String name; InetAddress at; long seen; Peer(String id) { this.id = id; } }
    interface Answer { void set(boolean ok); }
    interface Host {
        void peersChanged();
        /** Baska cihaz baglanmak istiyor; ekranda sor. */
        void askPair(String name, String code, Answer a);
        void cancelPair();
        /** Eslesmis cihazdan komut (arayuz parcaciginda) */
        JSONObject command(String from, JSONObject c) throws Exception;
    }
    interface Done { void result(JSONObject r, String error); }
    interface Code { void show(String code); }

    private final SharedPreferences prefs; private final Context context; private final Host host;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ExecutorService out = Executors.newCachedThreadPool();
    private final AtomicBoolean asking = new AtomicBoolean();
    private final AtomicInteger clients = new AtomicInteger();
    final Map<String, Peer> peers = new LinkedHashMap<>(); // yalnizca arayuz parcacigi
    final String id, name;
    private volatile boolean open = true, visible;
    private volatile DatagramSocket udp; private volatile ServerSocket tcp;
    private WifiManager.MulticastLock lock;

    Link(Context c, SharedPreferences p, Host h) {
        context = c.getApplicationContext(); prefs = p; host = h;
        String i = p.getString("cihazNo", "");
        if (i.isEmpty()) { StringBuilder b = new StringBuilder(); for (byte x : Secure.random(8)) b.append(String.format("%02x", x)); i = b.toString(); p.edit().putString("cihazNo", i).apply(); }
        id = i;
        String hw = Build.HARDWARE.toLowerCase(java.util.Locale.US);
        name = clean(hw.startsWith("rk") ? "Araç ekranı" : Build.MODEL.toLowerCase(java.util.Locale.US).startsWith(Build.MANUFACTURER.toLowerCase(java.util.Locale.US)) ? Build.MODEL : Build.MANUFACTURER + " " + Build.MODEL);
        new Thread(this::listen, "bul").start();
        new Thread(this::serve, "komut").start();
        new Thread(this::beacon, "duyur").start();
    }
    private static String clean(String s) { s = s.replaceAll("[\\p{Cntrl}|]", " ").trim(); return s.length() > 40 ? s.substring(0, 40) : s; }
    void close() { open = false; visible(false); if (udp != null) udp.close(); try { if (tcp != null) tcp.close(); } catch (IOException ignored) { } out.shutdownNow(); }
    /** Uygulama ekrandayken cihaz aranir; arka planda yalnizca yanit verilir. */
    void visible(boolean on) {
        visible = on;
        try {
            if (lock == null) { lock = ((WifiManager) context.getSystemService(Context.WIFI_SERVICE)).createMulticastLock("carHarita"); lock.setReferenceCounted(false); }
            if (on) lock.acquire(); else lock.release();
        } catch (Exception ignored) { }
    }

    // ---- eslesmis cihazlar ----
    /** Bu cihaz arac ekrani mi? Kendi bulur; yanlissa Cihazlar panelinden degistirilir. Yoneten hep telefondur. */
    boolean car() { return prefs.getBoolean("arac", Build.HARDWARE.toLowerCase(java.util.Locale.US).startsWith("rk")); }
    /** "Baglan"a hangi cihazda basildigi onemsiz: telefon, eslestigi ilk cihazi yonetir. */
    void adopt() { if (car() || !target().isEmpty()) return; for (Peer p : peers.values()) if (fresh(p) && paired(p.id)) { setTarget(p); return; } }
    private String key(String peer) { return prefs.getString("es_" + peer, ""); }
    boolean paired(String peer) { return !key(peer).isEmpty(); }
    /** Bu cihazin yonettigi arac */
    String target() { if (car()) return ""; String t = prefs.getString("hedefCihaz", ""); return t.isEmpty() || !paired(t) ? "" : t; }
    String targetName() { return prefs.getString("hedefCihazAdi", "Araç"); }
    Peer targetPeer() { Peer p = peers.get(target()); return p != null && fresh(p) ? p : null; }
    void setTarget(Peer p) { prefs.edit().putString("hedefCihaz", p.id).putString("hedefCihazAdi", p.name).apply(); }
    void forget(String peer) { SharedPreferences.Editor e = prefs.edit().remove("es_" + peer); if (peer.equals(prefs.getString("hedefCihaz", ""))) e.remove("hedefCihaz"); e.apply(); }
    static boolean fresh(Peer p) { return SystemClock.elapsedRealtime() - p.seen < 12000; }
    private void save(String peer, byte[] secret) { prefs.edit().putString("es_" + peer, android.util.Base64.encodeToString(secret, android.util.Base64.NO_WRAP)).apply(); }
    private byte[] secret(String peer) { return android.util.Base64.decode(key(peer), android.util.Base64.NO_WRAP); }

    // ---- bulma ----
    private void send(char kind, InetAddress to, int port) {
        try { byte[] b = (MAGIC + "|" + kind + "|" + id + "|" + name).getBytes("UTF-8"); udp.send(new DatagramPacket(b, b.length, to, port)); } catch (Exception ignored) { }
    }
    private void beacon() {
        while (open) {
            if (visible && udp != null) {
                Set<InetAddress> to = new LinkedHashSet<>();
                try {
                    for (NetworkInterface n : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                        if (!n.isUp() || n.isLoopback()) continue;
                        for (InterfaceAddress a : n.getInterfaceAddresses()) if (a.getBroadcast() != null) to.add(a.getBroadcast());
                    }
                    // Hotspot'a bagliyken telefon agin kapisidir; yayin engellense de dogrudan ulasilir.
                    int g = ((WifiManager) context.getSystemService(Context.WIFI_SERVICE)).getDhcpInfo().gateway;
                    if (g != 0) to.add(InetAddress.getByAddress(new byte[] { (byte) g, (byte) (g >> 8), (byte) (g >> 16), (byte) (g >> 24) }));
                    // Hotspot'a cihazdan baglananlar
                    to.add(InetAddress.getByName("255.255.255.255"));
                } catch (Exception ignored) { }
                for (InetAddress a : to) send('q', a, PORT);
                ui.post(host::peersChanged);
            }
            SystemClock.sleep(3000);
        }
    }
    private void listen() {
        while (open) {
            try (DatagramSocket s = new DatagramSocket(null)) {
                s.setReuseAddress(true); s.setBroadcast(true); s.bind(new InetSocketAddress(PORT));
                udp = s;
                byte[] b = new byte[512];
                while (open) {
                    DatagramPacket p = new DatagramPacket(b, b.length);
                    s.receive(p);
                    String[] m = new String(b, 0, p.getLength(), "UTF-8").split("\\|", 4);
                    if (m.length != 4 || !m[0].equals(MAGIC) || !m[2].matches("[0-9a-f]{16}") || m[2].equals(id) || !(p.getAddress() instanceof Inet4Address)) continue;
                    if (m[1].equals("q")) send('r', p.getAddress(), p.getPort());
                    final InetAddress at = p.getAddress();
                    ui.post(() -> {
                        Peer x = peers.get(m[2]);
                        if (x == null) { if (peers.size() > 20) return; peers.put(m[2], x = new Peer(m[2])); }
                        boolean news = x.name == null || !fresh(x);
                        x.name = clean(m[3]); x.at = at; x.seen = SystemClock.elapsedRealtime();
                        if (news) host.peersChanged();
                    });
                }
            } catch (Exception e) { if (open) SystemClock.sleep(3000); }
        }
    }

    // ---- gelen baglantilar ----
    private void serve() {
        while (open) {
            try (ServerSocket s = new ServerSocket()) {
                s.setReuseAddress(true); s.bind(new InetSocketAddress(PORT), 4);
                tcp = s;
                while (open) {
                    final Socket c = s.accept();
                    if (clients.incrementAndGet() > 6) { clients.decrementAndGet(); c.close(); continue; }
                    out.execute(() -> { try { client(c); } catch (Exception ignored) { } finally { clients.decrementAndGet(); try { c.close(); } catch (IOException ignored) { } } });
                }
            } catch (Exception e) { if (open) SystemClock.sleep(3000); }
        }
    }
    private void client(Socket c) throws Exception {
        c.setSoTimeout(8000);
        DataInputStream in = new DataInputStream(c.getInputStream());
        DataOutputStream o = new DataOutputStream(new BufferedOutputStream(c.getOutputStream()));
        String[] h = new String(Secure.get(in), "UTF-8").split("\\|", 3);
        if (h.length != 3 || !h[1].matches("[0-9a-f]{16}")) return;
        final String from = h[1];
        if (h[0].equals("ESLES")) {
            if (!asking.compareAndSet(false, true)) return;
            try {
                final Secure s = Secure.answer(in, o);
                final CountDownLatch wait = new CountDownLatch(1);
                final AtomicBoolean ok = new AtomicBoolean();
                ui.post(() -> host.askPair(clean(h[2]), s.code, y -> { ok.set(y); wait.countDown(); }));
                boolean answered = wait.await(60, TimeUnit.SECONDS);
                if (!answered) ui.post(host::cancelPair);
                if (ok.get()) save(from, s.secret);
                Secure.put(o, Secure.mac(s.secret, (ok.get() ? "evet" : "hayir").getBytes()));
            } finally { asking.set(false); }
            return;
        }
        if (!h[0].equals("KOMUT")) return;
        byte[] nonce = Secure.random(16);
        if (!paired(from)) { Secure.put(o, new byte[0]); return; }
        Secure.put(o, nonce);
        byte[] k = secret(from);
        final JSONObject q = new JSONObject(Secure.open(k, Secure.context(nonce, 'q'), Secure.get(in)));
        FutureTask<JSONObject> t = new FutureTask<>(() -> host.command(from, q));
        ui.post(t);
        Secure.put(o, Secure.seal(k, Secure.context(nonce, 'r'), t.get(5, TimeUnit.SECONDS).toString()));
    }

    // ---- giden ----
    private Socket connect(InetAddress at) throws IOException { Socket s = new Socket(); s.connect(new InetSocketAddress(at, PORT), 4000); s.setSoTimeout(8000); return s; }
    void pair(final Peer p, final Code code, final Done done) {
        final InetAddress at = p.at;
        out.execute(() -> {
            String error = "Bağlanılamadı";
            try (Socket s = connect(at)) {
                DataInputStream in = new DataInputStream(s.getInputStream());
                DataOutputStream o = new DataOutputStream(new BufferedOutputStream(s.getOutputStream()));
                Secure.put(o, ("ESLES|" + id + "|" + name).getBytes("UTF-8"));
                final Secure k = Secure.ask(in, o);
                ui.post(() -> code.show(k.code));
                s.setSoTimeout(65000);
                byte[] r = Secure.get(in);
                if (java.security.MessageDigest.isEqual(r, Secure.mac(k.secret, "evet".getBytes()))) { save(p.id, k.secret); error = null; } else error = "Diğer cihaz izin vermedi";
            } catch (Exception ignored) { }
            final String e = error;
            ui.post(() -> { if (e == null) setTarget(p); done.result(null, e); });
        });
    }
    /** Eslesmis araca komut */
    void command(final Peer p, final JSONObject q, final Done done) {
        final InetAddress at = p.at;
        final byte[] k = secret(p.id);
        out.execute(() -> {
            JSONObject r = null; String error = "Araca ulaşılamadı";
            try (Socket s = connect(at)) {
                DataInputStream in = new DataInputStream(s.getInputStream());
                DataOutputStream o = new DataOutputStream(new BufferedOutputStream(s.getOutputStream()));
                Secure.put(o, ("KOMUT|" + id + "|" + name).getBytes("UTF-8"));
                byte[] nonce = Secure.get(in);
                if (nonce.length == 0) error = "Eşleşme kaldırılmış, yeniden bağlanın";
                else { Secure.put(o, Secure.seal(k, Secure.context(nonce, 'q'), q.toString())); r = new JSONObject(Secure.open(k, Secure.context(nonce, 'r'), Secure.get(in))); error = r.has("hata") ? r.getString("hata") : null; }
            } catch (Exception ignored) { }
            final JSONObject x = r; final String e = error;
            ui.post(() -> done.result(x, e));
        });
    }
}
