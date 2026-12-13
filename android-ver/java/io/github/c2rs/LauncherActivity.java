package io.github.c2rs;

/**
 * The launcher's activity. It is the platform's NativeActivity under a name of
 * its own: two components cannot share one class name, and the launcher runs
 * in a process of its own (AndroidManifest.xml). Everything it does is in
 * libc2_android.so (c2-android/src/lib.rs).
 */
public class LauncherActivity extends android.app.NativeActivity {
}
