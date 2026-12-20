package io.github.c2rs;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;
import java.util.List;

/**
 * Serves the downloaded update APK to the system installer, read only:
 * {@code content://<package>.update/<name>.apk} is the file {@code name} in
 * {@link UpdateInstaller#APK_DIR} of the app's internal files folder, and
 * nothing else. Not exported: the installer reads it only with the grant
 * {@link UpdateInstaller#install} gives it (AndroidManifest.xml).
 */
public final class UpdateProvider extends ContentProvider {
    /** The provider's authority is the package name and this. */
    static final String AUTHORITY_SUFFIX = ".update";

    @Override
    public boolean onCreate() {
        return true;
    }

    /** The APK a URI names; anything else is not found. */
    private File apk(Uri uri) throws FileNotFoundException {
        List<String> path = uri.getPathSegments();
        if (getContext() == null || path.size() != 1 || !UpdateInstaller.isApkName(path.get(0))) {
            throw new FileNotFoundException("no such update");
        }
        File dir = new File(getContext().getFilesDir(), UpdateInstaller.APK_DIR);
        File file = new File(dir, path.get(0));
        if (!file.isFile()) {
            throw new FileNotFoundException("no such update");
        }
        return file;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!"r".equals(mode)) {
            throw new SecurityException("the update is read only");
        }
        return ParcelFileDescriptor.open(apk(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri uri) {
        return UpdateInstaller.APK_TYPE;
    }

    /** The name and size, which an installer may ask for. */
    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] args, String order) {
        File file;
        try {
            file = apk(uri);
        } catch (FileNotFoundException e) {
            return null;
        }
        String[] cols = projection != null ? projection
                : new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        Object[] row = new Object[cols.length];
        for (int i = 0; i < cols.length; i++) {
            if (OpenableColumns.DISPLAY_NAME.equals(cols[i])) {
                row[i] = file.getName();
            } else if (OpenableColumns.SIZE.equals(cols[i])) {
                row[i] = file.length();
            }
        }
        MatrixCursor c = new MatrixCursor(cols, 1);
        c.addRow(row);
        return c;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException("read only");
    }

    @Override
    public int delete(Uri uri, String selection, String[] args) {
        throw new UnsupportedOperationException("read only");
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] args) {
        throw new UnsupportedOperationException("read only");
    }
}
