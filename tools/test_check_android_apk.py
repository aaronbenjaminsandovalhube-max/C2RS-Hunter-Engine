import os
import tempfile
import unittest
import zipfile

import check_android_apk as check


def make(files, stored=("lib/arm64-v8a/libc2_android.so",)):
    d = tempfile.mkdtemp()
    p = os.path.join(d, "t.apk")
    with zipfile.ZipFile(p, "w") as z:
        for n in files:
            z.writestr(n, b"x", compress_type=zipfile.ZIP_STORED if n in stored else zipfile.ZIP_DEFLATED)
    return p


GOOD = [
    "AndroidManifest.xml",
    "resources.arsc",
    "classes.dex",
    "lib/arm64-v8a/libc2_android.so",
    "META-INF/KEY.SF",
    "META-INF/KEY.RSA",
]


class CheckAndroidApk(unittest.TestCase):
    def test_the_app_alone_passes(self):
        self.assertEqual(check.problems(make(GOOD)), [])

    def test_game_data_is_refused(self):
        found = check.problems(make(GOOD + ["assets/game/HUNTDAT/AREA1.MAP"]))
        self.assertTrue(any("unexpected" in p for p in found))

    def test_an_unsigned_or_compressed_library_is_refused(self):
        self.assertTrue(any("signed" in p for p in check.problems(make(GOOD[:4]))))
        self.assertTrue(any("stored" in p for p in check.problems(make(GOOD, stored=()))))


if __name__ == "__main__":
    unittest.main()
