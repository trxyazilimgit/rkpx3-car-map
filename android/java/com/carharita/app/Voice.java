package com.carharita.app;

import android.content.Context;
import android.content.res.AssetFileDescriptor;
import android.media.AudioManager;
import android.media.MediaPlayer;
import java.util.ArrayDeque;

/** Hazir ses kayitlarini sirayla calar; bu sirada muzigi kisar. */
@SuppressWarnings("deprecation")
final class Voice {
    private final Context c;
    private final AudioManager audio;
    private final ArrayDeque<String> queue = new ArrayDeque<>();
    private MediaPlayer player;
    boolean muted, hushed;

    Voice(Context c) { this.c = c; audio = (AudioManager) c.getSystemService(Context.AUDIO_SERVICE); }

    void say(String clips) {
        if (muted || hushed || clips.isEmpty()) return;
        // Gecikmis uyarilar birikmesin.
        if (queue.size() > 6) queue.clear();
        for (String s : clips.split(",")) queue.add(s);
        if (player == null) { audio.requestAudioFocus(null, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK); next(); }
    }
    private void next() {
        String s = queue.poll();
        if (s == null) { audio.abandonAudioFocus(null); return; }
        MediaPlayer p = new MediaPlayer();
        try {
            AssetFileDescriptor f = c.getAssets().openFd("ses/" + s + ".mp3");
            p.setAudioStreamType(AudioManager.STREAM_MUSIC);
            p.setDataSource(f.getFileDescriptor(), f.getStartOffset(), f.getLength());
            f.close();
            p.setOnCompletionListener(x -> { android.util.Log.d("carHarita", "ses bitti: " + s + " " + x.getDuration() + " ms"); x.release(); player = null; next(); });
            p.setOnErrorListener((x, a, b) -> { android.util.Log.w("carHarita", "ses hatasi " + a + "/" + b); x.release(); player = null; next(); return true; });
            p.prepare();
            p.start();
            player = p;
        } catch (Exception e) { android.util.Log.w("carHarita", "ses calinamadi: " + s, e); p.release(); player = null; next(); }
    }
    void stop() { queue.clear(); if (player != null) { player.release(); player = null; audio.abandonAudioFocus(null); } }
}
