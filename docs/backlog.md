# Backlog

Wanted, not built yet. Remove an item when it ships.

## Backups on the Settings page

- Choose how many backups to keep: **All** (the default), or a number from 1 to 999 that the user types.
- With a number set, the oldest backups are deleted after a new one is written and checked. The newest is never deleted, nor any backup while a save is unfinished.
- Before a lower number deletes existing backups, say how many will go and ask.
- Show how many backups there are and the space they use. One is about 8 KB, so 999 take about 8 MB.
- **Open backup folder** shows the folder in File Explorer.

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
