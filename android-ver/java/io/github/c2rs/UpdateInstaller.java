package io.github.c2rs;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.content.pm.SigningInfo;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;

/**
 * The launcher's update install. The launcher downloads a release APK into
 * {@link #APK_DIR} in the app's internal files folder and checks it against
 * the release's SHA256SUMS; {@link #info} reads what Android says about it
 * and about the installed app, which the launcher compares
 * (c2-launcher src/update/apk_check.rs); {@link #install} hands it to the
 * system installer through {@link UpdateProvider}, and the installer asks the
 * player to confirm. Called from c2-launcher src/update/apk_install.rs.
 */
final class UpdateInstaller {
    /** The folder of the downloaded APK, in the app's internal files folder. */
    static final String APK_DIR = "update-apk";
    static final String APK_TYPE = "application/vnd.android.package-archive";

    private UpdateInstaller() {
    }

    /** Whether {@code name} is a plain APK file name, with no path in it. */
    static boolean isApkName(String name) {
        return name != null && name.matches("[A-Za-z0-9._-]+\\.apk") && !name.contains("..");
    }

    /**
     * What Android says about the APK at {@code apk}, or about the installed
     * app when it is null: package name, version code, the signers'
     * SHA-256 (hex, comma-separated) and the signer's rotation history
     * (the same, oldest first; empty without one). Null when Android cannot
     * read it.
     */
    static String[] info(Activity activity, String apk) {
        PackageManager pm = activity.getPackageManager();
        PackageInfo p = read(pm, activity.getPackageName(), apk, modernFlags());
        String[] signers = new String[] {"", ""};
        if (p != null && Build.VERSION.SDK_INT >= 28) {
            signers = signing(p);
        }
        if (signers[0].isEmpty()) {
            // Before Android 9, and where an archive's SigningInfo is not
            // filled in, the older field still names the signers.
            PackageInfo old = read(pm, activity.getPackageName(), apk, legacyFlags());
            if (old != null) {
                p = p == null ? old : p;
                signers = new String[] {legacySigners(old), ""};
            }
        }
        if (p == null) {
            return null;
        }
        return new String[] {p.packageName, String.valueOf(versionCode(p)), signers[0], signers[1]};
    }

    /** Whether the player has let this app install apps (Android 8+). */
    static boolean canInstall(Activity activity) {
        return Build.VERSION.SDK_INT < 26 || activity.getPackageManager().canRequestPackageInstalls();
    }

    /** Opens the setting that lets this app install apps. */
    static void openInstallSettings(Activity activity) {
        Intent intent = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.parse("package:" + activity.getPackageName()));
        activity.startActivity(intent);
    }

    /**
     * Opens the system installer on the downloaded APK {@code name} in
     * {@link #APK_DIR}, read through {@link UpdateProvider} with a one-off
     * read grant. The installer asks the player to confirm.
     */
    static void install(Activity activity, String name) {
        if (!isApkName(name)) {
            throw new IllegalArgumentException("not an APK name");
        }
        Uri uri = new Uri.Builder()
                .scheme("content")
                .authority(activity.getPackageName() + UpdateProvider.AUTHORITY_SUFFIX)
                .appendPath(name)
                .build();
        Intent intent = new Intent(Intent.ACTION_VIEW);
        intent.setDataAndType(uri, APK_TYPE);
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        activity.startActivity(intent);
    }

    private static PackageInfo read(PackageManager pm, String self, String apk, int flags) {
        if (apk != null) {
            return pm.getPackageArchiveInfo(apk, flags);
        }
        try {
            return pm.getPackageInfo(self, flags);
        } catch (PackageManager.NameNotFoundException e) {
            return null;
        }
    }

    private static int modernFlags() {
        return Build.VERSION.SDK_INT >= 28 ? PackageManager.GET_SIGNING_CERTIFICATES : 0;
    }

    @SuppressWarnings("deprecation")
    private static int legacyFlags() {
        return PackageManager.GET_SIGNATURES;
    }

    /** Signers and rotation history from Android 9's SigningInfo. */
    private static String[] signing(PackageInfo p) {
        SigningInfo s = p.signingInfo;
        if (s == null) {
            return new String[] {"", ""};
        }
        String signers = digests(s.getApkContentsSigners());
        String lineage = s.hasMultipleSigners() ? "" : digests(s.getSigningCertificateHistory());
        return new String[] {signers, lineage};
    }

    @SuppressWarnings("deprecation")
    private static String legacySigners(PackageInfo p) {
        return digests(p.signatures);
    }

    @SuppressWarnings("deprecation")
    private static long versionCode(PackageInfo p) {
        return Build.VERSION.SDK_INT >= 28 ? p.getLongVersionCode() : p.versionCode;
    }

    /** Each certificate's SHA-256 in hex, comma-separated. */
    private static String digests(Signature[] sigs) {
        if (sigs == null) {
            return "";
        }
        StringBuilder sb = new StringBuilder();
        for (Signature sig : sigs) {
            if (sig == null) {
                continue;
            }
            if (sb.length() > 0) {
                sb.append(',');
            }
            sb.append(sha256(sig.toByteArray()));
        }
        return sb.toString();
    }

    private static String sha256(byte[] data) {
        try {
            byte[] d = MessageDigest.getInstance("SHA-256").digest(data);
            StringBuilder sb = new StringBuilder(d.length * 2);
            for (byte b : d) {
                sb.append(Character.forDigit((b >> 4) & 0xf, 16)).append(Character.forDigit(b & 0xf, 16));
            }
            return sb.toString();
        } catch (NoSuchAlgorithmException e) {
            // Every Android has SHA-256; an empty digest is refused upstream.
            return "";
        }
    }
}
