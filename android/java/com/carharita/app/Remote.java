package com.carharita.app;

import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Typeface;
import android.os.Handler;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.HashSet;
import java.util.Set;
import org.json.JSONObject;

/** Telefondan arac yonetimi: cihaz listesi, kumanda ve gelen konumlar. */
@SuppressWarnings("deprecation")
final class Remote implements Link.Host {
    interface Host { void notice(String text, String button, Runnable action); void hideNotice(); boolean offering(); String mapStatus(); boolean mapOld(); void mapAction(); void front(); void pad(boolean top, int by); }
    private static final String DEVICES = "\ue1b1", CAR = "\ue531", PHONE = "\ue32c";

    private final Activity a; private final Ui ui; private final Trip trip; private final SharedPreferences prefs; private final Host host;
    private final Handler handler = new Handler();
    final Link link;
    final TextView button;
    private final ScrollView scroll; private final FrameLayout shade; private final LinearLayout card;
    private final Set<String> offered = new HashSet<>();
    private Link.Answer answer;
    private String pairing = "", code = "", askName = "", note = "";
    private JSONObject car; private boolean busy, sending;

    Remote(Activity a, Ui ui, Trip trip, FrameLayout root, SharedPreferences prefs, Host host) {
        this.a = a; this.ui = ui; this.trip = trip; this.prefs = prefs; this.host = host;
        button = ui.icon(a, DEVICES, "Cihazlar");
        button.setOnClickListener(v -> { note = ""; open(); });
        root.addView(button);
        shade = new FrameLayout(a);
        shade.setBackgroundColor(0x66000000);
        shade.setVisibility(View.GONE);
        shade.setOnClickListener(v -> close());
        ScrollView scroll = new ScrollView(a);
        card = new LinearLayout(a);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(ui.dp(22), ui.dp(18), ui.dp(22), ui.dp(22));
        card.setClickable(true);
        scroll.addView(card);
        shade.addView(scroll, new FrameLayout.LayoutParams(ui.dp(360), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        this.scroll = scroll;
        link = new Link(a, prefs, this);
        layout();
    }
    /** Pencerenin en ustunde durmali; diger gorunumlerden sonra eklenir. */
    void attach(FrameLayout root) { root.addView(shade, new FrameLayout.LayoutParams(-1, -1)); }
    void layout() {
        boolean wide = ui.wide();
        FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(ui.dp(64), ui.dp(64), Gravity.TOP | Gravity.RIGHT);
        p.setMargins(0, ui.dp(wide ? 12 : 152), ui.dp(wide ? 82 : 12), 0);
        button.setLayoutParams(p);
        FrameLayout.LayoutParams c = new FrameLayout.LayoutParams(Math.min(ui.dp(380), ui.width - ui.dp(20)), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        c.setMargins(0, ui.dp(8), 0, ui.dp(8));
        scroll.setLayoutParams(c);
    }
    void paint() { button.setBackgroundDrawable(ui.button(ui.card(), ui.pressed(), 32)); button.setTextColor(link.targetPeer() != null ? Ui.GREEN : ui.text()); if (showing()) render(); }
    void shown(Trip.State s) { button.setVisibility(s == Trip.State.IDLE ? View.VISIBLE : View.GONE); }
    private boolean showing() { return shade.getVisibility() == View.VISIBLE; }
    boolean back() { if (!showing()) return false; close(); return true; }
    private void open() { shade.setVisibility(View.VISIBLE); render(); poll(); }
    private void close() {
        if (answer != null) { answer.set(false); answer = null; }
        pairing = "";
        shade.setVisibility(View.GONE);
        paint();
    }

    // ---- arayuz ----
    private TextView text(String s, float size, Typeface f, int color, int top) {
        TextView t = ui.label(a, size, f); t.setText(s); t.setTextColor(color); t.setGravity(Gravity.LEFT); t.setLineSpacing(0, 1.15f);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, -2); p.topMargin = ui.dp(top); card.addView(t, p);
        return t;
    }
    private TextView button(String s, int color, int down, Runnable r) {
        TextView t = ui.label(a, 17, ui.medium); t.setText(s); t.setTextColor(0xFFFFFFFF); t.setClickable(true);
        t.setBackgroundDrawable(ui.button(color, down, 26)); t.setOnClickListener(v -> r.run());
        return t;
    }
    private void buttons(int top, TextView... l) {
        LinearLayout r = new LinearLayout(a);
        for (TextView t : l) r.addView(t, new LinearLayout.LayoutParams(0, ui.dp(58), 1));
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, -2); p.topMargin = ui.dp(top); card.addView(r, p);
    }
    private void render() {
        card.removeAllViews();
        card.setBackgroundDrawable(ui.round(ui.card() | 0xFF000000, 28));
        if (answer != null) { // bu cihaza baglanilmak isteniyor
            text(askName + " bağlanmak istiyor", 21, ui.bold, ui.text(), 4);
            text("Bu cihaza hedef gönderebilecek ve navigasyonu yönetebilecek. İki ekrandaki kod aynıysa izin verin.", 15, ui.medium, ui.muted(), 10);
            bigCode();
            buttons(16, button("Reddet", Ui.RED, 0xFFB03028, this::close), button("İzin ver", Ui.BLUE, 0xFF1558B0, () -> { Link.Answer x = answer; answer = null; x.set(true); close(); toast(askName + " bağlandı"); }));
            return;
        }
        if (!pairing.isEmpty()) {
            text(pairing, 21, ui.bold, ui.text(), 4);
            text(code.isEmpty() ? "Bağlanılıyor…" : "Diğer ekranda aynı kod görünüyorsa oradan izin verin.", 15, ui.medium, ui.muted(), 10);
            if (!code.isEmpty()) bigCode();
            return;
        }
        text("Cihazlar", 22, ui.bold, ui.text(), 2);
        if (!note.isEmpty()) text(note, 15, ui.medium, Ui.RED, 8);
        Link.Peer t = link.targetPeer();
        if (!link.target().isEmpty()) { controls(t); }
        int n = 0;
        for (final Link.Peer p : link.peers.values()) {
            if (!Link.fresh(p) || p.id.equals(link.target())) continue;
            n++;
            final boolean mine = link.car() && link.paired(p.id);
            LinearLayout r = new LinearLayout(a); r.setGravity(Gravity.CENTER_VERTICAL); r.setPadding(ui.dp(6), ui.dp(8), ui.dp(6), ui.dp(8));
            TextView i = ui.icon(a, p.name.startsWith("Araç") ? CAR : PHONE, ""); i.setClickable(false); i.setTextColor(Ui.BLUE);
            TextView w = ui.label(a, 18, ui.medium); w.setText(p.name); w.setTextColor(ui.text()); w.setGravity(Gravity.LEFT); w.setSingleLine(true); w.setEllipsize(TextUtils.TruncateAt.END);
            TextView c = ui.label(a, 15, ui.medium); c.setText(mine ? "Bağlı" : "Bağlan"); c.setTextColor(mine ? Ui.GREEN : Ui.BLUE);
            r.addView(i, new LinearLayout.LayoutParams(ui.dp(40), ui.dp(44))); r.addView(w, new LinearLayout.LayoutParams(0, -2, 1)); r.addView(c);
            if (!mine) r.setOnClickListener(v -> connect(p));
            LinearLayout.LayoutParams q = new LinearLayout.LayoutParams(-1, -2); q.topMargin = ui.dp(8); card.addView(r, q);
        }
        if (n == 0 && link.target().isEmpty()) text("Cihaz aranıyor…\n\nDiğer cihazda da carHarita açık olsun ve ikisi aynı ağda bulunsun. Telefonun internetini araca paylaşmanız yeterli.", 16, ui.medium, ui.muted(), 12);
        TextView m = text("Harita: " + host.mapStatus() + "  ·  " + (host.mapOld() ? "İndir" : "Denetle"), 14, ui.medium, host.mapOld() ? Ui.BLUE : ui.muted(), 14);
        m.setPadding(0, ui.dp(8), 0, ui.dp(8));
        m.setOnClickListener(v -> { boolean old = host.mapOld(); host.mapAction(); if (old) close(); else render(); });
        TextView role = text("Bu cihaz: " + (link.car() ? "Araç ekranı" : "Telefon (yöneten)") + "  ·  Değiştir", 14, ui.medium, ui.muted(), 2);
        role.setPadding(0, ui.dp(8), 0, ui.dp(8));
        if (link.car()) {
            text("Ekran boşluğu: harita aracın menülerinin altında kalıyorsa artırın", 14, ui.medium, ui.muted(), 10);
            buttons(8, pad("Üst −", true, -8), pad("Üst +", true, 8), pad("Alt −", false, -8), pad("Alt +", false, 8));
        }
        role.setOnClickListener(v -> { prefs.edit().putBoolean("arac", !link.car()).apply(); car = null; link.adopt(); host.pad(true, 0); render(); });
    }
    private TextView pad(String s, boolean top, int by) { TextView t = button(s, 0xFF5F6B7A, 0xFF48525E, () -> host.pad(top, by)); t.setTextSize(15); return t; }
    private void bigCode() {
        TextView t = text(code.substring(0, 3) + " " + code.substring(3), 40, ui.bold, Ui.BLUE, 18);
        t.setGravity(Gravity.CENTER);
    }
    private void controls(final Link.Peer p) {
        text(link.targetName(), 18, ui.bold, p != null ? Ui.GREEN : ui.muted(), 12);
        if (p == null) text("Şu an görünmüyor. Araçta uygulama açık ve aynı ağda olmalı.", 15, ui.medium, ui.muted(), 4);
        else {
            String s = car == null ? "Bağlı" : car.optString("durum");
            text(s, 16, ui.medium, ui.text(), 4);
            String st = car == null ? "" : car.optString("ekran");
            boolean mute = car != null && car.optBoolean("sessiz");
            TextView sound = button(mute ? "Sesi aç" : "Sesi kapat", 0xFF5F6B7A, 0xFF48525E, () -> order("ses", !mute));
            if (st.equals("ROUTE")) buttons(12, button("Başlat", Ui.BLUE, 0xFF1558B0, () -> order("basla", null)), button("Vazgeç", 0xFF5F6B7A, 0xFF48525E, () -> order("bitir", null)));
            else if (st.equals("NAV")) buttons(12, sound, button("Bitir", Ui.RED, 0xFFB03028, () -> order("bitir", null)));
            else { buttons(12, sound); text("Hedef göndermek için bu telefonda bir yer arayın ya da WhatsApp'taki konumu carHarita ile açın.", 14, ui.medium, ui.muted(), 8); }
        }
        TextView f = text("Eşleşmeyi kaldır", 15, ui.medium, Ui.RED, 14);
        f.setPadding(0, ui.dp(8), 0, ui.dp(8));
        f.setOnClickListener(v -> { link.forget(link.target()); prefs.edit().remove("bekleyen").apply(); car = null; paint(); });
    }
    private void toast(String s) { Toast.makeText(a, s, Toast.LENGTH_LONG).show(); }
    private void connect(final Link.Peer p) {
        if (link.paired(p.id)) { link.setTarget(p); car = null; note = ""; open(); flush(); return; }
        pairing = p.name; code = ""; note = "";
        shade.setVisibility(View.VISIBLE); render();
        link.pair(p, c -> { code = c; if (showing()) render(); }, (r, e) -> {
            if (pairing.isEmpty()) return;
            pairing = ""; note = e == null ? "" : e;
            render(); paint();
            if (e == null) { toast(p.name + " bağlandı"); poll(); flush(); }
        });
    }

    // ---- telefon tarafi ----
    private void order(String op, Object value) { try { run(new JSONObject().put("is", op).put("deger", value)); } catch (Exception ignored) { } }
    private void run(JSONObject q) {
        Link.Peer p = link.targetPeer();
        if (p == null) { note = "Araç görünmüyor"; render(); return; }
        link.command(p, q, (r, e) -> { if (r != null) car = r; note = e == null ? "" : e; if (showing()) render(); });
    }
    private final Runnable again = this::poll;
    /** Panel acikken aracin durumunu izler. */
    private void poll() {
        handler.removeCallbacks(again);
        if (!showing()) return;
        Link.Peer p = link.targetPeer();
        if (p != null && !busy) {
            busy = true;
            try { link.command(p, new JSONObject().put("is", "durum"), (r, e) -> { busy = false; boolean change = car == null || r != null && !r.toString().equals(car.toString()); if (r != null) car = r; if (e != null && e.startsWith("Eşleşme")) note = e; if (showing() && change && answer == null && pairing.isEmpty()) render(); }); } catch (Exception e) { busy = false; }
        }
        handler.postDelayed(again, 2000);
    }
    boolean hasCar() { return !link.target().isEmpty(); }
    /** Hedefi araca yollar; arac gorunmuyorsa gorununce yollanir. */
    void send(Trip.Place p, boolean start) {
        prefs.edit().putString("bekleyen", p.line()).putBoolean("bekleyenBasla", start).putBoolean("bekleyenKacin", trip.avoids()).putLong("bekleyenZaman", System.currentTimeMillis()).apply();
        if (link.targetPeer() == null) toast(link.targetName() + " görünmüyor, bağlanınca gönderilecek");
        flush();
    }
    /** Telefonda navigasyon bitti: aracta da bitir. */
    void ended() { prefs.edit().remove("bekleyen").apply(); if (link.targetPeer() != null) order("bitir", null); }
    private void flush() {
        final String line = prefs.getString("bekleyen", "");
        final Link.Peer p = link.targetPeer();
        if (line.isEmpty() || p == null || sending) return;
        long age = System.currentTimeMillis() - prefs.getLong("bekleyenZaman", 0);
        if (age < 0 || age > 12 * 3600_000L) { prefs.edit().remove("bekleyen").apply(); return; }
        sending = true;
        final boolean start = prefs.getBoolean("bekleyenBasla", false);
        try {
            link.command(p, new JSONObject().put("is", "hedef").put("yer", line).put("basla", start).put("kacin", prefs.getBoolean("bekleyenKacin", false)), (r, e) -> {
                sending = false;
                if (r != null) car = r;
                if (e != null && r == null) { if (e.startsWith("Eşleşme")) { prefs.edit().remove("bekleyen").apply(); toast(e); } return; } // ulasilamadi: sonraki gorusmede yine dene
                if (line.equals(prefs.getString("bekleyen", "")) && start == prefs.getBoolean("bekleyenBasla", false)) prefs.edit().remove("bekleyen").apply(); else flush();
                if (e == null && start) trip.hush(); // yalnizca arac konussun
                toast(e != null ? e : start ? "Navigasyon araçta başladı" : "Konum araçta açıldı");
            });
        } catch (Exception e) { sending = false; }
    }

    /** WhatsApp, Google Haritalar vb. uzerinden gelen konum */
    void incoming(Intent i) {
        if (i == null || i.getAction() == null) return;
        String s = Intent.ACTION_VIEW.equals(i.getAction()) ? i.getDataString() : Intent.ACTION_SEND.equals(i.getAction()) ? i.getStringExtra(Intent.EXTRA_TEXT) : null;
        if (s == null) return;
        i.setAction(Intent.ACTION_MAIN); // ekran donunce yeniden islenmesin
        close();
        use(Geo.parse(s), "");
    }
    private void use(final Geo g, String title) {
        if (g.shortLink != null) {
            toast("Bağlantı açılıyor…");
            final String t = g.text;
            new Thread(() -> { final String u = expand(g.shortLink); handler.post(() -> { if (u == null) toast("Bağlantı açılamadı, internet gerekli"); else { Geo x = Geo.parse(u); if (x.shortLink != null) x = new Geo(); use(x, t); } }); }).start();
            return;
        }
        String name = !g.text.isEmpty() ? g.text : title;
        if (!g.point) { if (name.isEmpty()) toast("Bu paylaşımda konum bulunamadı"); else trip.lookup(name); return; }
        Trip.Place p = new Trip.Place(name.isEmpty() ? "Paylaşılan konum" : name, String.format(java.util.Locale.US, "%.5f, %.5f", g.lat, g.lon), Trip.POINT, g.lat, g.lon, 0);
        trip.go(p);
    }
    /** Kisa baglantinin hedefini bulur; sayfa indirilmez. */
    private static String expand(String u) {
        try {
            for (int i = 0; i < 6; i++) {
                HttpURLConnection c = (HttpURLConnection) new URL(u).openConnection();
                c.setInstanceFollowRedirects(false); c.setConnectTimeout(8000); c.setReadTimeout(8000);
                int s = c.getResponseCode(); String l = c.getHeaderField("Location"); c.disconnect();
                if (s < 300 || s > 399 || l == null) return i == 0 ? null : u;
                u = new URL(new URL(u), l).toString();
                if (!u.startsWith("https://")) return u;
                Geo g = Geo.parse(u);
                if (g.point) return u;
            }
            return u;
        } catch (Exception e) { return null; }
    }

    // ---- Link.Host ----
    @Override public void peersChanged() {
        link.adopt();
        flush();
        if (showing()) { if (answer == null && pairing.isEmpty()) render(); return; }
        paint();
        // Ilk kez gorulen cihazi bir kez oner.
        if (hasCar() || trip.state != Trip.State.IDLE || host.offering()) return;
        for (final Link.Peer p : link.peers.values()) if (Link.fresh(p) && !link.paired(p.id) && offered.add(p.id)) { host.notice(p.name + " bulundu", "Bağlan", () -> { host.hideNotice(); connect(p); }); return; }
    }
    @Override public void askPair(String name, String c, Link.Answer x) { host.hideNotice(); pairing = ""; askName = name; code = c; answer = x; shade.setVisibility(View.VISIBLE); render(); }
    @Override public void cancelPair() { answer = null; close(); }
    @Override public JSONObject command(String from, JSONObject q) throws Exception {
        String op = q.getString("is"), error = null;
        if (op.equals("hedef")) {
            final Trip.Place p = Trip.Place.parse(q.getString("yer"));
            final boolean start = q.optBoolean("basla");
            if (p == null) error = "Konum anlaşılamadı";
            else if (!trip.isReady()) error = "Araçta harita henüz yüklü değil";
            else if (start) { host.front(); host.hideNotice(); close(); trip.drive(p, q.optBoolean("kacin")); }
            else if (trip.state == Trip.State.NAV) { host.notice("Telefondan: " + p.name, "Git", () -> { host.hideNotice(); trip.go(p); }); }
            else { host.front(); close(); trip.go(p); }
        } else if (op.equals("basla")) { if (!trip.begin()) error = "Rota henüz hazır değil"; }
        else if (op.equals("bitir")) { if (trip.state != Trip.State.IDLE) trip.home(); }
        else if (op.equals("ses")) trip.mute(!q.getBoolean("deger"));
        JSONObject r = new JSONObject().put("ekran", trip.state.name()).put("durum", trip.describe()).put("sessiz", trip.voice.muted);
        return error == null ? r : r.put("hata", error);
    }
}
