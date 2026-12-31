package com.carharita.app;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.security.GeneralSecurityException;
import java.security.KeyFactory;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.security.spec.X509EncodedKeySpec;
import java.util.Arrays;
import javax.crypto.Cipher;
import javax.crypto.KeyAgreement;
import javax.crypto.Mac;
import javax.crypto.spec.IvParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/** Eslesme (ECDH + ekranda karsilastirilan kod) ve sifreli mesaj. Android 4.4'te de bulunan algoritmalar. */
final class Secure {
    static final SecureRandom RANDOM = new SecureRandom();
    final byte[] secret; final String code;
    private Secure(byte[] s, String c) { secret = s; code = c; }

    static byte[] random(int n) { byte[] b = new byte[n]; RANDOM.nextBytes(b); return b; }
    static void put(DataOutputStream o, byte[] b) throws IOException { o.writeInt(b.length); o.write(b); o.flush(); }
    static byte[] get(DataInputStream i) throws IOException {
        int n = i.readInt();
        if (n < 0 || n > 16384) throw new IOException("boyut");
        byte[] b = new byte[n];
        i.readFully(b);
        return b;
    }
    private static byte[] sha(byte[]... p) throws GeneralSecurityException { MessageDigest d = MessageDigest.getInstance("SHA-256"); for (byte[] x : p) d.update(x); return d.digest(); }
    static byte[] mac(byte[] key, byte[]... p) throws GeneralSecurityException { Mac m = Mac.getInstance("HmacSHA256"); m.init(new SecretKeySpec(key, "HmacSHA256")); for (byte[] x : p) m.update(x); return m.doFinal(); }
    private static KeyPair pair() throws GeneralSecurityException { KeyPairGenerator g = KeyPairGenerator.getInstance("EC"); g.initialize(256); return g.generateKeyPair(); }

    /** Isteyen once anahtarinin ozetini yollar; araya giren biri kodu tutturacak anahtar deneyemez. */
    static Secure ask(DataInputStream in, DataOutputStream out) throws IOException, GeneralSecurityException {
        KeyPair k = pair();
        byte[] mine = k.getPublic().getEncoded();
        put(out, sha(mine));
        byte[] other = get(in);
        put(out, mine);
        return agree(k, other, mine, other);
    }
    static Secure answer(DataInputStream in, DataOutputStream out) throws IOException, GeneralSecurityException {
        KeyPair k = pair();
        byte[] mine = k.getPublic().getEncoded(), promise = get(in);
        put(out, mine);
        byte[] other = get(in);
        if (!MessageDigest.isEqual(promise, sha(other))) throw new GeneralSecurityException("anahtar uyusmuyor");
        return agree(k, other, other, mine);
    }
    private static Secure agree(KeyPair k, byte[] other, byte[] a, byte[] b) throws GeneralSecurityException {
        KeyAgreement g = KeyAgreement.getInstance("ECDH");
        g.init(k.getPrivate());
        g.doPhase(KeyFactory.getInstance("EC").generatePublic(new X509EncodedKeySpec(other)), true);
        byte[] s = sha(g.generateSecret(), a, b), c = mac(s, "kod".getBytes());
        int n = ((c[0] & 127) << 24 | (c[1] & 255) << 16 | (c[2] & 255) << 8 | c[3] & 255) % 1000000;
        return new Secure(mac(s, "anahtar".getBytes()), String.format(java.util.Locale.US, "%06d", n));
    }

    /** context: tek kullanimlik sayi + yon; eski mesaj tekrar gonderilemez. */
    static byte[] seal(byte[] key, byte[] context, String text) throws GeneralSecurityException, IOException {
        byte[] iv = random(16);
        Cipher c = Cipher.getInstance("AES/CBC/PKCS5Padding");
        c.init(Cipher.ENCRYPT_MODE, new SecretKeySpec(mac(key, "sifre".getBytes()), "AES"), new IvParameterSpec(iv));
        byte[] body = c.doFinal(text.getBytes("UTF-8")), tag = mac(mac(key, "imza".getBytes()), context, iv, body), r = new byte[48 + body.length];
        System.arraycopy(iv, 0, r, 0, 16); System.arraycopy(tag, 0, r, 16, 32); System.arraycopy(body, 0, r, 48, body.length);
        return r;
    }
    static String open(byte[] key, byte[] context, byte[] d) throws GeneralSecurityException, IOException {
        if (d.length < 64) throw new GeneralSecurityException("kisa");
        byte[] iv = Arrays.copyOf(d, 16), tag = Arrays.copyOfRange(d, 16, 48), body = Arrays.copyOfRange(d, 48, d.length);
        if (!MessageDigest.isEqual(tag, mac(mac(key, "imza".getBytes()), context, iv, body))) throw new GeneralSecurityException("imza");
        Cipher c = Cipher.getInstance("AES/CBC/PKCS5Padding");
        c.init(Cipher.DECRYPT_MODE, new SecretKeySpec(mac(key, "sifre".getBytes()), "AES"), new IvParameterSpec(iv));
        return new String(c.doFinal(body), "UTF-8");
    }
    static byte[] context(byte[] nonce, char way) { byte[] r = Arrays.copyOf(nonce, nonce.length + 1); r[nonce.length] = (byte) way; return r; }
}
