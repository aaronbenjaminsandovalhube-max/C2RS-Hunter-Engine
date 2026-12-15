# PC and Android controllers

These frontends use Xbox/Steam Deck face-button labels. Nintendo ports and
VR retain their existing mappings. Steam Deck rear buttons remain available
for a player's custom Steam Input profile.

| Control | Hunt action |
| --- | --- |
| Left stick / right stick | Move / look |
| A | Jump; double-tap within 0.3 seconds toggles flight in Advanced Observer |
| B | Alternate firing mode, for weapons supporting semi-auto and full-auto switching |
| X | Call; hold to choose a call. Advanced Observer: stop/resume time |
| Y | Next weapon; hold to choose a weapon |
| Left-stick click | Toggle sprint |
| Right-stick click | Cycle purchased lights: off, flashlight, night vision. Where the rifle sways (always, except in an APK-based game with Rifle sway off), a tap cycles them and holding it holds the breath (about 3 s, then a rest) |
| LT / RT | Draw or holster / fire |
| LB / RB | Binoculars / map |
| D-pad Up / Down | Toggle crouch / next call |
| D-pad Left / Right | Reload / rack, for weapons supporting these actions |
| Start / Select | Pause / exit prompt |

With the DHC OS terminal on, Start and Select open the field menu (frozen, or with the hunt running), and it
and the end-of-hunt screens are worked by the D-pad or left stick (LB / RB too), A to choose and B to go back;
on a recap Y retries or tries again, and the D-pad up / down or right stick scrolls the kills. They ignore A
and B for the first 0.6 seconds and until every button is up. Details:
[docs/PLAYING.md](../docs/PLAYING.md#with-the-dhc-os-terminal).

Menus use A to confirm and B to cancel. The original menus show a pointer the
left stick moves. The DHC OS terminal has none: the D-pad or left stick moves a
focus, LB / RB change tabs and LT / RT move a page down a long list.

- **System Options:** up and down pick a row, left and right change it, A
  switches it. The CONTROLS tab starts with a Controls row (Keyboard or
  Controller): Controller lists every action with its button; select an action
  and press the button for it, and the two buttons swap actions. The layout is
  saved as `pad_map` in `c2rs.cfg`.
- **Hunter authentication:** A logs in, or opens the on-screen keyboard on NEW
  HUNTER; Y opens it too; X deletes the hunter picked, after asking. On the
  keyboard, A types, X erases, Y types a space, LB / RB change case, Start
  accepts and B cancels.
- **Prompts** (waiver, delete, log off, removing trophies, tranquilizer): left
  and right choose, A answers, B cancels. The safe answer is focused first.
- **Field Guide:** up from the first row reaches the search and filters; the
  search types on the same on-screen keyboard.

In the DHC OS terminal's hunt setup,
X changes the time of day and Y switches observer mode; on the AREA, TARGETS
and ARMS tabs, X opens the focused item's field manual file instead (the time
of day stays on X on the GEAR tab). In the field manual, the shoulders switch
between the areas, animals and weapons. In a file, the D-pad scrolls (or, in an
area's survey or a weapon's file, moves between its links; A opens one, B goes
back) and the right stick turns the 3D model. In the weapon picker, B swaps
lethal/tranquilizer ammo when the hunt has split ammunition. In the call
picker, right-stick click changes the purchased flashlight's beam between
wide/short and narrow/far. These actions leave the picker open and consume
the input, so they do not trigger the normal gameplay action. Release the
picker button or press A to select; use the left stick or D-pad to choose.
When Button hints is enabled, the picker hints appear only for available
features, and the gameplay B hint only appears for supported firing modes.

Game settings:

- **Fire reloads when empty**: on by default on Android, off on PC. A fresh
  fire press with an empty MEE weapon requests its normal reload, waiting for
  the current weapon animation if necessary. Holding fire does not request a
  reload, and firing a loaded weapon remains immediate. Classic weapons
  retain their original automatic reload behavior.
- **Rifle sway**: shown only in a game built from the Android APK, off by default (the Android game never had
  sway). Other games always sway. Holding the breath (Left Ctrl, or the right stick's click) steadies the rifle
  for about 3 seconds, then the hunter is winded until it has partly recovered.
- **Pause weapon / call pickers**: on by default. Turn off to let the hunt
  continue while choosing. Picker controls remain separate from gameplay.
