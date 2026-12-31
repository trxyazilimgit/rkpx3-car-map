package com.carharita.app;

import android.app.Activity;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Handler;
import android.text.Editable;
import android.text.InputType;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.AbsListView;
import android.widget.BaseAdapter;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Arama, rota secimi ve surus ekranlari. */
@SuppressWarnings("deprecation")
final class Trip {
    interface Host { void shown(State s); boolean hasCar(); void toCar(Place p, boolean start); void carEnd(); }
    /** Dikey suruste alttaki varis cubugunun kapladigi yer */
    static final int LIFT = 86;
    enum State { IDLE, SEARCH, ROUTE, NAV }

    static final class Place {
        final String name, place; final int kind; final double lat, lon; final float meters;
        Place(String name, String place, int kind, double lat, double lon, float meters) { this.name = name; this.place = place; this.kind = kind; this.lat = lat; this.lon = lon; this.meters = meters; }
        static Place parse(String l) { try { String[] p = l.split("\t", -1); return new Place(p[0], p[1], Integer.parseInt(p[2]), Double.parseDouble(p[3]), Double.parseDouble(p[4]), Float.parseFloat(p[5])); } catch (RuntimeException e) { return null; } }
        String line() { return name + "\t" + place + "\t" + kind + "\t" + lat + "\t" + lon + "\t0"; }
        boolean same(Place o) { return Math.abs(lat - o.lat) < 2e-5 && Math.abs(lon - o.lon) < 2e-5; }
    }

    private static final String[][] CATEGORIES = { {"Benzinlik", "\ue546"}, {"Eczane", "\ue550"}, {"Otopark", "\ue54f"}, {"Restoran", "\ue56c"}, {"Hastane", "\ue548"}, {"Market", "\ue8cc"} };
    private static final int CATEGORY = -1, HISTORY = -2, FAVORITE = -3;
    static final int POINT = -4;

    private final Activity a; private final Ui ui; private final MapView map; private final SharedPreferences prefs; private final Host host;
    private final Handler handler = new Handler();
    private final ExecutorService finder = Executors.newSingleThreadExecutor(), router = Executors.newSingleThreadExecutor();
    final Voice voice;
    State state = State.IDLE;

    private final LinearLayout pill, search, route, routeList, banner, bottom, input;
    private final TextView pillIcon, pillText, back, clear, empty, title, subtitle, star, car, close, avoid, go, turnIcon, turnDistance, turnRoad, thenIcon, eta, etaDetail, mute, end, limit;
    private final MaxScroll listBox;
    private final EditText field;
    private final ListView list;
    private final View thenBox;
    private final List<Place> rows = new ArrayList<>();
    private final BaseAdapter adapter;
    private int query, request, picked;
    private String[] options = {};
    private Place goal;
    private boolean free, rerouting, arrived, ready;

    Trip(Activity a, Ui ui, MapView map, FrameLayout root, SharedPreferences prefs, Host host) {
        this.a = a; this.ui = ui; this.map = map; this.prefs = prefs; this.host = host;
        voice = new Voice(a);
        voice.muted = prefs.getBoolean("sessiz", false);
        free = prefs.getBoolean("kacin", false);
        final int wrap = ViewGroup.LayoutParams.WRAP_CONTENT, match = ViewGroup.LayoutParams.MATCH_PARENT;

        // Arama kutusu
        pill = row();
        pill.setPadding(ui.dp(20), ui.dp(2), ui.dp(22), ui.dp(4));
        pillIcon = ui.icon(a, "\ue8b6", ""); pillIcon.setClickable(false);
        pillText = left(ui.label(a, 19, ui.medium)); pillText.setText("Nereye gidiyorsun?");
        pill.addView(pillIcon); pill.addView(pillText, gap(wrap, wrap, 12));
        pill.setOnClickListener(v -> openSearch());
        root.addView(pill);

        // Arama ekrani
        search = column();
        search.setClickable(true);
        search.setPadding(ui.dp(8), ui.dp(6), ui.dp(8), ui.dp(8));
        input = row();
        back = ui.icon(a, "\ue5c4", "Geri"); back.setOnClickListener(v -> home());
        clear = ui.icon(a, "\ue5cd", "Temizle"); clear.setTextSize(24);
        field = new EditText(a);
        field.setBackgroundDrawable(null);
        field.setHint("Adres, sokak veya yer ara");
        field.setTextSize(20);
        field.setSingleLine(true);
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        field.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        clear.setOnClickListener(v -> { field.setText(""); keyboard(true); });
        input.addView(back, new LinearLayout.LayoutParams(ui.dp(56), ui.dp(56)));
        input.addView(field, new LinearLayout.LayoutParams(0, ui.dp(56), 1));
        input.addView(clear, new LinearLayout.LayoutParams(ui.dp(52), ui.dp(56)));
        search.addView(input);
        empty = ui.label(a, 16, ui.medium); empty.setPadding(ui.dp(16), ui.dp(24), ui.dp(16), ui.dp(24)); empty.setVisibility(View.GONE);
        search.addView(empty);
        list = new ListView(a);
        list.setDivider(null);
        list.setSelector(android.R.color.transparent);
        list.setCacheColorHint(0);
        adapter = new BaseAdapter() {
            @Override public int getCount() { return rows.size(); }
            @Override public Object getItem(int i) { return rows.get(i); }
            @Override public long getItemId(int i) { return i; }
            @Override public View getView(int i, View v, ViewGroup p) { return rowView(rows.get(i), (LinearLayout) v); }
        };
        list.setAdapter(adapter);
        list.setOnItemClickListener((p, v, i, id) -> choose(rows.get(i)));
        list.setOnItemLongClickListener((p, v, i, id) -> { Place x = rows.get(i); if (x.kind == HISTORY || x.kind == FAVORITE) { forget(x.kind == HISTORY ? "gecmis" : "favori", x); showSaved(); } return true; });
        list.setOnScrollListener(new AbsListView.OnScrollListener() {
            @Override public void onScrollStateChanged(AbsListView v, int s) { if (s == SCROLL_STATE_TOUCH_SCROLL) keyboard(false); }
            @Override public void onScroll(AbsListView v, int x, int y, int z) { }
        });
        search.addView(list, new LinearLayout.LayoutParams(match, 0, 1));
        field.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int x, int y, int z) { }
            @Override public void onTextChanged(CharSequence s, int x, int y, int z) { }
            @Override public void afterTextChanged(Editable e) { find(e.toString().trim()); }
        });
        field.setOnEditorActionListener((v, id, e) -> { keyboard(false); return true; });
        root.addView(search);

        // Rota secimi
        route = column();
        route.setClickable(true);
        route.setPadding(ui.dp(20), ui.dp(12), ui.dp(14), ui.dp(18));
        LinearLayout head = row(), names = column();
        title = left(ui.label(a, 21, ui.bold)); title.setMaxLines(2); title.setEllipsize(TextUtils.TruncateAt.END);
        subtitle = left(ui.label(a, 14, ui.medium)); subtitle.setSingleLine(true); subtitle.setEllipsize(TextUtils.TruncateAt.END);
        names.addView(title); names.addView(subtitle, below(wrap, wrap, 4));
        star = ui.icon(a, "\ue83a", "Favorilere ekle"); close = ui.icon(a, "\ue5cd", "Kapat");
        star.setOnClickListener(v -> { if (goal == null) return; if (has("favori", goal)) forget("favori", goal); else remember("favori", goal, 30); paintStar(); });
        close.setOnClickListener(v -> home());
        car = ui.icon(a, "\ue531", "Araca gönder"); car.setOnClickListener(v -> { if (goal != null) host.toCar(goal, false); });
        head.addView(names, new LinearLayout.LayoutParams(0, wrap, 1));
        head.addView(car, new LinearLayout.LayoutParams(ui.dp(50), ui.dp(50)));
        head.addView(star, new LinearLayout.LayoutParams(ui.dp(50), ui.dp(50))); head.addView(close, new LinearLayout.LayoutParams(ui.dp(50), ui.dp(50)));
        route.addView(head);
        routeList = column();
        listBox = new MaxScroll(a); listBox.addView(routeList);
        route.addView(listBox, below(match, wrap, 8));
        avoid = left(ui.label(a, 16, ui.medium)); avoid.setPadding(ui.dp(4), ui.dp(12), ui.dp(4), ui.dp(12)); avoid.setClickable(true);
        avoid.setOnClickListener(v -> { free = !free; prefs.edit().putBoolean("kacin", free).apply(); ask(); });
        route.addView(avoid);
        go = ui.label(a, 20, ui.bold); go.setText("Başla"); go.setTextColor(0xFFFFFFFF); go.setClickable(true);
        go.setBackgroundDrawable(ui.button(Ui.BLUE, 0xFF1558B0, 30));
        go.setOnClickListener(v -> start());
        route.addView(go, below(match, ui.dp(64), 2));
        root.addView(route);

        // Surus: donus gostergesi
        banner = row();
        banner.setPadding(ui.dp(18), ui.dp(12), ui.dp(20), ui.dp(16));
        turnIcon = ui.icon(a, "", ""); turnIcon.setClickable(false); turnIcon.setTextSize(58); turnIcon.setTextColor(0xFFFFFFFF);
        LinearLayout texts = column();
        turnDistance = left(ui.label(a, 34, ui.bold)); turnDistance.setTextColor(0xFFFFFFFF);
        turnRoad = left(ui.label(a, 18, ui.medium)); turnRoad.setTextColor(0xF2FFFFFF); turnRoad.setMaxLines(2); turnRoad.setEllipsize(TextUtils.TruncateAt.END);
        texts.addView(turnDistance); texts.addView(turnRoad, below(wrap, wrap, 4));
        LinearLayout then = column(); then.setGravity(Gravity.CENTER);
        TextView t = ui.label(a, 12, ui.medium); t.setText("sonra"); t.setTextColor(0xCCFFFFFF);
        thenIcon = ui.icon(a, "", ""); thenIcon.setClickable(false); thenIcon.setTextColor(0xFFFFFFFF); thenIcon.setTextSize(30);
        then.addView(t); then.addView(thenIcon); thenBox = then;
        banner.addView(turnIcon); banner.addView(texts, new LinearLayout.LayoutParams(0, wrap, 1)); ((LinearLayout.LayoutParams) texts.getLayoutParams()).leftMargin = ui.dp(14);
        banner.addView(then, gap(wrap, wrap, 10));
        root.addView(banner);

        // Surus: varis bilgisi
        bottom = row();
        bottom.setClickable(true);
        bottom.setPadding(ui.dp(22), ui.dp(6), ui.dp(8), ui.dp(9));
        LinearLayout when = column();
        eta = left(ui.label(a, 25, ui.bold)); etaDetail = left(ui.label(a, 15, ui.medium));
        for (TextView x : new TextView[] { eta, etaDetail }) { x.setSingleLine(true); x.setEllipsize(TextUtils.TruncateAt.END); }
        when.addView(eta); when.addView(etaDetail, below(wrap, wrap, 3));
        mute = ui.icon(a, "", "Ses"); mute.setOnClickListener(v -> mute(!voice.muted));
        end = ui.icon(a, "\ue5cd", "Navigasyonu bitir"); end.setTextColor(Ui.RED); end.setOnClickListener(v -> home());
        bottom.addView(when, new LinearLayout.LayoutParams(0, wrap, 1));
        bottom.addView(mute, new LinearLayout.LayoutParams(ui.dp(60), ui.dp(60))); bottom.addView(end, new LinearLayout.LayoutParams(ui.dp(60), ui.dp(60)));
        root.addView(bottom);

        // Hiz siniri tabelasi
        limit = ui.label(a, 24, ui.bold);
        limit.setTextColor(0xFF1F2733);
        GradientDrawable sign = new GradientDrawable(); sign.setShape(GradientDrawable.OVAL); sign.setColor(0xFFFFFFFF); sign.setStroke(ui.dp(6), 0xFFD9252A);
        limit.setBackgroundDrawable(sign);
        limit.setVisibility(View.GONE);
        root.addView(limit);
        layout();
        show(State.IDLE);
    }

    // ---- yerlesim ----
    /** Kisa ekranda rota secenekleri kayar, "Basla" hep gorunur. */
    private static final class MaxScroll extends android.widget.ScrollView {
        int max = Integer.MAX_VALUE >> 2;
        MaxScroll(Context c) { super(c); }
        @Override protected void onMeasure(int w, int h) { super.onMeasure(w, MeasureSpec.makeMeasureSpec(max, MeasureSpec.AT_MOST)); }
    }
    private LinearLayout row() { LinearLayout l = new LinearLayout(a); l.setGravity(Gravity.CENTER_VERTICAL); return l; }
    private LinearLayout column() { LinearLayout l = new LinearLayout(a); l.setOrientation(LinearLayout.VERTICAL); return l; }
    private TextView left(TextView t) { t.setGravity(Gravity.LEFT | Gravity.CENTER_VERTICAL); return t; }
    private LinearLayout.LayoutParams gap(int w, int h, int l) { LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(w, h); p.leftMargin = ui.dp(l); return p; }
    private LinearLayout.LayoutParams below(int w, int h, int t) { LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(w, h); p.topMargin = ui.dp(t); return p; }
    private void place(View v, int w, int h, int gravity, int l, int t, int r, int b) {
        FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(w < 0 ? w : ui.dp(w), h < 0 ? h : ui.dp(h), gravity);
        p.setMargins(ui.dp(l), ui.dp(t), ui.dp(r), ui.dp(b));
        v.setLayoutParams(p);
    }
    /** Yatayda paneller solda, dikeyde tam genislikte. */
    void layout() {
        boolean wide = ui.wide();
        int w = (int) (ui.width / ui.d), h = (int) (ui.height / ui.d), match = -1, wrap = -2;
        listBox.max = ui.dp(Math.max(76, (wide ? h : h * 6 / 10) - 250));
        int panel = wide ? Math.min(430, w - 190) : match;
        place(pill, wide ? Math.min(330, w - 190) : match, 64, Gravity.TOP | Gravity.LEFT, 12, 12, wide ? 0 : 88, 0);
        place(search, panel, match, Gravity.TOP | Gravity.LEFT, 8, 8, 8, 8);
        place(route, wide ? Math.min(380, w - 190) : match, wrap, wide ? Gravity.TOP | Gravity.LEFT : Gravity.BOTTOM, 10, 12, 10, 12);
        place(banner, wide ? Math.min(400, w - 190) : match, wrap, Gravity.TOP | Gravity.LEFT, 10, 12, wide ? 0 : 88, 0);
        place(bottom, wide ? Math.min(360, w - 250) : match, wrap, Gravity.BOTTOM | (wide ? Gravity.CENTER_HORIZONTAL : 0), wide ? 25 : 10, 0, wide ? 0 : 10, wide ? 14 : 10);
        place(limit, 64, 64, Gravity.BOTTOM | Gravity.LEFT, 32, 0, 0, wide ? 112 : 112 + LIFT);
    }
    void paint() {
        for (View v : new View[] { search, route }) v.setBackgroundDrawable(ui.round(ui.card() | 0xFF000000, 28));
        bottom.setBackgroundDrawable(ui.round(ui.card(), 32));
        pill.setBackgroundDrawable(ui.button(ui.card(), ui.pressed(), 32));
        banner.setBackgroundDrawable(ui.round(ui.night ? 0xFF14598C : 0xFF1A73E8, 28));
        for (TextView t : new TextView[] { back, clear, field, title, close, eta, mute, avoid }) t.setTextColor(ui.text());
        for (TextView t : new TextView[] { pillText, empty, subtitle, etaDetail }) t.setTextColor(ui.muted());
        pillIcon.setTextColor(Ui.BLUE);
        field.setHintTextColor(ui.muted());
        mute.setText(voice.muted ? "\ue04f" : "\ue050");
        adapter.notifyDataSetChanged();
        paintStar();
        paintOptions();
    }
    /** Harita yokken arama da yok. */
    void ready(boolean on) { ready = on; pill.setVisibility(on && state == State.IDLE ? View.VISIBLE : View.GONE); }
    private void show(State s) {
        state = s;
        pill.setVisibility(ready && s == State.IDLE ? View.VISIBLE : View.GONE);
        search.setVisibility(s == State.SEARCH ? View.VISIBLE : View.GONE);
        route.setVisibility(s == State.ROUTE ? View.VISIBLE : View.GONE);
        for (View v : new View[] { banner, bottom }) v.setVisibility(s == State.NAV ? View.VISIBLE : View.GONE);
        if (s != State.NAV) limit.setVisibility(View.GONE);
        if (s != State.SEARCH) keyboard(false);
        host.shown(s);
    }
    void home() {
        request++;
        if (state == State.NAV && !arrived && host.hasCar()) host.carEnd();
        auto = false;
        voice.stop();
        goal = null;
        map.run(Native::clearRoute);
        show(State.IDLE);
    }
    /** Geri tusu; true: islendi */
    boolean back() { if (state == State.IDLE) return false; home(); return true; }

    // ---- arama ----
    private void openSearch() { field.setText(""); showSaved(); show(State.SEARCH); keyboard(true); }
    private void keyboard(boolean on) {
        InputMethodManager m = (InputMethodManager) a.getSystemService(Context.INPUT_METHOD_SERVICE);
        if (on) { field.requestFocus(); handler.postDelayed(() -> m.showSoftInput(field, 0), 120); } else m.hideSoftInputFromWindow(field.getWindowToken(), 0);
    }
    private void showSaved() {
        query++;
        rows.clear();
        for (Place p : saved("favori")) rows.add(new Place(p.name, p.place, FAVORITE, p.lat, p.lon, 0));
        int n = 0;
        for (Place p : saved("gecmis")) if (n++ < 4) rows.add(new Place(p.name, p.place, HISTORY, p.lat, p.lon, 0));
        for (String[] c : CATEGORIES) rows.add(new Place(c[0], c[1], CATEGORY, 0, 0, 0));
        empty.setVisibility(View.GONE);
        adapter.notifyDataSetChanged();
        list.setSelection(0);
    }
    private void find(final String q) {
        clear.setVisibility(q.isEmpty() ? View.INVISIBLE : View.VISIBLE);
        if (q.length() < 2) { showSaved(); return; }
        final int id = ++query;
        finder.execute(() -> {
            if (id != query) return; // daha yeni harf yazildi
            final String r = Native.find(q);
            handler.post(() -> {
                if (id != query) return;
                rows.clear();
                if (!r.isEmpty()) for (String l : r.split("\n")) { Place p = Place.parse(l); if (p != null) rows.add(p); }
                empty.setText("Sonuç bulunamadı");
                empty.setVisibility(rows.isEmpty() ? View.VISIBLE : View.GONE);
                adapter.notifyDataSetChanged();
                list.setSelection(0);
            });
        });
    }
    private View rowView(Place p, LinearLayout v) {
        if (v == null) {
            v = row();
            v.setPadding(ui.dp(8), ui.dp(7), ui.dp(12), ui.dp(7));
            TextView i = ui.icon(a, "", ""); i.setTextSize(23); i.setClickable(false);
            v.addView(i, new LinearLayout.LayoutParams(ui.dp(46), ui.dp(46)));
            LinearLayout t = column();
            TextView n = left(ui.label(a, 18, ui.medium)), s = left(ui.label(a, 14, Typeface.DEFAULT));
            for (TextView x : new TextView[] { n, s }) { x.setSingleLine(true); x.setEllipsize(TextUtils.TruncateAt.END); }
            t.addView(n); t.addView(s, below(-2, -2, 4));
            LinearLayout.LayoutParams w = new LinearLayout.LayoutParams(0, -2, 1); w.leftMargin = ui.dp(12);
            v.addView(t, w);
            v.addView(ui.label(a, 14, ui.medium), gap(-2, -2, 8));
        }
        boolean cat = p.kind == CATEGORY;
        TextView i = (TextView) v.getChildAt(0), m = (TextView) v.getChildAt(2);
        LinearLayout t = (LinearLayout) v.getChildAt(1);
        TextView n = (TextView) t.getChildAt(0), s = (TextView) t.getChildAt(1);
        int color = p.kind == FAVORITE ? Ui.AMBER : p.kind == HISTORY ? ui.muted() : Ui.BLUE;
        i.setText(cat ? p.place : icon(p.kind)); i.setTextColor(color);
        GradientDrawable g = new GradientDrawable(); g.setShape(GradientDrawable.OVAL); g.setColor(color & 0xFFFFFF | 0x1F000000);
        i.setBackgroundDrawable(g);
        n.setText(p.name); n.setTextColor(ui.text());
        s.setText(cat ? "Yakınımdakiler" : p.place); s.setTextColor(ui.muted()); s.setVisibility(s.length() == 0 ? View.GONE : View.VISIBLE);
        m.setText(p.meters > 0 ? distance(p.meters) : ""); m.setTextColor(ui.muted());
        return v;
    }
    private static String icon(int k) {
        switch (k) {
            case FAVORITE: return "\ue838"; case HISTORY: return "\ue889"; case 0: case 1: case 2: case 3: case 4: case 5: return "\ue55b";
            case 16: return "\ue53d"; case 17: return "\ue546"; case 18: return "\ue548"; case 19: return "\ue550"; case 20: return "\ue54f"; case 21: return "\ueab2"; case 22: return "\ue80c";
            case 23: return "\ue56c"; case 24: return "\ue541"; case 25: return "\ue84f"; case 26: return "\uef56"; case 27: return "\ue530"; case 28: return "\ue56d"; case 30: return "\ue53a"; case 31: return "\uea36"; case 32: return "\ue8cc"; case 33: return "\ue8d1";
            default: return "\ue55f";
        }
    }
    private void choose(Place p) {
        if (p.kind == CATEGORY) { field.setText(p.name); field.setSelection(field.length()); keyboard(false); return; }
        remember("gecmis", p, 12);
        go(p);
    }
    /** Haritada uzun basilan nokta */
    void point(double lat, double lon) { if (state != State.NAV) go(new Place("Seçilen nokta", String.format(Locale.US, "%.5f, %.5f", lat, lon), POINT, lat, lon, 0)); }

    // ---- kayitlar ----
    private List<Place> saved(String key) { List<Place> l = new ArrayList<>(); for (String s : prefs.getString(key, "").split("\n")) { Place p = Place.parse(s); if (p != null) l.add(p); } return l; }
    private void store(String key, List<Place> l) { StringBuilder b = new StringBuilder(); for (Place p : l) b.append(p.line()).append('\n'); prefs.edit().putString(key, b.toString()).apply(); }
    private boolean has(String key, Place p) { for (Place x : saved(key)) if (x.same(p)) return true; return false; }
    private void forget(String key, Place p) { List<Place> l = new ArrayList<>(); for (Place x : saved(key)) if (!x.same(p)) l.add(x); store(key, l); }
    private void remember(String key, Place p, int max) { forget(key, p); List<Place> l = saved(key); l.add(0, p); store(key, l.size() > max ? l.subList(0, max) : l); }
    private void paintStar() { boolean on = goal != null && has("favori", goal); star.setText(on ? "\ue838" : "\ue83a"); star.setTextColor(on ? Ui.AMBER : ui.muted()); }

    // ---- uzaktan yonetim ----
    boolean isReady() { return ready; }
    void mute(boolean on) { voice.muted = on; prefs.edit().putBoolean("sessiz", on).apply(); if (on) voice.stop(); else voice.say("x_ses_acik"); paint(); }
    boolean begin() { if (state != State.ROUTE || picked < 0) return false; start(); return true; }
    String describe() {
        if (state == State.NAV) return arrived ? "Ulaşıldı" : (goal == null ? "" : goal.name + "\n") + eta.getText() + "  ·  " + etaDetail.getText();
        if (state == State.ROUTE && goal != null) { String[] o = picked >= 0 ? options[picked].split("\t", -1) : null; return goal.name + "\n" + (o == null ? options.length > 0 ? options[0] : "" : duration(Float.parseFloat(o[1])) + "  ·  " + distance(Float.parseFloat(o[0]))); }
        return ready ? "Bağlı, hedef yok" : "Bağlı, harita yüklenmemiş";
    }
    /** Noktasi olmayan paylasim: adini ara. */
    void lookup(String text) { if (!ready || state == State.NAV) return; openSearch(); field.setText(text); field.setSelection(field.length()); keyboard(false); }

    // ---- rota ----
    private boolean auto;
    boolean avoids() { return free; }
    /** Telefondan "Basla": rota bulununca kendiliginden baslar. */
    void drive(Place p, boolean avoid) { if (free != avoid) { free = avoid; prefs.edit().putBoolean("kacin", free).apply(); } go(p); auto = ready; }
    /** Arac konusurken telefon susar (yalnizca bu yolculukta). */
    void hush() { if (state == State.NAV) { voice.stop(); voice.hushed = true; } }
    void go(final Place p) {
        if (!ready) return;
        auto = false;
        goal = p;
        if (host.hasCar()) host.toCar(p, false);
        car.setTextColor(Ui.BLUE); car.setVisibility(host.hasCar() ? View.VISIBLE : View.GONE);
        title.setText(p.name); subtitle.setText(p.place); subtitle.setVisibility(p.place.isEmpty() ? View.GONE : View.VISIBLE);
        ++request; asked = null;
        options = new String[] { "Rota hesaplanıyor…" }; picked = -1; paintOptions();
        show(State.ROUTE);
        // Hesap, temizlikten sonra baslar: uygulama disaridan acilirken harita gec uyanir ve yeni rotayi silerdi.
        map.run(() -> { Native.clearRoute(); Native.pin(p.lat, p.lon, true); handler.post(() -> { if (goal == p && state == State.ROUTE) ask(); }); });
    }
    private void ask() { ask(false); }
    private android.location.Location asked, here;
    private long askedAt;
    /** "Başla" denmeden yola cikilirsa rota bulunulan yere gore sessizce yenilenir. */
    void moved(android.location.Location l) {
        here = l;
        if (state == State.ROUTE && picked >= 0 && asked != null && l.distanceTo(asked) > 35 && android.os.SystemClock.elapsedRealtime() - askedAt > 4000) ask(true);
    }
    /** Secenegi tanimlayan ana yol */
    private static String via(String option) { return option.split("\t", -1)[5]; }
    private void ask(final boolean quiet) {
        final Place g = goal; final boolean f = free; final int id = ++request;
        asked = here; askedAt = android.os.SystemClock.elapsedRealtime();
        if (!quiet) { options = new String[] { "Rota hesaplanıyor…" }; picked = -1; paintOptions(); }
        router.execute(() -> {
            if (id != request) return;
            final String r = Native.route(g.lat, g.lon, f, quiet);
            handler.post(() -> {
                if (id != request) { map.run(Native::clearRoute); return; }
                if (quiet && r.startsWith("!")) return;
                if (r.startsWith("!")) { options = new String[] { r.substring(1) }; picked = -1; if (r.startsWith("!Uygun")) voice.say("x_rota_yok"); }
                else {
                    String old = quiet && picked >= 0 ? via(options[picked]) : null;
                    options = r.split("\n"); picked = 0;
                    if (old != null) for (int i = 0; i < options.length; i++) if (via(options[i]).equals(old)) { picked = i; break; }
                    if (picked > 0) { final int k = picked; map.run(() -> Native.selectRoute(k, false)); }
                }
                paintOptions();
                map.requestRender();
                if (auto && picked >= 0 && state == State.ROUTE) { start(); return; }
                // Konum henuz yoksa birazdan yeniden dene
                if (r.startsWith("!Konum")) handler.postDelayed(() -> { if (id == request && state == State.ROUTE) ask(); }, 2000);
            });
        });
    }
    private void paintOptions() {
        // Kutucuk ikon yazi tipinden: eski Android'in kendi yazi tipinde yok.
        android.text.SpannableString box = new android.text.SpannableString((free ? "\ue834" : "\ue835") + "  Ücretli yollardan kaçın");
        box.setSpan(new Ui.IconSpan(ui.icons), 0, 1, 0);
        avoid.setText(box);
        go.setVisibility(picked >= 0 ? View.VISIBLE : View.GONE);
        routeList.removeAllViews();
        for (int i = 0; i < options.length; i++) {
            if (picked < 0) { TextView t = left(ui.label(a, 17, ui.medium)); t.setText(options[i]); t.setTextColor(ui.muted()); t.setPadding(0, ui.dp(14), 0, ui.dp(14)); routeList.addView(t); continue; }
            String[] o = options[i].split("\t", -1);
            final int k = i;
            LinearLayout l = column();
            l.setPadding(ui.dp(16), ui.dp(10), ui.dp(12), ui.dp(12));
            TextView t = left(ui.label(a, 20, ui.bold)), s = left(ui.label(a, 14, ui.medium));
            t.setText(duration(Float.parseFloat(o[1])) + "  ·  " + distance(Float.parseFloat(o[0]))); t.setTextColor(i == picked ? Ui.BLUE : ui.text());
            String info = o[5];
            if (o[2].equals("1")) info += (info.isEmpty() ? "" : "  ·  ") + "ücretli geçiş var";
            if (o[3].equals("1")) info += "  ·  feribot";
            if (!o[4].equals("0")) info = o[4] + " radar  ·  " + info;
            s.setText(info); s.setTextColor(ui.muted()); s.setSingleLine(true); s.setEllipsize(TextUtils.TruncateAt.END);
            l.addView(t); l.addView(s, below(-2, -2, 5));
            GradientDrawable g = new GradientDrawable(); g.setCornerRadius(ui.dp(16)); g.setColor(i == picked ? 0x1F1A73E8 : 0); if (i == picked) g.setStroke(ui.dp(2), Ui.BLUE);
            l.setBackgroundDrawable(g);
            l.setOnClickListener(v -> { picked = k; map.run(() -> Native.selectRoute(k, true)); paintOptions(); });
            routeList.addView(l, below(-1, -2, 4));
        }
    }
    private void start() {
        rerouting = arrived = auto = false;
        voice.hushed = false;
        if (host.hasCar() && goal != null) host.toCar(goal, true);
        turnIcon.setText(""); turnDistance.setText(""); turnRoad.setText(""); thenBox.setVisibility(View.GONE);
        map.run(Native::startNav);
        show(State.NAV);
    }

    // ---- surus ----
    /** Saniyede birkac kez cagrilir. */
    void update() {
        if (state != State.NAV) return;
        String n = Native.navState();
        if (n.isEmpty()) return;
        String[] s = n.split("\t", -1);
        voice.say(s[9]);
        if (arrived) return;
        if (s[7].equals("1")) {
            arrived = true;
            turnIcon.setText("\ue153"); turnDistance.setText("Ulaştınız"); turnRoad.setText(goal == null ? "" : goal.name); thenBox.setVisibility(View.GONE); limit.setVisibility(View.GONE);
            final int id = request;
            handler.postDelayed(() -> { if (state == State.NAV && id == request) { goal = null; map.run(Native::clearRoute); show(State.IDLE); } }, 12000);
            return;
        }
        boolean last = s[0].equals("hedef");
        turnIcon.setText(turn(s[0]));
        turnDistance.setText(distance(Float.parseFloat(s[1])));
        turnRoad.setText(rerouting ? "Rota yeniden hesaplanıyor…" : last && goal != null ? goal.name : s[0].startsWith("donel_") ? s[0].substring(6) + ". çıkış" + (s[2].isEmpty() ? "" : " · " + s[2]) : s[2]);
        thenBox.setVisibility(s[3].isEmpty() || last ? View.GONE : View.VISIBLE);
        if (!s[3].isEmpty()) thenIcon.setText(turn(s[3]));
        float sec = Float.parseFloat(s[5]);
        eta.setText(new SimpleDateFormat("HH:mm", Locale.US).format(new Date(System.currentTimeMillis() + (long) (sec * 1000))) + " varış");
        etaDetail.setText(duration(sec) + "  ·  " + distance(Float.parseFloat(s[4])));
        limit.setText(s[6]); limit.setVisibility(s[6].equals("0") ? View.GONE : View.VISIBLE);
        if (s[8].equals("1") && !rerouting && goal != null) {
            rerouting = true;
            final Place g = goal; final boolean f = free;
            router.execute(() -> { Native.reroute(g.lat, g.lon, f); handler.post(() -> rerouting = false); });
        }
    }
    private static String turn(String k) {
        switch (k) {
            case "sag": return "\uebab"; case "sol": return "\ueba6"; case "hafif_sag": return "\ueb9a"; case "hafif_sol": return "\ueba4"; case "keskin_sag": return "\uebaa"; case "keskin_sol": return "\ueba7";
            case "u": return "\ueba1"; case "sagda_kal": return "\uebac"; case "solda_kal": return "\ueba0"; case "cikis": return "\ueb96"; case "cikis_sol": return "\ueb9c"; case "katil": case "otoyol": return "\ueb98";
            case "feribot": return "\ue532"; case "hedef": return "\ue153"; default: return k.startsWith("donel_") ? "\ueba3" : "\ueb95";
        }
    }
    static String distance(float m) {
        if (m < 30) return Math.round(m / 5) * 5 + " m";
        if (m < 950) return Math.round(m / 10) * 10 + " m";
        return m < 9950 ? String.format(new Locale("tr"), "%.1f km", m / 1000) : Math.round(m / 1000) + " km";
    }
    static String duration(float s) { int m = Math.max(1, Math.round(s / 60)); return m < 60 ? m + " dk" : m / 60 + " sa " + (m % 60 == 0 ? "" : m % 60 + " dk"); }
}
