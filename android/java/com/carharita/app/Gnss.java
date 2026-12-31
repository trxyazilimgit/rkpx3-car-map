package com.carharita.app;

import android.annotation.TargetApi;
import android.location.GnssStatus;
import android.location.LocationManager;

/** Android 7+ uydu bilgisi. Ayri sinif: Android 4.4'te hic yuklenmez. */
@TargetApi(24)
final class Gnss {
    static Object start(LocationManager lm, final MainActivity a) {
        GnssStatus.Callback cb = new GnssStatus.Callback() {
            @Override public void onSatelliteStatusChanged(GnssStatus s) {
                int used = 0;
                for (int i = 0; i < s.getSatelliteCount(); i++) if (s.usedInFix(i)) used++;
                a.onSatellites(used, s.getSatelliteCount());
            }
        };
        lm.registerGnssStatusCallback(cb);
        return cb;
    }
    static void stop(LocationManager lm, Object cb) { if (cb != null) lm.unregisterGnssStatusCallback((GnssStatus.Callback) cb); }
    private Gnss() {}
}
