package io.github.c2rs;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

/**
 * The system file picker (Storage Access Framework) for the launcher. The
 * launcher opens it with {@link #start}. The files chosen are copied into a
 * folder of the app's own, since the launcher works with paths, and the copies
 * come back through {@link LauncherActivity#nativePicked}. Copying runs on its
 * own thread: a file can be large.
 */
final class SafPicker {
    /** The request code the picker's answer is matched by. */
    private static final int REQUEST = 0x5AF;

    /** The folder the picks are copied to, set by {@link #start}. */
    private static String dest = "";
    /** The extensions a pick must have (lower case, no dot); none: any. */
    private static String[] exts = new String[0];

    private SafPicker() {
    }

    /**
     * Opens the system picker for one file.
     *
     * @param folder     where the chosen file is copied to
     * @param extensions the allowed extensions, comma-separated; empty: any
     */
    static void start(Activity activity, String folder, String extensions) {
        dest = folder;
        exts = extensions.isEmpty() ? new String[0] : extensions.split(",");
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        activity.startActivityForResult(intent, REQUEST);
    }

    /** The picker's answer, from the activity. */
    static void result(final Activity activity, int requestCode, int resultCode, final Intent data) {
        if (requestCode != REQUEST) {
            return;
        }
        if (resultCode != Activity.RESULT_OK || data == null) {
            // Cancelled: an empty answer, so the launcher forgets the request.
            LauncherActivity.nativePicked(new String[0], null);
            return;
        }
        final List<Uri> uris = uris(data);
        // Read here, on the activity's thread, so a later start() cannot change
        // them under the copy.
        final String folder = dest;
        final String[] kinds = exts;
        final ContentResolver resolver = activity.getContentResolver();
        new Thread(new Runnable() {
            @Override
            public void run() {
                String[] paths = new String[0];
                String error = null;
                try {
                    paths = copy(folder, kinds, resolver, uris);
                } catch (IOException e) {
                    error = "The file could not be copied: " + e.getMessage();
                } catch (SecurityException e) {
                    error = "Android did not let the launcher read that file.";
                } catch (Throwable e) {
                    // A provider can throw more than the above; the launcher still
                    // needs an answer, or the request waits forever.
                    error = "The file could not be copied.";
                }
                LauncherActivity.nativePicked(paths, error);
            }
        }).start();
    }

    /** The URIs picked: one, or several when the picker gives a clip. */
    private static List<Uri> uris(Intent data) {
        List<Uri> out = new ArrayList<>();
        if (data.getClipData() != null) {
            for (int i = 0; i < data.getClipData().getItemCount(); i++) {
                out.add(data.getClipData().getItemAt(i).getUri());
            }
        } else if (data.getData() != null) {
            out.add(data.getData());
        }
        return out;
    }

    /** Copies each picked file into the folder; returns the copies' paths. */
    private static String[] copy(String dest, String[] exts, ContentResolver resolver, List<Uri> uris)
            throws IOException {
        File folder = new File(dest);
        if (!folder.isDirectory() && !folder.mkdirs()) {
            throw new IOException("the app's folder is not writable");
        }
        List<String> paths = new ArrayList<>();
        for (Uri uri : uris) {
            String name = safeName(nameOf(resolver, uri));
            if (!allowed(name, exts)) {
                throw new IOException(wanted(exts));
            }
            File out = unused(folder, name);
            try (InputStream in = resolver.openInputStream(uri);
                 OutputStream os = new FileOutputStream(out)) {
                if (in == null) {
                    throw new IOException("the file is not open");
                }
                byte[] buf = new byte[1 << 16];
                for (int n = in.read(buf); n >= 0; n = in.read(buf)) {
                    os.write(buf, 0, n);
                }
            }
            paths.add(out.getAbsolutePath());
        }
        return paths.toArray(new String[0]);
    }

    /** The file's name as the provider gives it. */
    private static String nameOf(ContentResolver resolver, Uri uri) {
        try (Cursor c = resolver.query(uri, new String[] {OpenableColumns.DISPLAY_NAME},
                null, null, null)) {
            if (c != null && c.moveToFirst()) {
                String name = c.getString(0);
                if (name != null && !name.isEmpty()) {
                    return name;
                }
            }
        }
        String last = uri.getLastPathSegment();
        return last == null ? "pick" : last;
    }

    /** A file name with nothing a path could misread in it. */
    private static String safeName(String name) {
        String s = name.replaceAll("[^A-Za-z0-9._ -]", "_").trim();
        return s.isEmpty() || s.startsWith(".") ? "pick" + s : s;
    }

    private static boolean allowed(String name, String[] exts) {
        if (exts.length == 0) {
            return true;
        }
        String lower = name.toLowerCase(java.util.Locale.ROOT);
        for (String e : exts) {
            if (lower.endsWith("." + e)) {
                return true;
            }
        }
        return false;
    }

    private static String wanted(String[] exts) {
        StringBuilder sb = new StringBuilder("Pick a file ending in ");
        for (int i = 0; i < exts.length; i++) {
            sb.append(i == 0 ? "." : " or .").append(exts[i]);
        }
        return sb.append(".").toString();
    }

    /** A file in the folder with this name, numbered if the name is taken. */
    private static File unused(File folder, String name) {
        File f = new File(folder, name);
        int n = 2;
        while (f.exists()) {
            int dot = name.lastIndexOf('.');
            String base = dot > 0 ? name.substring(0, dot) : name;
            String ext = dot > 0 ? name.substring(dot) : "";
            f = new File(folder, base + "-" + n + ext);
            n++;
        }
        return f;
    }
}
