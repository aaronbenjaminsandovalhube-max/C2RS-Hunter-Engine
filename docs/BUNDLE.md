# Desktop bundles

Extract the entire archive into a writable folder. Keep the executables and
`recipes/` together. Start `c2-launcher.exe` on Windows, or `./c2-launcher` on
Linux. Press **+ New**, name the instance, choose your own game folder containing
`HUNTDAT` on its **Base game** page, save, and press **Play**. No game or mod data is included.
Saves and settings use the normal per-user c2rs data directory.

The host tools include the launcher, PC engine, experimental VR engine, cooker,
and 3DS/Wii U builder interfaces. Rust and C++ compilers are not needed to play.
Windows builds use the static MSVC runtime. Linux builds target x86-64 Ubuntu
22.04 or newer (glibc 2.35); install the distribution's ALSA, udev, X11/Wayland,
Vulkan/OpenGL drivers and desktop file picker support. Ubuntu:

```sh
sudo apt install libasound2 libudev1 libx11-6 libxcursor1 libxi6 libxrandr2 libxkbcommon0 libwayland-client0 libegl1 libgl1 libvulkan1 xdg-desktop-portal
```

VR additionally needs an installed OpenXR runtime. Console packaging requires
separately built console applications and third-party tools: `c2-3ds.3dsx` (and
`c2-3ds.elf` for CIA), `makerom`/`bannertool` for CIA, or
`c2-wiiu-perf-probe.rpx` and `wuhbtool` for Wii U. Set their folder under
**Settings > tools**. These console payloads/toolchains are not in the desktop
bundle; see the included platform guides. Android requires its separately built
APK and Android SDK tools. The host builder executables alone do not supply these.

A new desktop bundle therefore does not bring new console apps. To update a console, put the new app in the
tools folder, build the install again and update from the console ([LAN.md](LAN.md)); the launcher says when
the app in the tools folder is not its own version.

`manifest.json` records the build revision and SHA-256 of every packaged file.
Recipes contain credits, download links and hashes; download their content from
the authors and select your own base game. The archive contains no `source/`,
personal instances, game data or mod data.

`THIRD-PARTY-NOTICES.txt` lists the Rust crates inside the executables with their
license texts. `README.md`, the [playing guide](PLAYING.md), the
[recipe format reference](RECIPES.md) and this version's
release notes (`docs/releases/`) are included; links in them to files that are not
in the archive refer to the repository.

What was checked for a release, and what is still pending, is listed under
**Validation** in its release notes. Windows remains experimental.

## Android app

Each release also has `c2rs-vX.Y.Z-arm64.apk`: the launcher and the game for an Android 8 or newer
arm64 phone. It holds no game data. Open the app, then **Get a game from the PC**
([LAN.md](LAN.md)) or copy a game built from your own mobile APK or PC install into the app's
folder ([android-ver/README.md](../android-ver/README.md)). The launcher on the phone lists and plays
instances; it does not build for other devices. Updating needs the same signing key, so install
each release over the last one without uninstalling; the release notes say when a key changes.
The app can also fetch a newer release itself (Settings > Updates > **Check for updates now**), check it
and hand it to Android's installer, which asks you to confirm.
