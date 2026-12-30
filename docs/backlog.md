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

## Run in the background, like SockWatch

Reference: `sockwatch-ui` in the SockWatch project (`main.rs`, `tray.rs`, `autostart.rs`, `settings.rs`). Copy the behaviour; Tauri has its own tray, so not the code.

- Tray icon. A left click opens the window. Menu: Open, Set the clock now, Exit.
- Three choices on the Settings page, with the same defaults: **Close to the tray** (on), **Minimise to the tray** (off), **Start with Windows** (off, starts hidden with `--minimized`). The registry value is what counts for the last one, so turning it off in Task Manager shows here.
- If the tray icon cannot be made, the close button quits.
- Starting the app again shows the window that is already running. A `--minimized` start does nothing then.
- Closing to the tray keeps unsaved changes and asks nothing. Exit asks as closing does now, and waits for a running save.
- The hourly clock sync moves from the window to the Rust worker, because a hidden window's timers can be slowed down.
- Check the memory and processor use while hidden, and that QK Config can still be used: the app must stay silent while it runs.

## Clock

- Confirm on a real keyboard: time, date and weekday are right, and the screen page and animation are left alone.
- The keyboard's clock drifts. Measure how much, then decide whether "Keep it in step" is on by default and whether hourly is often enough.
- Try a failed sync again after a few minutes, not an hour.

## Smaller fixes

- Send the last saved look again after the lights were changed with the keyboard's own keys.
- "Last saved from a PC" also shows on a keyboard that was never saved from a PC.
- Lights set in QK Config after it interrupted a save can be overwritten by the next Apply.
- Screen readers do not read the descriptions on the effect and media cards.
- Add a test for a lost reply to the clock command.

## Larger features

- Screen pictures and animations
- Macros
