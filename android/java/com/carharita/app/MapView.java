package com.carharita.app;

import android.content.Context;
import android.opengl.GLSurfaceView;
import android.view.GestureDetector;
import android.view.MotionEvent;
import javax.microedition.khronos.egl.EGL10;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.egl.EGLDisplay;
import javax.microedition.khronos.opengles.GL10;

final class MapView extends GLSurfaceView implements GLSurfaceView.Renderer {
    private final GestureDetector gestures;
    private final float density;
    private float lastX, lastY, lastSpan, lastAngle;
    private int fingers;
    private boolean rotating;
    private float turned;
    interface Hold { void at(float x, float y); }
    Hold onHold;
    volatile String gpu = "";
    volatile float fps;
    private int frames;
    private long since;

    MapView(Context c) {
        super(c);
        density = c.getResources().getDisplayMetrics().density;
        setEGLContextClientVersion(2);
        setPreserveEGLContextOnPause(true);
        setEGLConfigChooser(new Msaa());
        setRenderer(this);
        setRenderMode(RENDERMODE_WHEN_DIRTY);
        gestures = new GestureDetector(c, new GestureDetector.SimpleOnGestureListener() {
            @Override public boolean onDown(MotionEvent e) { return true; }
            @Override public boolean onFling(MotionEvent a, MotionEvent b, final float vx, final float vy) {
                if (fingers <= 1) run(new Runnable() { public void run() { Native.fling(vx, vy); } });
                return true;
            }
            @Override public void onLongPress(MotionEvent e) { if (fingers <= 1 && onHold != null) onHold.at(e.getX(), e.getY()); }
            @Override public boolean onDoubleTap(final MotionEvent e) {
                final float x = e.getX(), y = e.getY();
                run(new Runnable() { public void run() { Native.zoomStep(1, x, y); } });
                return true;
            }
        });
    }

    /** Isi GL parcaciginda yapip kare ister. */
    void run(Runnable r) { queueEvent(r); requestRender(); }

    @Override public boolean onTouchEvent(MotionEvent e) {
        gestures.onTouchEvent(e);
        int n = e.getPointerCount();
        float x = 0, y = 0;
        for (int i = 0; i < n; i++) { x += e.getX(i) / n; y += e.getY(i) / n; }
        float dx2 = n > 1 ? e.getX(1) - e.getX(0) : 0, dy2 = n > 1 ? e.getY(1) - e.getY(0) : 0;
        float span = (float) Math.hypot(dx2, dy2), angle = (float) Math.toDegrees(Math.atan2(dy2, dx2));
        int a = e.getActionMasked();
        if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN) {
            fingers = Math.max(n, a == MotionEvent.ACTION_DOWN ? 1 : fingers);
            rotating = false; turned = 0;
        } else if (a == MotionEvent.ACTION_MOVE) {
            final float dx = x - lastX, dy = y - lastY, cx = x, cy = y;
            if (n > 1 && lastSpan > 0) {
                final float f = span / lastSpan;
                float t = angle - lastAngle;
                if (t > 180) t -= 360; else if (t < -180) t += 360;
                turned += t;
                // Kazara donmeyi onle: 12 dereceden sonra baslar.
                if (Math.abs(turned) > 12) rotating = true;
                final float rot = rotating ? -t : 0;
                run(new Runnable() { public void run() { if (rot != 0) Native.rotate(rot); Native.pinch(f, cx, cy); if (Math.hypot(dx, dy) > 1) Native.pan(dx, dy); } });
            } else if (dx != 0 || dy != 0) {
                run(new Runnable() { public void run() { Native.pan(dx, dy); } });
            }
        }
        // Parmak kalkinca merkez sicramasin.
        if (a == MotionEvent.ACTION_POINTER_UP) {
            int up = e.getActionIndex(); x = 0; y = 0;
            for (int i = 0; i < n; i++) if (i != up) { x += e.getX(i) / (n - 1); y += e.getY(i) / (n - 1); }
            span = 0;
        }
        lastX = x; lastY = y; lastSpan = span; lastAngle = angle;
        return true;
    }

    @Override public void onSurfaceCreated(GL10 g, EGLConfig c) { Native.init(density); gpu = Native.gpu(); }
    @Override public void onSurfaceChanged(GL10 g, int w, int h) { Native.resize(w, h); }
    @Override public void onDrawFrame(GL10 g) {
        boolean more = Native.draw();
        long now = System.nanoTime();
        if (since == 0 || !more) { since = now; frames = 0; }
        else if (++frames >= 30) { fps = frames * 1e9f / (now - since); since = now; frames = 0; }
        if (more) requestRender();
    }

    /** 4x kenar yumusatma; desteklenmezse sade ayar. */
    private static final class Msaa implements EGLConfigChooser {
        @Override public EGLConfig chooseConfig(EGL10 egl, EGLDisplay d) {
            for (int samples : new int[] {4, 2, 0}) for (int bits : new int[] {8, 5}) {
                int[] want = { EGL10.EGL_RED_SIZE, bits, EGL10.EGL_GREEN_SIZE, bits, EGL10.EGL_BLUE_SIZE, bits, 0x3040, 4,
                    EGL10.EGL_SAMPLE_BUFFERS, samples > 0 ? 1 : 0, EGL10.EGL_SAMPLES, samples, EGL10.EGL_NONE };
                EGLConfig[] out = new EGLConfig[1];
                int[] n = new int[1];
                if (egl.eglChooseConfig(d, want, out, 1, n) && n[0] > 0) return out[0];
            }
            throw new IllegalStateException("OpenGL ES 2.0 ayari bulunamadi");
        }
    }
}
