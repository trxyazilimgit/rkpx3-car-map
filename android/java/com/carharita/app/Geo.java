package com.carharita.app;

import java.net.URLDecoder;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Paylasilan metin ve baglantilardan konum cikarir (geo:, Google Haritalar, WhatsApp). */
final class Geo {
    double lat, lon; boolean point;
    /** Yer adi ya da nokta yoksa aranacak metin */
    String text = "";
    /** Once acilmasi gereken kisa baglanti */
    String shortLink;

    private static final String N = "(-?\\d{1,3}(?:\\.\\d+)?)", C = N + "\\s*,\\s*\\+?" + N;
    private static final Pattern URL = Pattern.compile("(https?://\\S+|geo:\\S+|google\\.navigation:\\S+)");
    private static final Pattern PIN = Pattern.compile("!3d" + N + "!4d" + N), AT = Pattern.compile("/@" + C);
    private static final Pattern QUERY = Pattern.compile("[?&:](?:q|query|ll|daddr|destination|sll|center|markers)=([^&#]+)"), PLACE = Pattern.compile("/(?:place|search|dir/[^/]*)/([^/@?]+)");
    private static final Pattern GEO = Pattern.compile("^geo:" + C), LABEL = Pattern.compile("\\(([^)]*)\\)\\s*$"), PAIR = Pattern.compile("^(?:loc:)?\\s*" + C + "\\s*(?:\\(.*)?$");
    private static final Pattern PLAIN = Pattern.compile("(?<![\\d.])(-?\\d{1,2}\\.\\d{3,})\\s*,\\s*(-?\\d{1,3}\\.\\d{3,})(?![\\d.])");

    static Geo parse(String s) {
        Geo g = new Geo();
        if (s == null) return g;
        if (s.length() > 4000) s = s.substring(0, 4000);
        Matcher m = URL.matcher(s);
        String url = m.find() ? m.group(1) : null;
        String rest = (url == null ? s : s.replace(url, " ")).replaceAll("\\s+", " ").trim();
        if (url != null) g.link(url);
        if (!g.point && g.shortLink == null) { Matcher p = PLAIN.matcher(rest); if (p.find()) { g.set(p.group(1), p.group(2)); rest = ""; } }
        if (g.text.isEmpty()) g.text = rest.length() > 80 ? rest.substring(0, 80) : rest;
        g.text = g.text.replaceAll("[\\t\\n]", " ").trim();
        return g;
    }
    private void link(String u) {
        if (u.startsWith("https://consent.google.") && u.contains("continue=")) u = decode(u.replaceAll(".*[?&]continue=([^&]+).*", "$1"));
        String host = u.replaceFirst("^https?://([^/?#]+).*", "$1").toLowerCase();
        if (u.startsWith("http") && (host.equals("maps.app.goo.gl") || host.equals("goo.gl") || host.equals("g.co"))) { shortLink = u.replaceFirst("^http:", "https:"); return; }
        Matcher m = QUERY.matcher(u);
        String q = m.find() ? decode(m.group(1)) : "";
        Matcher l = LABEL.matcher(q);
        if (l.find()) text = l.group(1).trim();
        Matcher p = PAIR.matcher(q);
        if (p.find() && set(p.group(1), p.group(2))) return;
        Matcher n = PLACE.matcher(u);
        if (n.find()) { String t = decode(n.group(1)); Matcher c = PAIR.matcher(t); if (c.find() && set(c.group(1), c.group(2))) return; text = t; }
        else if (text.isEmpty()) text = q;
        if ((p = PIN.matcher(u)).find() && set(p.group(1), p.group(2))) return;
        if ((p = GEO.matcher(u)).find() && q.isEmpty() && set(p.group(1), p.group(2))) return;
        // geo:41.0,29.0?q=Adres : nokta sifir degilse gecerlidir
        if ((p = GEO.matcher(u)).find() && !p.group(1).matches("-?0(\\.0+)?") && set(p.group(1), p.group(2))) return;
        if ((p = AT.matcher(u)).find()) set(p.group(1), p.group(2));
    }
    private boolean set(String a, String b) {
        double x = Double.parseDouble(a), y = Double.parseDouble(b);
        if (Math.abs(x) > 85 || Math.abs(y) > 180 || x == 0 && y == 0) return false;
        lat = x; lon = y; point = true;
        return true;
    }
    private static String decode(String s) { try { return URLDecoder.decode(s, "UTF-8"); } catch (Exception e) { return s; } }
}
