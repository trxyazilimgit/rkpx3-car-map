package com.carharita.app;

/** Rust cekirdegi. state() ve open() disindakiler GL is parcaciginda cagrilir. */
final class Native {
    static { System.loadLibrary("carharita"); }
    /** Basariliysa bos, degilse hata metni. */
    static native String open(String path);
    static native void init(float density);
    static native void resize(int w, int h);
    static native boolean draw();
    static native void pan(float dx, float dy);
    static native void fling(float vx, float vy);
    static native void pinch(float factor, float x, float y);
    static native void rotate(float deg);
    static native void zoomStep(float by, float x, float y);
    static native void follow(int mode);
    static native void northUp();
    static native void night(boolean on);
    static native void location(double lat, double lon, float bearing, float speed, float acc);
    /** takip;yon;yakinlik;konumVar */
    static native String state();
    static native String gpu();
    static native void selectRoute(int i, boolean look);
    static native boolean startNav();
    static native void clearRoute();
    static native void pin(double lat, double lon, boolean look);
    static native String pick(float x, float y);
    static native String navState();
    // Asagidakiler arka plan is parcaciginda cagrilir.
    /** Icerik; hatada "!" ile baslar. */
    static native String text(String url);
    static native String fetch(String url, String path, long size, String sha256);
    static native long progress();
    static native String find(String query);
    /** Hata "!" ile baslar. */
    static native String route(double lat, double lon, boolean avoidToll, boolean quiet);
    static native void heading(float degrees);
    static native boolean reroute(double lat, double lon, boolean avoidToll);
    static native void cancel();
    private Native() {}
}
