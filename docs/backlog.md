# Backlog

Wanted, not built yet. Remove an item when it ships.

## Download from GitHub Releases

- Offer a ready-made app, so people do not have to clone and build. The repository must be public for others to download it.
- Files: the single `.exe`, an installer for PCs without WebView2, and SHA-256 checksums.
- The app is not signed. Say so in the README and the release notes, and explain the Windows SmartScreen warning and how to compare the checksum.
- Test both on a clean Windows 11 PC, and on Windows 10 before claiming support.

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
