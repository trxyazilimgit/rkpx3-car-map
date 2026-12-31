package com.carharita.app;

import android.Manifest;
import android.app.Activity;
import android.app.ActivityManager;
import android.app.AlertDialog;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.location.GpsSatellite;
import android.location.GpsStatus;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.SystemClock;
import android.util.DisplayMetrics;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;
import java.io.File;

@SuppressWarnings("deprecation")
public class MainActivity extends Activity implements LocationListener, GpsStatus.Listener, Updater.Listener, Trip.Host, Remote.Host {
    private static boolean mapOpen; // Rust tarafi etkinlikten uzun yasar
    private final Handler handler = new Handler();
    private Ui ui;
    private MapView map;
    private LocationManager lm;
    private SharedPreferences prefs;
    private Object gnss;
    private int satUsed, satSeen, follow;
    private long lastFix;
    private boolean permissionAsked;
    private static String mapPath = "";
    private Trip trip;
    private Heading heading;
    private boolean paused, noticeOn;
    /** Bekleyen guncelleme bandi; baska bildirim araya girerse sonra yeniden gosterilir */
    private Runnable offer;
    private FrameLayout root;
    private Remote remote;
    private boolean stale, fetched, wantApp, bannerOn;
    private Location anchor;
    private float course = -1;
    private int beat;
    private Updater updater;
    private Updater.Info mapInfo, appInfo;
    private String downloadError;
    private long lastCheck;
    private ProgressBar bar;
    private LinearLayout banner;
    private TextView again, bannerText, bannerButton, bannerClose;

    private Ui.Compass compass;
    private LinearLayout speedCard, zoomCard, missing;
    private View zoomLine;
    private TextView speed, unit, chip, nightButton, plus, minus, locate, credit, missingTitle, missingText;

    /** Cok buyuk yazi ayari dugmeleri tasirmasin. */
    @Override protected void attachBaseContext(Context c) {
        super.attachBaseContext(c);
        float f = c.getResources().getConfiguration().fontScale;
        if (f > 1.15f) { android.content.res.Configuration o = new android.content.res.Configuration(); o.fontScale = 1.15f; applyOverrideConfiguration(o); }
    }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        // Telefonda dondurme kilidi acik olsa da ekran doner; arac ekranina karisilmaz.
        if (!Build.HARDWARE.toLowerCase(java.util.Locale.US).startsWith("rk") && getPackageManager().hasSystemFeature(PackageManager.FEATURE_TELEPHONY))
            setRequestedOrientation(android.content.pm.ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        prefs = getSharedPreferences("ayar", MODE_PRIVATE);
        lm = (LocationManager) getSystemService(Context.LOCATION_SERVICE);
        ui = new Ui(this);
        ui.night = prefs.getBoolean("gece", false);
        map = new MapView(this);
        updater = new Updater(this, prefs, this);
        heading = new Heading(this, d -> map.run(() -> Native.heading(d)));
        build();
        bars();
        paint();
        setFollow(prefs.getInt("takip", 1));
        if (Build.VERSION.SDK_INT >= 23 && !allowed() && !permissionAsked) {
            permissionAsked = true;
            requestPermissions(new String[] { Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION }, 1);
        }
    }

    // ---- arayuz ----
    private FrameLayout.LayoutParams at(int w, int h, int gravity, int l, int t, int r, int bt) {
        FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(w, h, gravity);
        p.setMargins(ui.dp(l), ui.dp(t), ui.dp(r), ui.dp(bt));
        return p;
    }

    private void build() {
        final int wrap = ViewGroup.LayoutParams.WRAP_CONTENT, big = ui.dp(64);
        root = new FrameLayout(this);
        root.setBackgroundColor(0xFF000000);
        root.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> { if (r - l != or - ol || b - t != ob - ot) handler.post(this::fitArea); });
        root.addView(map);

        // Sag ust: pusula + gece modu
        compass = new Ui.Compass(this);
        compass.setOnClickListener(v -> { map.run(Native::northUp); syncLater(); });
        nightButton = ui.icon(this, Ui.MOON, "Gece modu");
        nightButton.setOnClickListener(v -> { ui.night = !ui.night; prefs.edit().putBoolean("gece", ui.night).apply(); paint(); });
        root.addView(compass, at(big, big, Gravity.TOP | Gravity.RIGHT, 0, 12, 12, 0));
        root.addView(nightButton, at(big, big, Gravity.TOP | Gravity.RIGHT, 0, 82, 12, 0));

        // Sag alt: yakinlastir / uzaklastir / konum
        zoomCard = new LinearLayout(this);
        zoomCard.setOrientation(LinearLayout.VERTICAL);
        plus = ui.icon(this, Ui.ADD, "Yakınlaştır");
        minus = ui.icon(this, Ui.REMOVE, "Uzaklaştır");
        zoomLine = new View(this);
        plus.setOnClickListener(v -> zoom(1));
        minus.setOnClickListener(v -> zoom(-1));
        zoomCard.addView(plus, new LinearLayout.LayoutParams(big, ui.dp(58)));
        LinearLayout.LayoutParams line = new LinearLayout.LayoutParams(ui.dp(32), Math.max(1, ui.dp(1)));
        line.gravity = Gravity.CENTER_HORIZONTAL;
        zoomCard.addView(zoomLine, line);
        zoomCard.addView(minus, new LinearLayout.LayoutParams(big, ui.dp(58)));
        root.addView(zoomCard, at(wrap, wrap, Gravity.BOTTOM | Gravity.RIGHT, 0, 0, 12, 92));
        locate = ui.icon(this, Ui.LOCATE, "Konumum");
        locate.setTextSize(31);
        locate.setOnClickListener(v -> setFollow(follow == 1 ? 2 : 1));
        root.addView(locate, at(ui.dp(72), ui.dp(72), Gravity.BOTTOM | Gravity.RIGHT, 0, 0, 8, 12));

        // Sol alt: hiz
        speedCard = new LinearLayout(this);
        speedCard.setOrientation(LinearLayout.VERTICAL);
        speedCard.setGravity(Gravity.CENTER);
        speed = ui.label(this, 40, ui.bold);
        speed.setText("–");
        unit = ui.label(this, 13, ui.medium);
        unit.setText("km/s");
        speedCard.addView(speed);
        speedCard.addView(unit);
        speedCard.setOnLongClickListener(v -> { report(); return true; });
        root.addView(speedCard, at(ui.dp(104), ui.dp(96), Gravity.BOTTOM | Gravity.LEFT, 12, 0, 0, 12));

        // Ust orta: GPS durumu (konum gelince kaybolur)
        chip = ui.label(this, 16, ui.medium);
        chip.setPadding(ui.dp(22), ui.dp(12), ui.dp(22), ui.dp(14));
        root.addView(chip, at(wrap, wrap, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL, 126, 0, 92, 30));

        credit = ui.label(this, 10, ui.medium);
        credit.setText("© OpenStreetMap katkıcıları");
        root.addView(credit, at(wrap, wrap, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL, 0, 0, 0, 7));
        // Kaynak acilista gosterilir, sonra haritayi mesgul etmez; Cihaz bilgisi'nde hep durur.
        credit.animate().alpha(0).setStartDelay(5000).setDuration(600);

        trip = new Trip(this, ui, map, root, prefs, this);
        remote = new Remote(this, ui, trip, root, prefs, this);
        map.onHold = (x, y) -> { if (!mapOpen) return; String[] p = Native.pick(x, y).split(";"); trip.point(Double.parseDouble(p[0]), Double.parseDouble(p[1])); };

        // Harita dosyasi yoksa
        missing = new LinearLayout(this);
        missing.setOrientation(LinearLayout.VERTICAL);
        missing.setGravity(Gravity.CENTER);
        missing.setPadding(ui.dp(32), ui.dp(26), ui.dp(32), ui.dp(28));
        TextView i = ui.icon(this, Ui.MAP, "");
        i.setClickable(false);
        i.setTextSize(48);
        i.setTextColor(Ui.BLUE);
        missingTitle = ui.label(this, 22, ui.bold);
        missingText = ui.label(this, 16, ui.medium);
        missingText.setLineSpacing(0, 1.25f);
        again = ui.label(this, 17, ui.medium);
        again.setText("Tekrar dene");
        again.setTextColor(0xFFFFFFFF);
        again.setBackgroundDrawable(ui.button(Ui.BLUE, 0xFF1558B0, 26));
        again.setOnClickListener(v -> {
            if (updater.busy) Native.cancel();
            else if (mapInfo != null) startMap();
            else { openMap(); checkUpdates(true); }
        });
        bar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        bar.setMax(1000);
        bar.setVisibility(View.GONE);
        missing.addView(i);
        for (TextView t : new TextView[] { missingTitle, missingText }) { LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(wrap, wrap); p.topMargin = ui.dp(10); missing.addView(t, p); }
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(ui.dp(190), ui.dp(58));
        LinearLayout.LayoutParams pb = new LinearLayout.LayoutParams(ui.dp(280), ui.dp(10));
        pb.topMargin = ui.dp(14);
        missing.addView(bar, pb);
        p.topMargin = ui.dp(18);
        missing.addView(again, p);
        missing.setVisibility(View.GONE);

        // Guncelleme seridi
        banner = new LinearLayout(this);
        banner.setGravity(Gravity.CENTER_VERTICAL);
        banner.setPadding(ui.dp(22), ui.dp(9), ui.dp(12), ui.dp(11));
        bannerText = ui.label(this, 16, ui.medium);
        bannerButton = ui.label(this, 16, ui.medium);
        bannerButton.setTextColor(0xFFFFFFFF);
        bannerButton.setBackgroundDrawable(ui.button(Ui.BLUE, 0xFF1558B0, 24));
        bannerButton.setClickable(true);
        bannerClose = ui.icon(this, "\ue5cd", "Sonra");
        bannerClose.setTextSize(22);
        bannerClose.setOnClickListener(v -> { if (updater.busy) Native.cancel(); if (!noticeOn) offer = null; closeBanner(); });
        LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(ui.dp(120), ui.dp(52));
        bp.leftMargin = ui.dp(16);
        banner.addView(bannerText);
        banner.addView(bannerButton, bp);
        banner.addView(bannerClose, new LinearLayout.LayoutParams(ui.dp(48), ui.dp(48)));
        banner.setVisibility(View.GONE);
        root.addView(banner, at(wrap, wrap, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL, 126, 0, 92, 24));
        root.addView(missing, at(wrap, wrap, Gravity.CENTER, 24, 24, 24, 24));
        placeCards();
        remote.attach(root);
        setContentView(root);
    }

    private boolean isCar() { return prefs.getBoolean("arac", Build.HARDWARE.toLowerCase(java.util.Locale.US).startsWith("rk")); }
    /** Arac ekraninda ust menu ve alt klima seridi hep durur: uygulama onlarin altina girmemeli. */
    private void fitArea() {
        int w = root.getWidth(), h = root.getHeight();
        // Arama klavyesi pencereyi kisaltir; duzen o sirada degismez.
        if (w == 0 || h == 0 || trip.state == Trip.State.SEARCH) return;
        int top = 0, bottom = 0;
        if (isCar()) {
            android.graphics.Point real = new android.graphics.Point();
            getWindowManager().getDefaultDisplay().getRealSize(real);
            int[] at = new int[2];
            root.getLocationOnScreen(at);
            // Pencere seritlerin altina giriyorsa sistemin serit yuksekligi, o da siradan degerdeyse (yalnizca bu
            // Tesla tipi dik ekranlarda) olculmus pay kullanilir. Sistem yeri kendisi ayirdiysa ek bosluk yok.
            boolean tesla = real.y > real.x && Build.HARDWARE.toLowerCase(java.util.Locale.US).startsWith("rk");
            top = missing(at[1], dimen("status_bar_height"), tesla ? real.y * 154 / 1024 : 0, real.y);
            bottom = missing(real.y - at[1] - h, dimen("navigation_bar_height"), tesla ? real.y * 138 / 1024 : 0, real.y);
            top = Math.max(0, Math.min(h / 3, top + prefs.getInt("payUst", 0)));
            bottom = Math.max(0, Math.min(h / 3, bottom + prefs.getInt("payAlt", 0)));
        }
        if (root.getPaddingTop() == top && root.getPaddingBottom() == bottom && ui.width == w && ui.height == h - top - bottom) return;
        root.setPadding(0, top, 0, bottom);
        ui.width = w; ui.height = h - top - bottom;
        trip.layout(); remote.layout(); placeCards();
    }
    private int dimen(String name) { int id = getResources().getIdentifier(name, "dimen", "android"); return id == 0 ? 0 : getResources().getDimensionPixelSize(id); }
    private static int missing(int given, int system, int measured, int screen) {
        if (given >= screen / 20) return 0;
        int need = system >= screen / 20 ? system : measured;
        return Math.max(0, need - given);
    }
    private void bars() {
        if (isCar()) { getWindow().clearFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN); map.setSystemUiVisibility(View.SYSTEM_UI_FLAG_VISIBLE); }
        else {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
            map.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }
    }
    @Override public void pad(boolean top, int by) { String k = top ? "payUst" : "payAlt"; prefs.edit().putInt(k, prefs.getInt(k, 0) + by).apply(); bars(); fitArea(); }
    /** Dikey suruste alt cubuk tam genislikte: digerleri ustune cikar. */
    private void placeCards() {
        int up = trip != null && trip.state == Trip.State.NAV && !ui.wide() ? Trip.LIFT : 0, wrap = ViewGroup.LayoutParams.WRAP_CONTENT;
        zoomCard.setLayoutParams(at(wrap, wrap, Gravity.BOTTOM | Gravity.RIGHT, 0, 0, 12, 92 + up));
        locate.setLayoutParams(at(ui.dp(72), ui.dp(72), Gravity.BOTTOM | Gravity.RIGHT, 0, 0, 8, 12 + up));
        speedCard.setLayoutParams(at(ui.dp(104), ui.dp(96), Gravity.BOTTOM | Gravity.LEFT, 12, 0, 0, 12 + up));
        placeBanner(up);
        showBanner();
    }
    private void showBanner() { banner.setVisibility(bannerOn && (trip.state == Trip.State.IDLE || trip.state == Trip.State.NAV && noticeOn) ? View.VISIBLE : View.GONE); }
    /** Dikey ekranda serit tek basina bir satir kaplar; yoksa dugmesi sigmaz. */
    private void placeBanner(int up) {
        boolean wide = ui.wide() && ui.width / ui.d > 640;
        LinearLayout.LayoutParams t = (LinearLayout.LayoutParams) bannerText.getLayoutParams();
        t.width = wide ? ViewGroup.LayoutParams.WRAP_CONTENT : 0; t.weight = wide ? 0 : 1;
        bannerText.setGravity(Gravity.LEFT | Gravity.CENTER_VERTICAL);
        int wrap = ViewGroup.LayoutParams.WRAP_CONTENT;
        banner.setLayoutParams(wide ? at(wrap, wrap, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL, 126, 0, 92, trip != null && trip.state == Trip.State.NAV ? 24 + Trip.LIFT : 24) : at(ViewGroup.LayoutParams.MATCH_PARENT, wrap, Gravity.BOTTOM, 10, 0, ui.wide() ? 88 : 10, 216 + up));
        missing.setLayoutParams(at(wrap, wrap, Gravity.CENTER, 24, 24, 24, wide ? 24 : 56));
    }

    private void paint() {
        final boolean night = ui.night;
        for (View v : new View[] { compass, nightButton }) v.setBackgroundDrawable(ui.button(ui.card(), ui.pressed(), 32));
        zoomCard.setBackgroundDrawable(ui.round(ui.card(), 32));
        zoomLine.setBackgroundColor(night ? 0x33FFFFFF : 0x1F000000);
        speedCard.setBackgroundDrawable(ui.round(ui.card(), 24));
        chip.setBackgroundDrawable(ui.round(ui.card(), 26));
        banner.setBackgroundDrawable(ui.round(ui.card(), 32));
        missing.setBackgroundDrawable(ui.round(ui.card(), 28));
        for (TextView t : new TextView[] { nightButton, plus, minus, speed, chip, missingTitle, bannerText, bannerClose }) t.setTextColor(ui.text());
        for (TextView t : new TextView[] { unit, credit, missingText }) t.setTextColor(ui.muted());
        nightButton.setText(night ? Ui.SUN : Ui.MOON);
        nightButton.setContentDescription(night ? "Gündüz modu" : "Gece modu");
        paintLocate();
        trip.paint();
        remote.paint();
        map.run(() -> Native.night(night));
    }

    private void paintLocate() {
        boolean on = follow != 0;
        locate.setBackgroundDrawable(on ? ui.button(Ui.BLUE, 0xFF1558B0, 36) : ui.button(ui.card(), ui.pressed(), 36));
        locate.setTextColor(on ? 0xFFFFFFFF : Ui.BLUE);
        locate.setText(follow == 2 ? Ui.DRIVE : Ui.LOCATE);
    }

    private void setFollow(final int mode) {
        follow = mode;
        prefs.edit().putInt("takip", mode).apply();
        map.run(() -> Native.follow(mode));
        paintLocate();
    }
    private void zoom(final int by) { map.run(() -> Native.zoomStep(by, map.getWidth() / 2f, map.getHeight() / 2f)); }
    private void syncLater() { handler.postDelayed(this::sync, 60); }

    /** Harita durumunu (elle kaydirma, donme) butonlara yansitir. */
    private void sync() {
        String[] s = Native.state().split(";");
        compass.set(Float.parseFloat(s[1]), ui.night ? 0xFF5D6B80 : 0xFFB8C0CC);
        int f = Integer.parseInt(s[0]);
        if (f != follow) { follow = f; paintLocate(); }
    }
    private final Runnable tick = new Runnable() {
        @Override public void run() {
            sync();
            if (beat++ % 2 == 0) trip.update();
            status();
            if (trip.state != Trip.State.NAV) checkUpdates(false);
            handler.postDelayed(this, 120);
        }
    };

    private void status() {
        boolean fresh = lastFix != 0 && SystemClock.elapsedRealtime() - lastFix < 6000;
        String t = null;
        if (!fresh) {
            speed.setText("–");
            boolean on = false;
            try { on = lm.isProviderEnabled(LocationManager.GPS_PROVIDER); } catch (Exception ignored) { }
            t = !allowed() ? "Konum izni verilmedi" : !on ? "GPS kapalı" : satSeen > 0 ? "GPS aranıyor · " + satUsed + "/" + satSeen + " uydu" : "GPS aranıyor…";
        }
        if (t != null && !t.contentEquals(chip.getText())) chip.setText(t);
        chip.setVisibility(t == null || banner.getVisibility() == View.VISIBLE ? View.GONE : View.VISIBLE);
    }

    private void openMap() {
        // Harita uygulama acik kaldikca bellekte durur; geri tusuyla cikip donunce yeni ekran da bunu bilmeli.
        if (mapOpen) { if (!trip.isReady()) { missing.setVisibility(View.GONE); trip.ready(true); map.requestRender(); } return; }
        String error = null;
        for (File f : MapFile.candidates(this)) {
            String e = Native.open(f.getPath());
            if (e.isEmpty()) { mapOpen = true; mapPath = f.getPath(); error = null; break; }
            error = f.getPath() + "\n" + e;
        }
        missing.setVisibility(mapOpen ? View.GONE : View.VISIBLE);
        // Eski surum veya yarim dosya: kendiliginden yenisi indirilir (bir kez).
        if (error != null) { if (fetched) downloadError = error; stale = !fetched; } else stale = false;
        trip.ready(mapOpen);
        showMissing();
        map.requestRender();
    }

    // ---- indirme ve guncelleme ----
    private void showMissing() {
        if (mapOpen) return;
        bar.setVisibility(View.GONE);
        missingTitle.setText(downloadError != null ? "Harita yüklenemedi" : mapInfo != null ? "Türkiye haritası" : "Harita gerekli");
        missingText.setText(downloadError != null ? downloadError
            : mapInfo != null ? (stale ? "Cihazdaki harita eski veya bozuk, yenisi indirilecek.\n" : "") + "Bir kez indirilir, sonra internetsiz çalışır.\nBoyut: " + (mapInfo.size >> 20) + " MB"
            : !updater.online() ? (stale ? "Cihazdaki harita eski veya bozuk.\n" : "") + "İndirmek için internete bağlanın ya da\n" + MapFile.NAME + " dosyasını USB bellekle takın."
            : "Harita sunucusuna bakılıyor…");
        again.setText(mapInfo != null ? downloadError != null ? "Devam et" : "İndir" : "Tekrar dene");
    }
    private void offer(Runnable r) { offer = r; if (!updater.busy) r.run(); }
    private void closeBanner() { noticeOn = bannerOn = false; showBanner(); if (offer != null && !updater.busy) offer.run(); }
    private void startMap() { offer = null; downloadError = null; fetched = true; updater.download(mapInfo, true); }
    private void checkUpdates(boolean now) {
        // Internet gelene kadar sik, sonra saatte bir.
        long t = SystemClock.elapsedRealtime();
        if (!updater.online() || !now && lastCheck != 0 && t - lastCheck < (mapOpen ? 3600_000L : 20_000L)) return;
        lastCheck = t;
        updater.check();
    }
    private String mapState = "henüz denetlenmedi";
    @Override public void onChecked(boolean ok) {
        // Ulasilamadiysa bir saat degil, bir dakika sonra yeniden dene.
        if (!ok) { lastCheck = SystemClock.elapsedRealtime() - 3600_000L + 60_000L; if (mapInfo == null) mapState = "denetlenemedi, internet yok"; }
        remote.paint();
    }
    @Override public String mapStatus() { return !mapOpen ? "yüklü değil" : updater.busy ? "indiriliyor" : mapState; }
    @Override public boolean mapOld() { return mapOpen && !updater.busy && mapInfo != null && new File(mapPath).length() != mapInfo.size; }
    /** Elle: eskiyse indir, degilse yeniden denetle */
    @Override public void mapAction() {
        if (mapOld()) { startMap(); return; }
        mapState = updater.online() ? "denetleniyor…" : "denetlenemedi, internet yok";
        checkUpdates(true);
    }
    @Override public void onMap(Updater.Info i) {
        mapInfo = i;
        if (!mapOpen) {
            showMissing();
            // Kotali baglantida (telefon verisi) once sor.
            if (!updater.metered() && downloadError == null) startMap();
        } else if (new File(mapPath).length() == i.size) { mapState = "güncel (" + i.name + ")"; prefs.edit().putLong("harita", i.version).apply(); }
        else { mapState = "eski, yenisi hazır (" + (i.size >> 20) + " MB)"; offer(() -> banner("Yeni harita hazır\n" + (i.size >> 20) + " MB", "Güncelle", this::startMap)); }
    }
    @Override public void onApp(Updater.Info i) {
        appInfo = i;
        offer(() -> banner("Yeni sürüm " + i.name + " hazır", "Güncelle", this::startApp));
    }
    /** Harita iniyorsa once o durur; guncellemeden sonra kaldigi yerden devam eder. */
    private void startApp() { offer = null; if (updater.busy) { wantApp = true; Native.cancel(); } else updater.download(appInfo, false); }
    private void banner(String text, String button, final Runnable action) {
        noticeOn = false;
        bannerText.setText(text);
        bannerButton.setText(button);
        bannerButton.setVisibility(button.isEmpty() ? View.GONE : View.VISIBLE);
        bannerButton.setOnClickListener(v -> action.run());
        bannerOn = true;
        showBanner();
    }
    @Override public void onProgress(boolean isMap, long done, long total) {
        int percent = (int) (done * 100 / total);
        if (isMap && !mapOpen) {
            missingTitle.setText("Harita indiriliyor  %" + percent);
            missingText.setText(amount(done, total));
            again.setText("Duraklat");
            bar.setVisibility(View.VISIBLE);
            bar.setProgress((int) (done * 1000 / total));
        } else banner((isMap ? "Harita" : "Güncelleme") + " indiriliyor  %" + percent + "\n" + amount(done, total), "", () -> { });
    }
    /** "121 / 1271 MB"; kucuk dosyada "3,2 / 8,6 MB" */
    private static String amount(long done, long total) {
        if (total >= 100 << 20) return (done >> 20) + " / " + (total >> 20) + " MB";
        return String.format(new java.util.Locale("tr"), "%.1f / %.1f MB", done / 1048576.0, total / 1048576.0);
    }
    @Override public void onDone(boolean isMap, String error) {
        if (wantApp && isMap) { wantApp = false; if (error == null && !mapOpen) openMap(); updater.download(appInfo, false); return; }
        if (isMap && !mapOpen) { downloadError = error; if (error == null) openMap(); else showMissing(); return; }
        if (error != null) banner(error, "Tekrar", () -> updater.download(isMap ? mapInfo : appInfo, isMap));
        else if (isMap) { bannerOn = false; showBanner(); mapOpen = false; openMap(); if (mapInfo != null) mapState = "güncel (" + mapInfo.name + ")"; }
        else { banner("Güncelleme indirildi", "Yükle", updater::install); updater.install(); }
    }

    /** Hiz kartina uzun basinca: cihaz bilgisi (arabadaki deneme icin). */
    private void report() {
        DisplayMetrics m = new DisplayMetrics();
        getWindowManager().getDefaultDisplay().getRealMetrics(m);
        ActivityManager.MemoryInfo mi = new ActivityManager.MemoryInfo();
        ((ActivityManager) getSystemService(ACTIVITY_SERVICE)).getMemoryInfo(mi);
        String version = "?";
        try { version = getPackageManager().getPackageInfo(getPackageName(), 0).versionName; } catch (Exception ignored) { }
        new AlertDialog.Builder(this).setTitle("Cihaz bilgisi").setPositiveButton("Kapat", null).setMessage(
            "carHarita " + version + "\nAPI " + Build.VERSION.SDK_INT + " (yazan: " + Build.VERSION.RELEASE + ") " + Build.DISPLAY
            + "\nCihaz: " + Build.MODEL + " / " + Build.HARDWARE + " / " + Build.CPU_ABI
            + "\nEkran: " + m.widthPixels + "x" + m.heightPixels + " @" + m.densityDpi + "  alan " + ui.width + "x" + ui.height + " (üst " + root.getPaddingTop() + ", alt " + root.getPaddingBottom() + ")"
            + "\nGPU: " + map.gpu + "\nFPS (son hareket): " + Math.round(map.fps)
            + "\nHarita: " + mapStatus()
            + "\nRAM: " + (mi.availMem >> 20) + " / " + (mi.totalMem >> 20) + " MB boş, uygulama " + (android.os.Debug.getPss() >> 10) + " MB"
            + "\nPusula: " + heading.kind() + "\nGPS uydu: " + satUsed + "/" + satSeen + "\nHarita: " + mapPath + "\nHarita verisi: © OpenStreetMap katkıcıları (ODbL)\nEk yerler: Overture Maps Foundation").show();
    }

    // ---- konum ----
    private boolean allowed() { return Build.VERSION.SDK_INT < 23 || checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED; }

    @Override protected void onResume() {
        super.onResume();
        map.onResume();
        openMap();
        // Ekrana her donuste guncellemeye yeniden bak (en sik 5 dakikada bir).
        if (SystemClock.elapsedRealtime() - lastCheck > 300_000L) lastCheck = 0;
        paused = false;
        remote.link.visible(true);
        remote.incoming(getIntent());
        if (allowed()) try {
            lm.requestLocationUpdates(LocationManager.GPS_PROVIDER, 500, 0, this);
            if (Build.VERSION.SDK_INT >= 24) gnss = Gnss.start(lm, this); else lm.addGpsStatusListener(this);
        } catch (Exception e) { chip.setText("GPS açılamadı"); }
        heading.start();
        handler.post(tick);
    }
    @Override public void shown(Trip.State s) {
        // Suruste ekran sade kalsin; panel acikken hiz kutusu altindan tasmasin.
        boolean drive = s == Trip.State.NAV;
        nightButton.setVisibility(drive ? View.GONE : View.VISIBLE);
        if (root != null) handler.post(this::fitArea);
        speedCard.setVisibility(drive || s == Trip.State.IDLE ? View.VISIBLE : View.GONE);
        if (remote != null) { remote.shown(s); placeCards(); }
        if (drive) { follow = 2; paintLocate(); }
    }
    @Override public boolean hasCar() { return remote != null && remote.hasCar(); }
    @Override public void toCar(Trip.Place p, boolean start) { remote.send(p, start); }
    @Override public void carEnd() { remote.ended(); }
    /** Aracta baska uygulama acikken telefondan hedef gelirse harita one gelir. */
    @Override public void front() { if (paused) try { startActivity(new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_REORDER_TO_FRONT)); } catch (Exception ignored) { } }
    @Override public void notice(String text, String button, Runnable action) { if (!updater.busy) { banner(text, button, action); noticeOn = true; showBanner(); } }
    @Override public boolean offering() { return offer != null; }
    @Override public void hideNotice() { if (!updater.busy && noticeOn) closeBanner(); }
    @Override protected void onNewIntent(android.content.Intent i) { super.onNewIntent(i); setIntent(i); }
    @Override public void onBackPressed() { if (!remote.back() && !trip.back()) super.onBackPressed(); }
    @Override public void onConfigurationChanged(android.content.res.Configuration c) { super.onConfigurationChanged(c); handler.post(this::fitArea); }
    @Override protected void onDestroy() { trip.voice.stop(); remote.link.close(); super.onDestroy(); }
    @Override protected void onPause() {
        handler.removeCallbacksAndMessages(null);
        paused = true;
        remote.link.visible(false);
        heading.stop();
        try {
            lm.removeUpdates(this);
            if (Build.VERSION.SDK_INT >= 24) Gnss.stop(lm, gnss); else lm.removeGpsStatusListener(this);
        } catch (Exception ignored) { }
        gnss = null;
        map.onPause();
        super.onPause();
    }
    @Override public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        if (focus) bars();
    }

    @Override public void onLocationChanged(final Location l) {
        lastFix = SystemClock.elapsedRealtime();
        heading.at(l);
        trip.moved(l);
        speed.setText(String.valueOf(Math.round(l.getSpeed() * 3.6f)));
        // Bazi ucuz alicilar yon vermez ya da hep 0 verir: iki konumdan hesapla.
        float moved = anchor == null ? 0 : anchor.distanceTo(l);
        if (anchor == null || moved > 200) { anchor = l; course = -1; }
        else if (moved > 8) { course = (anchor.bearingTo(l) + 360) % 360; anchor = l; }
        final float bearing = l.hasBearing() && l.getBearing() != 0 ? l.getBearing() : course;
        map.run(() -> Native.location(l.getLatitude(), l.getLongitude(), bearing, l.getSpeed(), l.getAccuracy()));
    }
    void onSatellites(int used, int seen) { satUsed = used; satSeen = seen; }
    @Override public void onGpsStatusChanged(int event) {
        if (event != GpsStatus.GPS_EVENT_SATELLITE_STATUS) return;
        int seen = 0, used = 0;
        for (GpsSatellite s : lm.getGpsStatus(null).getSatellites()) { seen++; if (s.usedInFix()) used++; }
        onSatellites(used, seen);
    }
    @Override public void onStatusChanged(String p, int s, Bundle b) { }
    @Override public void onProviderEnabled(String p) { }
    @Override public void onProviderDisabled(String p) { }
}
