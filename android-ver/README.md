# c2rs for Android (M19, first build)

The PC game (`c2-pc play`) in an Android NativeActivity: same renderer (wgpu,
Vulkan or GLES), audio (kira over AAudio) and menus, in the phone layout.

**No game files are in the APK.** It plays a game you built from **your own
mobile APK** (Carnivores: Dinosaur Hunter or Carnivores: Ice Age), or from your
own **PC Carnivores 2** install, copied to the phone. A mobile APK base keeps the
phone's menu art and touch buttons. A PC base with its own menu pictures
(`HUNTDAT/MENU/MENUM.TGA`, from your PC install) starts on the PC's classic menu board, with
touch reading the board's buttons (a touch that misses a small button lands on the nearest
one) and a one-time notice that the PC menu can be awkward on a touch screen. Controllers
work as they do on the PC. For the phone's own menus, give the PC base your Android APK as a
**UI-only overlay** (below). The launcher does not build an Android package for a base with
neither the PC's menu pictures nor the overlay: the app needs a menu, and custom touch
controls are not built yet. If the app is given a game with no menu pictures and no phone
kit anyway, it locks into the DHC OS menu (the terminal with the Advanced DHC OS UI,
which takes touch). With the phone's kit or the PC menu pictures the DHC OS terminal stays a
choice in the options.
A standalone game can be combined beside either base on the PC (below).

### The phone's menus over a PC game (UI-only overlay)

`c2-pc mobile-ui YOUR.apk --out DIR` (or the launcher's Android tab: **Select Android APK
now**) writes `HUNTDAT/MOBILE` from your APK: the menu and touch art, fonts and compass.
It carries no animals, weapons or maps from the APK, and no per-item pictures: the game's
own menu pictures fill the map, animal and weapon cells. Its `phone-ui.txt` records the
APK it came from (provenance only: the app goes by `HUNTDAT/MOBILE` being there). Lay it
over the PC game as an overlay; the launcher pins every file's hash in the instance, so
the recipe checks it like any overlay. Survival is offered only when the game offers it
itself. The overlay's art carries the mobile game's title picture on its main menu.

Parity: the game does not yet match the original mobile version 1:1. The
remaining differences are mostly visual; gameplay and mod support have been the
major focus so far.

Status: runs on an Android device with an Adreno 650 GPU (a common handheld chip; many Android handhelds share the same CPU and GPU; Android 13, Vulkan): menus in the phone layout, and
hunter registration with the soft keyboard. Hunts are not yet checked on the device.

## The launcher and the game

The app's icon opens the launcher (`c2-launcher`'s screens, in a process of its own: a winit event loop
runs once per process). It lists instances and starts the game, which is the platform's `NativeActivity`
running `c2-pc`. To start an instance the launcher writes the `c2-pc` arguments to `files/launch-args.txt`
and starts the game activity over JNI (`c2-android/src/phone.rs`); the game reads and deletes the file
(`take_launch_args`), so a start with no file plays the installed `files/game/` as before, or offers
**Get from PC** when there is none. A second activity needs a class of its own, so the launcher's is an
empty `NativeActivity` subclass (`java/`), built to a dex by `build-apk.sh` with `javac` and `d8`.
The one-game apps the desktop launcher builds keep the one-activity manifest
(`AndroidManifest.instance.xml`). File and folder pickers are not available on the phone yet: the
launcher works with what is in its data folder.

## Build

Needs the Android SDK (a platform and build-tools), the NDK, a JDK (`javac`), Python 3 and
`rustup target add aarch64-linux-android`. No Gradle project.

```sh
cd android-ver
ANDROID_HOME=~/Android/Sdk ./build-apk.sh      # -> target/c2rs.apk (arm64-v8a)
```

The script picks the newest NDK, build-tools and platform under `ANDROID_HOME`
(`ANDROID_NDK_HOME` overrides the NDK) and signs with Android's usual debug key
(`~/.android/debug.keystore`, made on first use). Releases are signed with the release key given in
`C2RS_KEYSTORE`, `C2RS_KEY_ALIAS`, `C2RS_KS_PASS` and optionally `C2RS_KEY_PASS` (`docs/RELEASING.md`).

## Put a game on the phone

With no game yet, the app shows **Get from PC**: build the Android package in the launcher, turn on
**Settings > Send games to consoles > Share on my network** on the same Wi-Fi, and follow the screens
(`docs/LAN.md`). Open the app again when it says the game is installed. The other ways below copy the files by
hand. The button is not shown once a game is installed; to replace one over the network, delete `game/` first.

### From the launcher

Save an instance whose base game is built from your APK or is your PC install (add-ons, standalones and a
balance are all fine), then **Build** > **Android**. Put `c2rs.apk` (from
`build-apk.sh`) in the launcher's tools folder, or leave it in `android-ver/target/`
when running the launcher from this tree.

- **Build Android package** writes `<output>/<instance>/`: `c2rs.apk` and `files/`
  (`game/`, plus `balance.toml` if the instance has a balance and `offer-survival` if its
  Survival mode is on). Install the APK,
  start it once, then copy the contents of `files/` to
  `Android/data/io.github.c2rs/files/`.
- **Name on the phone** (optional, per instance): empty, the package is the shared
  `io.github.c2rs` app and each install replaces the last. Named, the instance is an
  app of its own, `io.github.c2rs.<name>` (letters and digits, the rest as `_`), with
  its own `Android/data/<package>/files/`, so several instances sit side by side.
  The launcher relabels `c2rs.apk` with the SDK's newest build tools (`aapt2`,
  `zipalign`, `apksigner`, a platform's `android.jar`) and signs it with
  `~/.android/debug.keystore`, made with `keytool` if missing. It also links the
  game's launcher icon (`HUNTDAT/MOBILE/ICON.PNG`, from the player's own APK) into
  the app as `@mipmap/ic_launcher`; the engine APK from `build-apk.sh` has none.
  Without the SDK, an unnamed instance uses `c2rs.apk` as it is. Renaming an instance
  later makes another app; uninstall the old one by hand.
- **Updates need the same key.** Android installs an app over an earlier one only when both are signed with
  the same key. Keep `debug.keystore`, and copy it to any other computer you build on. With another key the
  install is refused until the app is uninstalled, which deletes its folder under `Android/data/`: copy the
  saves (`c2rs/`) off the phone first. The release app's own update (Settings > Updates > Check for updates now)
  checks this before Android's installer opens: it refuses an APK of another package, one that is not
  newer, or one signed with another key, and says which. An app built here with the debug key is
  therefore never updated from a release; install the release by hand after saving `c2rs/`.
- **Install over adb** installs the package last built on the connected device, after
  asking. It does not build: use **Build Android package** first, and again after
  changing the instance. It needs USB debugging on, and adb from the tools folder,
  `PATH` or `$ANDROID_HOME/platform-tools`. The game is pushed as `game.new` and
  swapped in for `game/` only when complete. Saves (`c2rs/`), `addons/` and any other
  folders are left alone. Close the game first: installing the APK stops it.

### By hand

1. On the PC, take your PC Carnivores 2 folder, or build the base game from your
   APK using the launcher (**Build from my APK...**) or
   `c2-pc mobile-base YOUR.apk --out game`. Either folder has a `HUNTDAT/`; one built
   from an APK also has a `from-apk.txt`.
2. Install the app and start it once, so Android makes its folder.
3. Copy the files into the app's folder:

```sh
adb install -r target/c2rs.apk
adb push game    /sdcard/Android/data/io.github.c2rs/files/game
adb push addons  /sdcard/Android/data/io.github.c2rs/files/addons   # optional
```

| In `files/` | |
|---|---|
| `game/` | your PC Carnivores 2 game or the game built from your mobile APK, alone or with standalones combined beside it (required) |
| `addons/` | add-on folders, combined over the game in name order (optional; prefix numbers to set the order) |
| `balance.toml` | prices and scores, as the launcher's balance editor writes them (optional) |
| `offer-survival` | empty file written when the instance's Survival mode is on: the menus offer survival (optional; a game built from a mobile APK always does) |
| `c2rs/` | saves, settings and combined games, made by the app |
| `c2rs-recovery/` | [recovery copies](../docs/PLAYING.md#recovery-copies) of a hunt that couldn't be saved |
| `c2rs.log` | the log, started fresh at each launch |

With no `game/`, the app says so on screen; tap to close.

### A standalone game beside the base

Standalones are combined on the PC, not on the phone (combining copies the whole
game, too slow at every start). Combine them beside your base (the PC install or the
APK-built game), then copy the result as `game/`:

```sh
c2-pc combine STANDALONE_DIR... --base game --out game-combined
adb push game-combined /sdcard/Android/data/io.github.c2rs/files/game
```

The standalone's maps, animals and weapons come after the base's. Beside an
APK-built base, the combined game keeps its `from-apk.txt`, so the menus stay the
phone's: where the standalone's items have no hexagon picture of the mobile game's
kind, the hexagon shows their own menu picture (`AREAn`/`DINOn`/`WEAPONn.TGA`), cut
to its shape. First checked with Carnivores Anachronous beside Dinosaur Hunter (12
areas, 28 animals, 15 weapons).

### Full artwork cards

For standalone art with stats printed into the dinosaur pictures (such as Genesis
Redux 2.0), set `mobile_card_layout = true` under the recipe's `[settings]`.
Rebuild the recipe and use the updated Android APK. The map, dinosaur and weapon selectors show six
uncropped pictures per page, in two columns of three, with selection outlines,
page arrows, Back/Next and hunter points. Daylight and equipment options stay
available below the cards. The same option is in the launcher recipe editor’s
Advanced page, labeled “Mobile card layout”. Other recipes retain the honeycomb.
The built game's `HUNTDAT/_MOBILE_CARDS.TXT` carries this setting to Android.

### Weapon restrictions in recipes

Match weapons by their `_RES.TXT` names (case-insensitive):

```toml
[[settings.weapon_restrictions]]
name = "Shotgun"
allow_tranq = false
allow_trophy = false
```

Omitted flags preserve the weapon's existing behavior (normally both allowed).
`allow_tranq = false` keeps that weapon lethal even with Tranquilizer selected;
it also keeps its full lethal ammo supply in Half Tranq mode. Other carried
weapons still use their selected ammo. `allow_trophy = false` awards normal kill
points but creates no trophy and sends no collection ship. The finishing shot's
weapon decides, including projectiles that arrive after switching guns.
A name that matches no weapon fails the recipe build instead of silently
ignoring a restriction. A plain name is the first weapon of that name; add ` #2`
for the second. Rebuild both the recipe data and engine APK.

Genesis Redux's Compound Bow is named `Turok-Bow` in its resource table, and
its Over-Under Shotgun is `Shotgun`. Its configured points-only guns are
`Shotgun` and `Rex-Wrecker`.

## Limits on Android (for now)

- **Base game:** your PC Carnivores 2 install (with the UI-only overlay above for
  the phone's menus) or a game built from a mobile
  APK. Modded games are that base plus add-ons, and standalones combined beside it
  on the PC.
- **At most 8 animals and 8 weapons** per hunt (`--max-picks 8`). More gets too
  hectic on a phone. A full list ignores further taps; unpicking always works.
- **Touch:** in the menus the first finger acts as the mouse. A hunt has the
  mobile game's own buttons in its places: the compass (map), binoculars under
  it (fire there while a weapon is in hand), the move stick (pushed all the way:
  run; drag anywhere else to look), the call top right and the weapon under it
  (tap: call / take out or put away; hold: the hexagon picker, slide and let
  go), and the "menu" tab (Restart, Resume, Escape!, all tappable). Options stay
  in the main menu. No jump or crouch buttons yet. Back acts as Escape; the soft keyboard opens for the
  hunter's name.
- **Controllers** (built-in like a handheld's, or Bluetooth): the PC's pad
  layout (`c2-pad`). The on-screen buttons hide as soon as a pad, or a key, is
  used, and come back on the next touch.
- arm64 only; Android 8.0 (API 26) or later.

## Performance

The Video options' **Resolution** (Android only, 50-100%) draws fewer pixels and
lets the phone scale the picture up. On an Android device with an Adreno 650 GPU (a common handheld chip) the GPU sets the pace;
see `docs/DECISIONS.md` (Android rendering performance) for what was measured.

- `c2rs.log` gets a line every 5 seconds: frames per second, the game's own time
  per frame and the time spent waiting on the GPU and the display.
- `files/args.txt` (one argument per line) replaces the launch arguments, for
  repeatable measurements, e.g. the map viewer at a fixed view:

  ```text
  area
  /storage/emulated/0/Android/data/io.github.c2rs/files/game/HUNTDAT/AREAS/AREA2.MAP
  --view
  384
  ```

  or a hunt that lands the same way each run (`hunt`, the map, `--seed`, `6`).
  Delete the file to play normally.
- The APK is profileable from adb: `simpleperf record --app io.github.c2rs`.

## Testing

- Host: `cargo test` (launch rules: needs a game, the menu for each kind of base, the
  8-pick limit, add-ons without standalones).
- Phone, each base (Dinosaur Hunter, Ice Age, PC Carnivores 2): vanilla (`game/` only) and
  modded (`game/` plus `addons/`). Check the menus, hunt setup picks (the 9th
  animal or weapon is refused), a hunt, sound, pausing and resuming (Home, then
  back to the app), and that saves survive a restart.
