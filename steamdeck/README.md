# Steam Deck installer for the launcher

Run the installer in Desktop Mode (Konsole). Download the script, check its SHA-256 against the value below,
then run it:

```sh
curl -fsSLO https://raw.githubusercontent.com/isaiahboland-dotcom/C2RS-Hunter-Engine/main/steamdeck/installscript.sh
echo "173e93e74443fe8746ce188cff87b283317b3a608f8618d43be659e55bf09414  installscript.sh" | sha256sum -c -
bash installscript.sh
```

`sha256sum` must print `installscript.sh: OK`. If it prints `FAILED`, do not run the script.

To update an existing install, download and verify the script the same way, then run:

```sh
bash installscript.sh --update
```

The script builds the latest commit of `main`, not a tagged release.

# Notice

Set up your instances in Desktop Mode first, so that your file paths are set correctly. Choosing a folder
does not currently work in Big Picture mode: it opens a pop-up window and can behave erratically. Everything
other than choosing folders works well in Big Picture mode.

For now you will also want to set up a custom controller layout. Smoother controller support on the Steam
Deck is being worked on.

# Performance

Performance varies with the game, map, settings and hardware. Some configurations reach 60 fps on the Steam
Deck, including with mods and longer view distances, but that is not guaranteed.
