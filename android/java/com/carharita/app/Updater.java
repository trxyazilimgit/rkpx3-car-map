package com.carharita.app;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.ConnectivityManager;
import android.net.NetworkInfo;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.StatFs;
import java.io.File;
import org.json.JSONObject;

/** GitHub surumlerinden harita ve uygulama guncellemesi. */
@SuppressWarnings("deprecation")
final class Updater {
    private static final String BASE = "https://github.com/trxyazilimgit/rkpx3-car-map/releases/";
    static final String APP_INFO = BASE + "latest/download/surum.json", MAP_INFO = BASE + "download/harita/harita.json";

    /** Yayinlanan dosyanin bilgisi. */
    static final class Info {
        final long version, size; final String name, sha256, url;
        Info(String json) throws Exception {
            JSONObject o = new JSONObject(json);
            version = o.getLong("version"); size = o.getLong("size"); name = o.optString("name"); sha256 = o.getString("sha256"); url = o.getString("url");
            // Bilgi dosyasi bozulsa bile yalnizca bu depodan indirilir.
            if (!url.startsWith(BASE) || size <= 0 || sha256.length() != 64) throw new Exception("Sürüm bilgisi geçersiz");
        }
    }
    interface Listener {
        void onMap(Info i);
        void onApp(Info i);
        void onProgress(boolean map, long done, long total);
        /** Denetleme bitti; ok: sunucuya ulasildi */
        void onChecked(boolean ok);
        void onDone(boolean map, String error);
    }

    private final Activity activity;
    private final Listener listener;
    private final SharedPreferences prefs;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private boolean checking;
    volatile boolean busy;

    Updater(Activity a, SharedPreferences p, Listener l) { activity = a; prefs = p; listener = l; }

    private File dir() { File f = activity.getExternalFilesDir(null); return f != null ? f : activity.getFilesDir(); }
    File mapFile() { return new File(dir(), MapFile.NAME); }
    private File apkFile() { return new File(dir(), "guncelleme.apk"); }

    private NetworkInfo net() { return ((ConnectivityManager) activity.getSystemService(Context.CONNECTIVITY_SERVICE)).getActiveNetworkInfo(); }
    boolean online() { NetworkInfo n = net(); return n != null && n.isConnected(); }
    boolean metered() { return ((ConnectivityManager) activity.getSystemService(Context.CONNECTIVITY_SERVICE)).isActiveNetworkMetered(); }

    void check() {
        if (checking || busy || !online()) return;
        checking = true;
        new Thread(() -> {
            final Info app = info(APP_INFO), map = info(MAP_INFO);
            ui.post(() -> {
                checking = false;
                if (map != null) listener.onMap(map); // cihazdaki dosyayla karsilastirmayi ekran yapar
                if (app != null && app.version > current()) listener.onApp(app);
                listener.onChecked(map != null && app != null);
            });
        }).start();
    }
    private static Info info(String url) {
        String s = Native.text(url);
        if (s.startsWith("!")) return null;
        try { return new Info(s); } catch (Exception e) { return null; }
    }
    private long current() {
        try { return activity.getPackageManager().getPackageInfo(activity.getPackageName(), 0).versionCode; } catch (Exception e) { return Long.MAX_VALUE; }
    }

    void download(final Info i, final boolean map) {
        if (busy) return;
        final File to = map ? mapFile() : apkFile();
        File part = new File(to.getPath() + ".part");
        StatFs s = new StatFs(dir().getPath());
        long free = s.getAvailableBlocksLong() * s.getBlockSizeLong();
        if (free + part.length() < i.size + (20 << 20)) { listener.onDone(map, "Yer yetersiz: " + (i.size >> 20) + " MB gerekli"); return; }
        busy = true;
        final Runnable poll = new Runnable() { public void run() { if (busy) { listener.onProgress(map, Native.progress(), i.size); ui.postDelayed(this, 300); } } };
        ui.post(poll);
        new Thread(() -> {
            // Baska surumun yarim dosyasina ekleme yapma.
            String key = map ? "yarimHarita" : "yarimApk";
            if (prefs.getLong(key, 0) != i.version) { part.delete(); prefs.edit().putLong(key, i.version).commit(); }
            final String e = Native.fetch(i.url, to.getPath(), i.size, i.sha256);
            ui.post(() -> {
                busy = false;
                ui.removeCallbacks(poll);
                if (e.isEmpty() && map) prefs.edit().putLong("harita", i.version).apply();
                listener.onDone(map, e.isEmpty() ? null : e);
            });
        }).start();
    }

    /** Android'in kendi yukleme ekranini acar. Ayni imza olmadan Android kurmaz. */
    void install() {
        Intent n = new Intent(Intent.ACTION_VIEW);
        Uri u = Build.VERSION.SDK_INT >= 24 ? Uri.parse("content://" + activity.getPackageName() + ".apk/guncelleme.apk") : Uri.fromFile(apkFile());
        n.setDataAndType(u, "application/vnd.android.package-archive");
        n.setFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
        try { activity.startActivity(n); } catch (ActivityNotFoundException e) { listener.onDone(false, "Yükleme ekranı açılamadı"); }
    }
}
