+++
title = "Consoles, Android and VR"
description = "Build C2RS for Android, the Nintendo 3DS or the Wii U from the PC launcher, or try the experimental PC VR mode."
template = "page.html"
+++

Every version is built from the PC launcher, from a game you have already set up there. If you
haven't done that yet, start with [Get started](https://isaiahboland-dotcom.github.io/C2RS-Hunter-Engine/start/): download the launcher, point it at
your Carnivores&nbsp;2 folder and check that **Play** works on PC.

Then press **Build** on the instance and pick a platform. The launcher packages the same game,
with the same mods, for that device.

<nav class="platform-jump" aria-label="On this page">
  <a href="#android">Android</a>
  <a href="#nintendo-3ds">Nintendo 3DS</a>
  <a href="#wii-u">Wii U</a>
  <a href="#pc-vr-experimental">PC VR (experimental)</a>
</nav>

## Android

**Status:** playable, with Modder's Edition (MEE) mods. Controller and touch controls work.

1. Use an instance built from your own Android APK (Carnivores: Dinosaur Hunter or Ice Age) with
   **Build from my APK...**, or your PC Carnivores&nbsp;2 install with your APK's phone menus laid over
   it (**Select Android APK now** on the launcher's Android tab). The phone needs the APK's touch
   controls, so a PC game can't be packaged without them.
2. Press **Build** > **Android** > **Build Android package**.
3. Install the APK on the phone and start it once, then copy the `files` folder's contents to
   `Android/data/io.github.c2rs/files/`.

With USB debugging on, **Install over adb** does step 3 for you. You can also skip the copying and
[send the game over your network](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/LAN.md):
the app shows **Get from PC** when it has no game yet.

Full guide: [Android](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/android-ver/README.md#put-a-game-on-the-phone).

## Nintendo 3DS

**Status:** playable homebrew for the Old and New 3DS, with MEE mods, touch menus, saves and a
trophy room. You need a 3DS that can run homebrew.

1. Press **Build** > **3DS**. The launcher writes the app and a game pack made from your own files.
2. Copy them to the SD card and start the app from the Homebrew Launcher, or install the `.cia`
   with FBI to get a HOME Menu entry.

Or turn on sending games over your network in the launcher's **Settings**, and press X twice on the
app's title screen to use **Connect to PC**.

Full guide: [Nintendo 3DS](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/3DS.md).

## Wii U

**Status:** playable homebrew with stock Carnivores&nbsp;2 and MEE mods: HD menus on the TV and
GamePad, all five maps and the GamePad map. It runs on real hardware under Aroma, and in Cemu.

1. Press **Build** > **Wii U**. The launcher writes a `.wuhb` app with your game.
2. Copy it to the SD card's `wiiu/apps/` folder, or use **Connect to PC** (X twice on the title
   screen) with sending games over your network turned on.

Each game can be installed as its own Wii U Menu entry.

Full guide: [Wii U](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/WIIU.md).

## PC VR (experimental)

> **Early first draft.** You can walk the areas in a headset, but there are no weapons yet, so you
> can't hunt.

**What works:** the menus, hunt setup and walking the areas, with animals that hunt you.

**What doesn't yet:** weapons, and the recipe's add-ons, standalone games and script mods, which
VR doesn't load.

**What you need:** a PC VR headset and an OpenXR runtime running, such as SteamVR, Monado or WiVRn.
It has been tested with a PS VR2 on Linux through Monado.

**How to start it:** in the launcher, open an instance's **Options** and press **Play in VR**.

What comes next for VR, starting with hands-on hunting with the original guns, is on the
[roadmap](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/ROADMAP.md).
A dedicated PS5 / PS VR2 port is research only for now.
