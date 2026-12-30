# Backlog

Wanted, not built yet. Remove an item when it ships.

## Download from GitHub Releases

- `scripts/release.ps1` builds the files, and `docs/releases/0.1.0.md` is the text for the release page. Not published yet: the repository must be public for others to download it.
- Before publishing: include the licence notices of the open source code inside the app.
- Before publishing: test both files on a clean Windows 11 PC, and on Windows 10 before claiming support.
- When publishing: link the download in the README and explain the Windows SmartScreen warning there too.

## Clock

- The keyboard's clock drifts. Measure how much, then decide whether "Sync automatically" is on by default and whether hourly is often enough.

## Smaller fixes

- Send the last saved look again after the lights were changed with the keyboard's own keys.
- "Last saved from a PC" also shows on a keyboard that was never saved from a PC.
- Lights set in QK Config after it interrupted a save can be overwritten by the next Apply.
- Screen readers do not read the descriptions on the effect and media cards.
- Closing in the instant while the window loads stays in the tray, even if "Close to the tray" is off.
- The tests stand in for the tray and window: the real menu, rebuilding the window and a dead page are only checked by hand.
- Add a test for a lost reply to the clock command.

## Larger features

- Screen pictures and animations
- Macros
