package com.carharita.app;

import java.io.*;

/** Bilgisayarda calisir: java -cp ... com.carharita.app.LinkTest */
final class LinkTest {
    static void eq(Object a, Object b) { if (!a.equals(b)) throw new AssertionError(a + " != " + b); }
    static void geo(String s, double lat, double lon, String text) {
        Geo g = Geo.parse(s);
        if (!g.point || Math.abs(g.lat - lat) > 1e-6 || Math.abs(g.lon - lon) > 1e-6 || !g.text.equals(text)) throw new AssertionError(s + " -> " + g.point + " " + g.lat + "," + g.lon + " '" + g.text + "'");
    }
    static void query(String s, String text) { Geo g = Geo.parse(s); eq(g.point, false); eq(g.text, text); }
    public static void main(String[] a) throws Exception {
        geo("geo:41.0082,28.9784?q=41.0082,28.9784(Ayasofya)", 41.0082, 28.9784, "Ayasofya");
        geo("geo:0,0?q=39.92,32.85(An%C4%B1tkabir)", 39.92, 32.85, "Anıtkabir");
        geo("geo:41.5,29.5?z=16", 41.5, 29.5, "");
        geo("https://maps.google.com/?q=41.0082,28.9784", 41.0082, 28.9784, "");
        geo("https://maps.google.com/maps?q=41.0082%2C28.9784&z=17&hl=tr", 41.0082, 28.9784, "");
        geo("https://www.google.com/maps/place/Galata+Kulesi/@41.02,28.97,17z/data=!3m1!4b1!4m6!3d41.0256!4d28.9741", 41.0256, 28.9741, "Galata Kulesi");
        geo("https://www.google.com/maps/search/?api=1&query=41.1,29.1", 41.1, 29.1, "");
        geo("https://www.google.com/maps/search/41.1,+29.1?entry=tts", 41.1, 29.1, "");
        geo("https://consent.google.com/m?continue=https://www.google.com/maps/place/X/%4041.5,29.5,17z&gl=TR", 41.5, 29.5, "X");
        geo("google.navigation:q=41.0,29.0", 41, 29, "");
        geo("Buradayız 41.01234, 28.97654", 41.01234, 28.97654, "");
        query("geo:0,0?q=Ba%C4%9Fdat+Caddesi+12", "Bağdat Caddesi 12");
        query("Atatürk Caddesi 5 Kadıköy", "Atatürk Caddesi 5 Kadıköy");
        eq(Geo.parse("Kafe https://maps.app.goo.gl/AbC?g_st=aw").shortLink, "https://maps.app.goo.gl/AbC?g_st=aw");
        eq(Geo.parse("https://maps.app.goo.gl.kotu.com/x").shortLink == null, true);
        query("geo:999,999", "");

        PipedInputStream p1 = new PipedInputStream(8192), p2 = new PipedInputStream(8192);
        final DataOutputStream o1 = new DataOutputStream(new PipedOutputStream(p1)), o2 = new DataOutputStream(new PipedOutputStream(p2));
        final Secure[] r = new Secure[1];
        Thread t = new Thread(() -> { try { r[0] = Secure.answer(new DataInputStream(p1), o2); } catch (Exception e) { e.printStackTrace(); } });
        t.start();
        Secure s = Secure.ask(new DataInputStream(p2), o1);
        t.join();
        eq(s.code, r[0].code); eq(java.util.Arrays.equals(s.secret, r[0].secret), true);
        byte[] n = Secure.random(16), c = Secure.context(n, 'q'), d = Secure.seal(s.secret, c, "{\"ad\":\"Söğütlüçeşme\"}");
        eq(Secure.open(s.secret, c, d), "{\"ad\":\"Söğütlüçeşme\"}");
        for (int i = 0; i < d.length; i++) { d[i] ^= 1; try { Secure.open(s.secret, c, d); throw new AssertionError("bozuk mesaj kabul edildi " + i); } catch (java.security.GeneralSecurityException ok) { } d[i] ^= 1; }
        try { Secure.open(s.secret, Secure.context(Secure.random(16), 'q'), d); throw new AssertionError("tekrar kabul edildi"); } catch (java.security.GeneralSecurityException ok) { }
        System.out.println("tamam");
    }
}
