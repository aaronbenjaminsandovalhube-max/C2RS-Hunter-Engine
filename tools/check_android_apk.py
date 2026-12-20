#!/usr/bin/env python3
"""Checks a release APK holds only the app: no game or mod data (docs/DEVELOPMENT.md section 2).

    python3 -I tools/check_android_apk.py c2rs-vX.Y.Z-arm64.apk

The app is a manifest, its resource table, one dex (the launcher's Java
classes: its activity, the file picker and the update installer and provider),
the engine library and the signature. Anything else, or a library
that is not stored (Android maps it straight from the APK), fails.
"""
import sys
import zipfile

ALLOWED = {
    "AndroidManifest.xml",
    "resources.arsc",
    "classes.dex",
    "lib/arm64-v8a/libc2_android.so",
}
MAX_BYTES = 100 * 1024 * 1024


def problems(path):
    out = []
    with zipfile.ZipFile(path) as z:
        names = {i.filename for i in z.infolist() if not i.is_dir()}
        for n in sorted(names):
            if n not in ALLOWED and not n.startswith("META-INF/"):
                out.append(f"unexpected file in the APK: {n}")
        out += [f"missing: {n}" for n in sorted(ALLOWED - names)]
        lib = z.getinfo("lib/arm64-v8a/libc2_android.so") if "lib/arm64-v8a/libc2_android.so" in names else None
        if lib and lib.compress_type != zipfile.ZIP_STORED:
            out.append("the engine library must be stored, not compressed")
        if not any(n.startswith("META-INF/") and n.endswith((".RSA", ".EC", ".DSA")) for n in names):
            out.append("the APK is not signed (no META-INF signature block)")
    size = __import__("os").path.getsize(path)
    if size > MAX_BYTES:
        out.append(f"the APK is {size} bytes, over the {MAX_BYTES} limit")
    return out


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 2
    found = problems(argv[1])
    for p in found:
        print(f"error: {p}", file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
