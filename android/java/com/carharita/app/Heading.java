package com.carharita.app;

import android.content.Context;
import android.hardware.GeomagneticField;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.location.Location;
import android.os.Build;
import android.os.SystemClock;
import android.view.Surface;
import android.view.WindowManager;

/** Telefonun baktigi yon (jiroskop + pusula). Hareket halinde GPS yonu kullanilir; arac ekraninda kapali. */
@SuppressWarnings("deprecation")
final class Heading implements SensorEventListener {
    interface Out { void degrees(float d); }
    private final SensorManager sm; private final WindowManager wm; private final Out out;
    private Sensor fused, acc, mag;
    private final float[] r = new float[9], v4 = new float[4];
    private float[] a, m;
    private float declination, last = -1000;
    private long sent;

    Heading(Context c, Out o) {
        sm = (SensorManager) c.getSystemService(Context.SENSOR_SERVICE); wm = (WindowManager) c.getSystemService(Context.WINDOW_SERVICE); out = o;
        if (sm == null || Build.HARDWARE.toLowerCase(java.util.Locale.US).startsWith("rk")) return;
        // Pusulasi olmayan telefonda donus vektoru kuzeyi bilmez.
        mag = sm.getDefaultSensor(Sensor.TYPE_MAGNETIC_FIELD);
        if (mag == null) return;
        fused = sm.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR);
        if (fused == null) acc = sm.getDefaultSensor(Sensor.TYPE_ACCELEROMETER);
    }
    String kind() { return fused != null ? "jiroskop + pusula" : acc != null ? "pusula" : "yok"; }
    void start() {
        if (fused != null) sm.registerListener(this, fused, SensorManager.SENSOR_DELAY_UI);
        else if (acc != null) { sm.registerListener(this, acc, SensorManager.SENSOR_DELAY_UI); sm.registerListener(this, mag, SensorManager.SENSOR_DELAY_UI); }
    }
    void stop() { if (sm != null) sm.unregisterListener(this); }
    /** Manyetik kuzey ile haritanin kuzeyi arasindaki fark (Turkiye'de ~6 derece) */
    void at(Location l) { declination = new GeomagneticField((float) l.getLatitude(), (float) l.getLongitude(), (float) l.getAltitude(), System.currentTimeMillis()).getDeclination(); }

    @Override public void onSensorChanged(SensorEvent e) {
        if (e.sensor.getType() == Sensor.TYPE_ROTATION_VECTOR) {
            System.arraycopy(e.values, 0, v4, 0, Math.min(4, e.values.length)); // bazi cihazlar 5 deger yollar
            SensorManager.getRotationMatrixFromVector(r, v4);
        } else {
            float[] old = e.sensor.getType() == Sensor.TYPE_ACCELEROMETER ? a : m;
            float[] n = e.values.clone();
            if (old != null) for (int i = 0; i < 3; i++) n[i] = old[i] + (n[i] - old[i]) * 0.15f;
            if (e.sensor.getType() == Sensor.TYPE_ACCELEROMETER) a = n; else m = n;
            if (a == null || m == null || !SensorManager.getRotationMatrix(r, null, a, m)) return;
        }
        long now = SystemClock.elapsedRealtime();
        if (now - sent < 60) return;
        // Ekranin ust kenari + ekranin arkasi: telefon yatik da dik de tutulsa ayni yonu verir.
        int turn = wm.getDefaultDisplay().getRotation(), col = turn == Surface.ROTATION_0 || turn == Surface.ROTATION_180 ? 1 : 0;
        float sign = turn == Surface.ROTATION_0 || turn == Surface.ROTATION_90 ? 1 : -1;
        double east = sign * r[col] - r[2], north = sign * r[3 + col] - r[5];
        if (Math.hypot(east, north) < 0.2) return;
        float d = (float) ((Math.toDegrees(Math.atan2(east, north)) + declination + 720) % 360);
        if (Math.abs((d - last + 540) % 360 - 180) < 1.5f) return;
        last = d; sent = now;
        out.degrees(d);
    }
    @Override public void onAccuracyChanged(Sensor s, int accuracy) { }
}
