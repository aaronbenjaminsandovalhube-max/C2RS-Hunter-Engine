# Releasing

1. Choose a stable revision. Update the PC, 3DS and Android workspace versions and both Android manifests
   (`AndroidManifest.xml` and `AndroidManifest.instance.xml`) versionName/versionCode together. Update local package versions in all four
   lockfiles, including `wiiu-ver/perf-probe/Cargo.lock`. Keep dependency versions unchanged
   unless an update is part of the release.
2. Add a dated entry to the root `CHANGELOG.md`, notes in
   `docs/releases/vX.Y.Z.md`, a row in the [version history](releases/README.md),
   and update `docs/ROADMAP.md` and README links/status.
   Describe platform evidence and unresolved limits explicitly.
3. With the [release toolchain](#release-toolchain), run PC workspace formatting,
   Clippy with warnings denied, and locked tests; portable core/VFS checks; host
   cooker tests; release builds for the PC, launcher and cooker; and the portable
   Wii U C tests. Commands are documented in CI and
   [SECURITY-HARDENING.md](SECURITY-HARDENING.md).
4. Commit the release preparation and push it to `main`; a pull request runs the
   same workflows beforehand, and pushes to other branches run none. Require the
   CI, Windows and Audit workflows to pass for the exact revision to be tagged.
   Review any untested hardware/runtime paths in the notes. Never include game/mod
   assets, private logs or machine identifiers.
5. Only then create an annotated `vX.Y.Z` tag on that validated revision, push the
   tag, and publish GitHub release notes from the versioned Markdown file. A fix
   after validation is a new revision: validate it before tagging. Verify the
   remote tag target and release page. Attach the validated `windows.zip`, `linux.tar` and `c2rs-vX.Y.Z-arm64.apk` to every
   release, including prereleases. Follow the bundle validation below.

## Android app

The release app is the launcher (the app's icon) and the game, two activities of one package,
`io.github.c2rs` (`android-ver/AndroidManifest.xml`). `release-bundles.yml` builds it with
`android-ver/build-apk.sh` on the pinned Rust and the runner's NDK and JDK, signs it with the
release key, and uploads `c2rs-vX.Y.Z-arm64.apk`. `tools/check_android_apk.py` refuses an APK
holding anything but the manifest, resources, one dex, the engine library and a signature
(no game or mod data), an unstored library, an unsigned APK or one over 100 MiB.

**The release key is a repository secret, never a file in the tree.** The job needs
`C2RS_KEYSTORE_B64` (the keystore file, base64), `C2RS_KEYSTORE_PASSWORD`, `C2RS_KEY_ALIAS` and,
if the key has its own password, `C2RS_KEY_PASSWORD`. Store them as secrets of a GitHub Environment named `android-release` with required reviewers (the
job names it, so a manual run from any other branch also needs approval). It decodes the keystore
into a private (`chmod 700`) folder in the runner's temporary area, removes it when the step ends
(and again in an `always()` step), and fails when the secret is missing. Make the
key once (`keytool -genkeypair -keystore c2rs-release.jks -alias c2rs -keyalg RSA -keysize 4096
-validity 36500`), keep two offline copies and the passwords in a password manager, and store it
as the secrets. **A phone updates the app in place only when the new APK has the same key**; with
another key the old app must be uninstalled first, which deletes its saves. Losing the key ends
in-place updates for everyone. The first release APK signed with it cannot update an app that was
installed from a debug-signed local build. Local builds keep using the debug key
(`~/.android/debug.keystore`) and are never attached to a release.

**The app updates itself through the system installer.** In the launcher, Settings > Updates >
**Check for updates now** reads the latest GitHub release; a Yes downloads its APK into the app's
internal storage (`files/update-apk/`, not the shared `Android/data/` folder) and checks it against
the release's `SHA256SUMS`. Before the installer opens, the launcher reads the APK's package name,
version code and signing certificates with `PackageManager.getPackageArchiveInfo` and compares them
with the installed app (`c2-launcher` `update/apk_check.rs`). It refuses, saying which, an APK of
another package, one whose version code is not higher, one with no readable signature, one
signed with another key (a v3 key rotation whose lineage holds the installed key is accepted), and
any update when the installed app's signer cannot be read.
**Install** then hands the APK to the system installer through the app's own read-only provider
(`UpdateProvider`, `content://io.github.c2rs.update/<apk>`, not exported, a one-off read grant),
which needs `REQUEST_INSTALL_PACKAGES`. The installer asks the player to confirm; the first time,
Android asks them to allow installs from C2RS, and the launcher opens that setting. Nothing installs
silently. So each release's `versionCode` must be higher than the last (step 1 above).

Validate the attached APK before publishing, on a phone with no earlier c2rs build and then on
one that has the previous release:

1. Install it (`adb install` with the file from the workflow artifact, or copy it over); the
   app's icon opens the launcher, not the game. Check the signer: `apksigner verify --print-certs`
   shows the release key's certificate, and it is the same one as the previous release's.
2. Update over the previous release without uninstalling: it installs, and the saves and
   instances under `Android/data/io.github.c2rs/files/` are still there.
   `tools/android_update_check.sh PREVIOUS.apk NEW.apk` does this over adb: it first refuses a pair
   with another package, a version code that is not higher or another signer, then installs the
   previous APK, notes the files in that folder, installs the new one over it and checks each is
   still there with its size. It never uninstalls; `--dry-run` checks the two files and prints the
   adb commands, and touches no phone.
3. Check touch scrolling through a long instance list and a long add-on list, and a tap on every
   control being reachable with a finger.
4. Open Settings and a text field: the soft keyboard appears, text can be typed and deleted, and
   the page is not hidden behind it.
5. With no game installed, **Get a game from the PC** opens the download screen; with one, **Play
   the installed game** starts it. Play an instance from the list: the game opens, Back or quit
   returns to the launcher.
6. The launcher has no Build, 3DS, Wii U, Windows, VR, tools-folder or LAN-sharing entries and no
   weapon hands editor.
7. After publishing (the app reads only the latest release): on a phone with the previous release,
   Settings > Updates > Check for updates now offers the new version; Yes downloads and checks it, Install
   opens Android's installer (after the "install unknown apps" setting the first time), and the
   confirmed update keeps the saves and instances.

## Release toolchain

CI, Windows and the release bundles use one exact Rust version, `RELEASE_RUST` in
`ci.yml`, `windows.yml` and `release-bundles.yml`
(`tools/test_release_toolchain.py` keeps them equal). The daily Parity workflow
tests and lints with the newest stable Rust, as notice of what the next version
will report. Move the pin in its own commit, between releases, and require the
workflows to pass with it. The minimum supported version (`rust-version`) and the
3DS nightly are separate.

Continue development under `Unreleased`; keep each release's notes and changelog
entry as its historical record.

## Desktop bundles

`release-bundles.yml` builds the exact release tag on Windows x64 (static MSVC
runtime) and Ubuntu 22.04 x64. It includes the launcher, PC/VR engines, cooker,
builder interfaces, tracked TOML recipes/base hashes, the README, the playing and
platform guides, the notes for the workspace version (the build fails without
`docs/releases/vX.Y.Z.md`), third-party license notices generated from the
lockfiles and a SHA-256 manifest. It never copies `source/`, a whole build directory or private
recipe instances. Console payloads and third-party tools remain separate;
[the bundle guide](BUNDLE.md) lists their requirements.

Before publication, run **Release bundles** manually with the existing tag and
`attach` disabled. Download both workflow artifacts and validate their enclosed
archives. The workflow can also attach to an existing draft release with `attach`
enabled after validation. On publication it builds and attaches both archives;
the attachment job waits for both platforms to succeed. Uploads refuse to replace
existing assets. If validated archives are already attached, skip that redundant
job; never replace public binaries silently. Older releases require a deliberate
backfill from their own tagged revision; do not label current binaries as old ones.
A release created with `GITHUB_TOKEN` may not trigger another workflow: use the
manual workflow before publication in that case.

For each archive, record the tag/revision, OS version, and results in the release notes and
local validation queue. The release page lists each archive's SHA-256 beside the download, so
the notes and changelog do not repeat it:

1. Extract on a clean machine/VM with no checkout, Rust, Cargo, Visual Studio,
   devkitPro or remembered c2rs settings. Use an extraction path containing spaces.
2. Check the manifest hashes and inspect archive contents for assets/private files.
   On Windows inspect PE imports: no non-system runtime DLL may be missing.
   On Linux use `ldd` on all six binaries: no `not found`; verify the documented
   system runtime packages suffice. Graphics/audio drivers must work.
3. Start the launcher by double-click (Windows) or `./c2-launcher` (Linux), with a
   working directory outside the extracted folder. Confirm bundled recipes appear.
4. Press **+ New**, choose a user-supplied base folder on the Base game page, save and reopen it.
   Check a wrong base is rejected, then choose the matching base and press Play.
5. Register/select a hunter, enter a hunt, move/aim/fire, check sound, return to the
   menu and restart. Confirm settings/saves persist and the base is unchanged.
6. Exercise cooker/builders with separately supplied console applications/tools
   where advertised; distinguish unavailable optional tools from desktop failures.

Automated archive tests and build success do not establish fresh-machine startup
or playable-hunt acceptance. Do not mark RELEASE-BUNDLES complete without those
results for both systems. Once validated archives are publicly downloadable,
change README GUI installation to recommend the Releases page with `windows.zip`
and `linux.tar`, their runtime requirements and launch steps; retain manual build
instructions. Until then retain the current installation recommendation.

To package already-built host tools locally (Windows: use the target-specific
release directories and `--platform windows`):

```sh
python tools/release_bundle.py --platform linux \
  --pc pc-ver/target/release --cooker 3ds-ver/target/release \
  --output out/bundles
```
