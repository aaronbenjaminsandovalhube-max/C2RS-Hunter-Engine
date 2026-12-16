+++
title = "Get started"
description = "Install the C2RS launcher on Windows or Linux, point it at your own Carnivores 2 folder and start hunting. Mods and consoles come after."
template = "page.html"
+++

C2RS is free and open source, but it does not include the game. You need your own copy of
Carnivores&nbsp;2 (or Ice Age): the folder that contains `HUNTDAT`. Nothing from the game or any mod
is hosted on this site or in the downloads.

## 1. Download the launcher

Get the bundle for your system from the
[latest release](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest):

- **Windows (64-bit):** [windows.zip](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest/download/windows.zip)
- **Linux (x86-64, glibc 2.35 or newer, so Ubuntu 22.04 or newer):** [linux.tar](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest/download/linux.tar)

Extract the **whole archive** into a folder you can write to, and keep everything in it together:
the launcher needs the files and the `recipes` folder that come beside it.

## 2. Open it

- **Windows:** open `c2-launcher.exe`.
- **Linux:** run `./c2-launcher` from a terminal in the extracted folder. Linux also needs the
  usual desktop, audio and graphics libraries; the
  [bundle guide](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/BUNDLE.md)
  lists them.

## 3. Point it at your game

1. Press **+ New** in the **New instance** box, give the instance a name and press **OK**.
2. On the **Base game** page, press **Choose game folder...** and pick your Carnivores&nbsp;2 folder.
   If you own the Android game instead, **Build from my APK...** builds the base game from your APK.
3. Press **Save and exit**.

The launcher checks your folder against the game's file hashes, so it can tell you when a file is
missing or from a different version.

## 4. Play

Press **Play** on the instance. That's the original game, running on the new engine.

---

## Add mods with a recipe

A recipe is a small file that lists the mods a game combines, with their credits, download pages
and file hashes. Pick one in the [recipe directory](https://isaiahboland-dotcom.github.io/C2RS-Hunter-Engine/recipes/), download its
`recipe.toml`, then press **Import recipe...** in the launcher. The launcher lists the mod files you
still need and where each one is published; download them yourself, and **Play** combines them.

## Play on a console or phone

Press **Build** on an instance and choose **Android**, **3DS** or **Wii U**. The launcher packages
the same game for that device. You can then copy it across, or turn on
[sending games over your network](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/LAN.md)
and download it from the console.

> The 3DS and Wii U builds are homebrew and need a console that can run homebrew. Each platform
> has its own guide with what is supported:
> [Android](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/android-ver/README.md),
> [Nintendo 3DS](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/3DS.md),
> [Wii U](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/WIIU.md).

## Going further

- [Playing on PC](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/PLAYING.md):
  the launcher in detail, controls, the command line and every PC option.
- [Modding](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/MODDING.md):
  how mods are combined, worlds and Lua script mods.
- [Build from source](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/blob/main/docs/PLAYING.md#build-from-source)
  if you'd rather compile it yourself.
