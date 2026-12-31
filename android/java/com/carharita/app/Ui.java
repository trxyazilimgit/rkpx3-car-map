package com.carharita.app;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.graphics.drawable.StateListDrawable;
import android.view.Gravity;
import android.view.View;
import android.widget.TextView;

/** Tasarim sistemi: renkler, kartlar, ikon butonlari. */
final class Ui {
    static final int BLUE = 0xFF1A73E8, RED = 0xFFE0483E, GREEN = 0xFF1FA463, AMBER = 0xFFF0A030;
    static final String ADD = "\ue145", REMOVE = "\ue15b", LOCATE = "\ue55c", DRIVE = "\ue55d", MOON = "\ue51c", SUN = "\ue518", SATELLITE = "\ueb3a", INFO = "\ue88e", MAP = "\ue55b";
    final float d;
    final Typeface icons, medium = Typeface.create("sans-serif-medium", Typeface.NORMAL), bold = Typeface.create("sans-serif", Typeface.BOLD);
    /** Yazinin icinde ikon */
    static final class IconSpan extends android.text.style.MetricAffectingSpan {
        private final Typeface f;
        IconSpan(Typeface f) { this.f = f; }
        private void set(android.text.TextPaint p) { p.setTypeface(f); p.setTextSize(p.getTextSize() * 1.35f); p.baselineShift += (int) (p.getTextSize() * 0.17f); }
        @Override public void updateMeasureState(android.text.TextPaint p) { set(p); }
        @Override public void updateDrawState(android.text.TextPaint p) { set(p); }
    }
    boolean night;
    /** Uygulamanin gercekten kullanabildigi alan (piksel): arac seritleri ve sistem cubuklari dusulmus */
    int width, height;
    boolean wide() { return width > height; }

    Ui(Context c) { d = c.getResources().getDisplayMetrics().density; icons = Typeface.createFromAsset(c.getAssets(), "icons.ttf"); width = c.getResources().getDisplayMetrics().widthPixels; height = c.getResources().getDisplayMetrics().heightPixels; }

    int dp(float v) { return Math.round(v * d); }
    int card() { return night ? 0xF21F2835 : 0xFAFFFFFF; }
    int pressed() { return night ? 0xFF33415A : 0xFFE3E9F2; }
    int text() { return night ? 0xFFEEF2F8 : 0xFF1F2733; }
    int muted() { return night ? 0xFF93A1B5 : 0xFF6A7685; }

    /** Yuvarlak kart + iki katmanli yumusak golge (Android 4.4'te elevation yok). */
    Drawable round(int color, float radius) {
        int[] shades = { 0x0D000000, 0x14000000, color };
        Drawable[] l = new Drawable[3];
        for (int i = 0; i < 3; i++) { GradientDrawable g = new GradientDrawable(); g.setColor(shades[i]); g.setCornerRadius(dp(radius + 3 - i * 1.5f)); l[i] = g; }
        // Android 4.4: arka plan atanirken cizimin (sifir) ic boslugu gorunumunkini ezer; yazilar karttan tasar. "Boslugum yok" denir.
        LayerDrawable r = new LayerDrawable(l) { @Override public boolean getPadding(Rect p) { p.set(0, 0, 0, 0); return false; } };
        r.setLayerInset(0, 0, dp(1), 0, 0);
        r.setLayerInset(1, dp(1.5f), dp(2), dp(1.5f), dp(1.5f));
        r.setLayerInset(2, dp(3), dp(2), dp(3), dp(4));
        return r;
    }
    Drawable button(int color, int down, float radius) {
        StateListDrawable s = new StateListDrawable() { @Override public boolean getPadding(Rect p) { p.set(0, 0, 0, 0); return false; } };
        s.addState(new int[] { android.R.attr.state_pressed }, round(down, radius));
        s.addState(new int[] {}, round(color, radius));
        return s;
    }
    TextView icon(Context c, String glyph, String label) {
        TextView t = new TextView(c);
        t.setTypeface(icons);
        t.setText(glyph);
        t.setTextSize(28);
        t.setIncludeFontPadding(false);
        t.setGravity(Gravity.CENTER);
        t.setContentDescription(label);
        t.setClickable(true);
        return t;
    }
    TextView label(Context c, float sp, Typeface f) {
        TextView t = new TextView(c);
        t.setTextSize(sp);
        t.setTypeface(f);
        t.setIncludeFontPadding(false);
        t.setGravity(Gravity.CENTER);
        return t;
    }

    /** Haritayla donen pusula ignesi. */
    static final class Compass extends View {
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path n = new Path(), s = new Path();
        private float bearing;
        private int south = 0xFFB8C0CC;
        Compass(Context c) { super(c); setClickable(true); setContentDescription("Kuzeye çevir"); }
        void set(float b, int southColor) { if (Math.abs(b - bearing) > 0.2f || south != southColor) { bearing = b; south = southColor; invalidate(); } }
        @Override protected void onDraw(Canvas c) {
            float cx = getWidth() / 2f, cy = getHeight() / 2f - 1, h = getHeight() * 0.27f, w = h * 0.42f;
            c.rotate(-bearing, cx, cy);
            n.rewind(); n.moveTo(cx, cy - h); n.lineTo(cx + w, cy); n.lineTo(cx - w, cy); n.close();
            s.rewind(); s.moveTo(cx, cy + h); s.lineTo(cx + w, cy); s.lineTo(cx - w, cy); s.close();
            p.setColor(RED); c.drawPath(n, p);
            p.setColor(south); c.drawPath(s, p);
        }
    }
}
