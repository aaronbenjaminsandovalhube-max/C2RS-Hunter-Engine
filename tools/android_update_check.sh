#!/usr/bin/env bash
# The Android update-over-previous-release check (docs/RELEASING.md, Android app, step 2):
# installs the previous release APK, notes the files in the app's folder
# (Android/data/io.github.c2rs/files/: saves, instances, add-ons), installs the new APK over
# it without uninstalling, and checks every file is still there with its size.
#
#   tools/android_update_check.sh [--dry-run] PREVIOUS.apk NEW.apk
#
# Before touching the phone it checks the two files: the same package, a higher version code
# in NEW, and the same signing certificate (needs aapt2 and apksigner from the Android SDK's
# build-tools; skipped with a note when they are missing). --dry-run does only that and prints
# the adb commands it would run. Nothing is ever uninstalled: an uninstall deletes the saves.
# A phone with a newer build than PREVIOUS refuses the first install; the script stops there.
# The app is not started. Needs adb (PATH or $ANDROID_HOME/platform-tools) and one device.
set -euo pipefail

PKG=io.github.c2rs
FILES=/sdcard/Android/data/$PKG/files
MARKER=update-check-marker.txt

usage() {
    sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
}

DRY=0
ARGS=()
for a in "$@"; do
    case "$a" in
        -h | --help) usage; exit 0 ;;
        -n | --dry-run) DRY=1 ;;
        -*) echo "unknown option: $a" >&2; usage >&2; exit 2 ;;
        *) ARGS+=("$a") ;;
    esac
done
[[ ${#ARGS[@]} -eq 2 ]] || { usage >&2; exit 2; }
OLD="${ARGS[0]}"
NEW="${ARGS[1]}"
for f in "$OLD" "$NEW"; do
    [[ -f "$f" ]] || { echo "no such APK: $f" >&2; exit 2; }
done

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
# shellcheck disable=SC2012 # SDK folder names are plain version numbers
BT="$(ls -d "$SDK"/build-tools/* 2>/dev/null | sort -V | tail -1 || true)"
tool() { # an SDK tool by name: build-tools first, then PATH
    if [[ -n "$BT" && -x "$BT/$1" ]]; then echo "$BT/$1"; else command -v "$1" || true; fi
}
AAPT2="$(tool aapt2)"
APKSIGNER="$(tool apksigner)"

fail() { echo "FAIL: $*" >&2; exit 1; }

# --- The two files, before the phone -------------------------------------------------------
badging() { "$AAPT2" dump badging "$1" 2>/dev/null | sed -n '1p'; }
field() { sed -n "s/.* $1='\([^']*\)'.*/\1/p"; }
if [[ -n "$AAPT2" ]]; then
    old_b="$(badging "$OLD")"
    new_b="$(badging "$NEW")"
    [[ -n "$old_b" && -n "$new_b" ]] || fail "aapt2 could not read one of the APKs"
    old_pkg="$(field name <<<"$old_b")"
    new_pkg="$(field name <<<"$new_b")"
    old_code="$(field versionCode <<<"$old_b")"
    new_code="$(field versionCode <<<"$new_b")"
    [[ "$old_pkg" == "$PKG" && "$new_pkg" == "$PKG" ]] \
        || fail "package names: previous $old_pkg, new $new_pkg; both must be $PKG"
    ((new_code > old_code)) || fail "version code $new_code is not higher than the previous $old_code"
    echo "ok: $PKG, version code $old_code -> $new_code"
else
    echo "note: no aapt2; package and version code not checked before the install"
fi
if [[ -n "$APKSIGNER" ]]; then
    certs() { "$APKSIGNER" verify --print-certs "$1" 2>/dev/null | sed -n 's/.*certificate SHA-256 digest: //p' | sort; }
    old_c="$(certs "$OLD")"
    new_c="$(certs "$NEW")"
    [[ -n "$old_c" ]] || fail "apksigner found no signer in $OLD"
    [[ "$old_c" == "$new_c" ]] || fail "the two APKs are signed with different keys; Android would refuse the update"
    echo "ok: both signed with the same certificate"
else
    echo "note: no apksigner; the signers were not compared before the install"
fi

# --- The phone -----------------------------------------------------------------------------
ADB="$(command -v adb || true)"
[[ -z "$ADB" && -x "$SDK/platform-tools/adb" ]] && ADB="$SDK/platform-tools/adb"
if ((DRY)); then
    adb_show="${ADB:-adb}"
    cat <<EOF
dry run: the phone is not touched. These would run:
  $adb_show install -r "$OLD"
  $adb_show shell mkdir -p $FILES; write $FILES/$MARKER
  $adb_show shell 'cd $FILES && find . -type f ...'   (list with sizes, logs and tmp/ left out)
  $adb_show install -r "$NEW"                           (no uninstall)
  compare the list, read $FILES/$MARKER, check versionCode in dumpsys package $PKG
  $adb_show shell rm $FILES/$MARKER
EOF
    exit 0
fi
[[ -n "$ADB" ]] || fail "no adb on PATH or in \$ANDROID_HOME/platform-tools"
[[ "$("$ADB" get-state 2>/dev/null)" == device ]] || fail "no device on adb (exactly one, authorised)"

listing() {
    "$ADB" shell "cd $FILES 2>/dev/null && find . -type f ! -path './tmp/*' ! -name '*.log' \
        -exec stat -c '%s %n' {} + 2>/dev/null | sort" | tr -d '\r'
}
installed_code() {
    "$ADB" shell dumpsys package "$PKG" | tr -d '\r' | sed -n 's/.*versionCode=\([0-9]*\).*/\1/p' | head -1
}

echo "installing the previous APK..."
"$ADB" install -r "$OLD" || fail "the previous APK did not install (a newer build on the phone? uninstalling would delete its saves: use another phone)"
token="update-check $(date +%s)-$RANDOM"
"$ADB" shell "mkdir -p $FILES && echo '$token' > $FILES/$MARKER" || fail "could not write in $FILES"
before="$(listing)"
count="$(grep -c . <<<"$before" || true)"
echo "noted $count files in the app's folder"

echo "installing the new APK over it (no uninstall)..."
"$ADB" install -r "$NEW" || fail "the new APK did not install over the previous one"

after="$(listing)"
missing="$(comm -23 <(sort <<<"$before") <(sort <<<"$after"))"
[[ -z "$missing" ]] || fail "files gone or changed in size after the update:
$missing"
[[ "$("$ADB" shell cat "$FILES/$MARKER" | tr -d '\r')" == "$token" ]] || fail "the marker file changed"
code="$(installed_code)"
if [[ -n "$AAPT2" ]]; then
    [[ "$code" == "$new_code" ]] || fail "the phone reports version code $code, not $new_code"
fi
"$ADB" shell rm -f "$FILES/$MARKER"
echo "PASS: the update installed over the previous release (version code $code); all $count files are still there"
