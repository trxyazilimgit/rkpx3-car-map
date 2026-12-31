package com.carharita.app;

import android.content.Context;
import java.io.File;
import java.util.ArrayList;
import java.util.List;

/** turkiye.chm dosyasini uygulama klasoru, ortak depolama ve USB/SD kartta arar. */
final class MapFile {
    static final String NAME = "turkiye.chm";

    static List<File> candidates(Context c) {
        List<File> dirs = new ArrayList<>();
        for (File f : c.getExternalFilesDirs(null)) if (f != null) dirs.add(f);
        dirs.add(c.getFilesDir());
        List<File> roots = new ArrayList<>();
        roots.add(android.os.Environment.getExternalStorageDirectory());
        for (String p : new String[] { "/mnt", "/storage", "/mnt/media_rw", "/mnt/usb_storage" }) {
            File[] l = new File(p).listFiles();
            if (l != null) for (File f : l) if (f.isDirectory()) roots.add(f);
        }
        for (File r : roots) { dirs.add(new File(r, "carHarita")); dirs.add(r); }
        List<File> out = new ArrayList<>();
        for (File f : dirs) { File m = new File(f, NAME); if (m.isFile() && m.canRead()) out.add(m); }
        return out;
    }
    private MapFile() {}
}
