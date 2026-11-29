# Steam Deck installer for the launcher

Run the installer in Desktop Mode (Konsole):

```sh
curl -fsSL https://raw.githubusercontent.com/isaiahboland-dotcom/Carnivores-Rust-Rewrite-and-ConsolePorts/main/steamdeck/installscript.sh | bash
```

To update an existing install:

```sh
curl -fsSL https://raw.githubusercontent.com/isaiahboland-dotcom/Carnivores-Rust-Rewrite-and-ConsolePorts/main/steamdeck/installscript.sh | bash -s -- --update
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
