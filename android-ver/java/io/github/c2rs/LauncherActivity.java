package io.github.c2rs;

import android.content.Intent;

/**
 * The launcher's activity. It is the platform's NativeActivity under a name of
 * its own: two components cannot share one class name, and the launcher runs
 * in a process of its own (AndroidManifest.xml). Everything it does is in
 * libc2_android.so (c2-android/src/lib.rs); the system file picker's copies
 * are made by {@link SafPicker}, and an update is handed to the system
 * installer by {@link UpdateInstaller}.
 */
public class LauncherActivity extends android.app.NativeActivity {

    /**
     * The system file picker's answer: the paths of the files copied (none
     * when cancelled), or why they could not be. Implemented in
     * c2-android/src/lib.rs.
     */
    static native void nativePicked(String[] paths, String error);

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        SafPicker.result(this, requestCode, resultCode, data);
    }
}
