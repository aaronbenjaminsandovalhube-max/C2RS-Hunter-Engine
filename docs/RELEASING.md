# Releasing

1. Choose a stable revision. Update the PC, 3DS and Android workspace versions and Android manifest
   versionName/versionCode together. Update local package versions in all four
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
   remote tag target and release page. Attach the validated `windows.zip` and `linux.tar` desktop bundles to every
   release, including prereleases. Follow the bundle validation below.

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
