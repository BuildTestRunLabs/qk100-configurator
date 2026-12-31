# Hardware Checks

Results from a real QK100 on firmware 1.27. Commands are run with `src-tauri/examples/probe.rs`.

## 2026-12-30: read only

| Check | Expected | Result |
|---|---|---|
| Device info (op `05`) | `05AC`, `024F`, `0127` | Pass. The IDs start at byte 4, not 0; the reply equals the firmware image at `8F80` |
| Read without `04 18` first | Accepted | Pass for every section |
| Key layers 0 to 3 (op `10`) | Programmed, or all zeros | Pass. All four are zeros, so the keyboard is using its factory keys |
| Lighting (op `12`) | Same layout as op `13` | Pass. Effect 4, colour `FF 00 00`, brightness 1, speed 3, `AA 55` at 14 |
| Settings (op `16`) | Same layout as op `17` | Pass. Bytes 6 to 8 are `02 07 02`, `AA 55` at 62 |
| Macros (op `14`) | 48 packets | Pass. All zeros |
| Two reads in a row | Identical | **Failed at first**: a second run stopped at layer 3 with a refused command. See below. After the fix, 32 full reads in a row were identical with no failures |

### Replies and recovery

- A reply repeats the command. Byte 3 is `01` accepted, `FF` refused, `00` not processed yet.
- The commit reply carries a 32-bit sum of the transfer at byte 4. It includes the 64 bytes after the section, seen as all `00` or all `FF`.
- Asking for a packet too many, or too soon, shifts later replies by one packet.
- After an unfinished transfer the keyboard refuses commands until it has had 2000 ms of silence (firmware function `3BD6`). Measured: rests of 200 to 1500 ms failed every time, 2500 ms worked 3 of 3.
- The app therefore checks the echo and the sum, and repeats the whole read after 2200 ms.

Settings bytes 6 to 8 are exactly the fixed values QK Config's clock sync writes, and its factory reset would leave `01 00 02`. This supports the finding that its clock sync overwrites the sleep setting.

Killing a read partway and starting another, 3 tries: the next read succeeded every time with identical data. Two of the three needed the 2.2 second recovery.

Not checked yet: lighting, macro and settings writes, clock, screen upload, and which effect number has which name.

## First writes, 2026-12-30, firmware 1.27

| Check | Expected | Result |
|---|---|---|
| `probe set 3 1 04 --yes` | Written and verified by reading back | Pass, first try |
| Read all sections after it | Only layer 3 differs; position 1 is `04`, byte 191 is `A5` | Pass |
| `probe restore <backup>` | Only layer 3 written | Pass |
| Read all sections after it | All 7 equal the backup | Pass |
| `probe set 1 13 B9 --yes`, then read all | Only layer 1 differs: Fn+F12 is `B9`, marker set | Pass |
| Fn+F12, F12 alone, another Fn shortcut, then replug and Fn+F12 again | Volume up; the rest unchanged | Pass, reported by the user |

Volume Up on Fn+F12 was kept.

## Key editing in the app, 2026-12-30, firmware 1.27

"Read" means confirmed from a backup the app took before the next save, or from a separate read. "User" means reported by the user.

| Check | Expected | Result |
|---|---|---|
| Fn + F7 to F12 as media keys | Previous, play, next, mute, volume down, volume up | Pass (user, read) |
| Caps Lock to Left Ctrl, use it, undo, save | Works, then back to Caps Lock | Pass (user, read). Each save changed only that key |
| Fn + Esc switch on layer 2 | Turns media keys on F7 to F12 on and off | Pass (user, read) |
| Change from one media option to the other | One choice replaces the other | **Failed at first**: choices were only added, never removed, and the app did not show which was in use. Fixed; the second try passed (user, read) |
| Unplug and replug | Keys kept, app reconnects by itself | Pass (user) |
| Layer switch after a replug | Unknown before | The user reported that settings held. Taken as "a switched-on layer may stay on", so the app warns |
| QK Config opened beside the app | App asks to close it, Apply off, draft kept | Pass (user) |
| Restore default keys, Apply | Factory keys | Pass (user, read) |
| Restore a backup, Apply | Keys from the backup | User reports a pass. The read after it matches the "Hold Fn" choice, not the newest backup, so this is not confirmed by a read. In a test, all 12 real backups restore exactly |
| Key test | Every key lights except Fn | Pass (user) |
| Lighting, settings and macro sections after 12 saves | Unchanged | Pass (read) |

Kept on the keyboard: Fn + F7 to F12 as media keys, nothing else changed from the factory keys.

Not checked: pulling the cable during a save, on purpose. The simulator covers it.

### Timing

| Measure | Target | Result |
|---|---|---|
| Release build, start to keys drawn, 3 runs | 1.5 s | **Missed**: 2.7 s for the first start, then 1.9 and 2.0 s. The window itself appears within 0.1 s (0.7 s the first time). A full read of the keyboard takes about 1.8 s with `probe`, and the keys are drawn only after it. Fixed later, see "Faster start" |
| Saving one layer, from the start of the backup read to the end | None set | About 1.3 s, from the file times of one save |
| Response to a click | 100 ms | Not measured |

## Faster start, 2026-12-30, firmware 1.27

The start now reads only the firmware revision and the key layers. Lighting, settings and macros are read for backups only.

| Measure | Before | After |
|---|---|---|
| Release build, start to keys drawn | 1.9 to 2.0 s | 1.02 to 1.08 s in 11 starts. Target 1.5 s: met |
| The same, first start of a new build | 2.7 s | 1.9 s. Target missed |

### Refused read requests

About 1 key read in 30 meets a request answered with `FF` although nothing is unfinished. Why the keyboard refuses it is not known.

- The handler at `384A` does not clear its "reply was fetched" flag after a refusal. The next request is accepted, and its data comes without a reply before it. Seen in 5 of 5 refusals.
- Waiting for the data without asking again does not work: 3 of 3 failed.
- The app used to rest 2.2 s and start over. It now asks again at once, takes the data with or without a reply, and accepts it only if the commit is accepted and the sum fits. Otherwise it rests as before.
- 140 key reads in a row: 5 refusals, no rests, all identical, 0.73 to 0.75 s each.
- Write requests are not treated this way. A refused one still rests first.

## Light bar, 2026-12-30, firmware 1.27

Written with `probe light`, each write read back. Watched by the user, Caps Lock off, Num Lock on.

| Check | Result |
|---|---|
| Effects 1 to 4 with green set | Wave, Breathe, Cycle, Bright, as named in QK Config |
| Effect 5 with green set | A rainbow scan. The colour is ignored. Called "Scan" in the app at the user's wish |
| 20 lighting writes in three rounds | All verified. The user's own lighting was put back each time and read |
| Where the lights are | Only in the bar above the screen |
| Which effects show many colours | From the firmware, not reported by the user |

## Light bar and settings in the app, 2026-12-30, firmware 1.27

Done by the user in the release build, who reported "all good and working". The saves were checked against the automatic backups.

| Check | Result |
|---|---|
| Lighting saves from the app | At least 17. Every effect, and brightness 1, 2 and 4. Each was read back by the app |
| Start time with the late read of lighting and settings | Keys after 1.0 s (first start 1.7 s), lighting and settings 0.35 s later |
| Smoothness | Transitions are not very smooth, seen at brightness 1 and speed 3. Fixed in the firmware |
| Settings saves | Sleep 1 minute and Day/month were saved from the app: five later backups, read from the keyboard, hold them |
| Sleep on the cable | The screen stayed on for more than the 1 minute chosen (reported by the user). Expected: the firmware counts down only in the wireless modes |
| Sleep over Bluetooth | Works (reported by the user on 2026-12-31). The time it took was not noted. The receiver was not reported |
| Clock and time settings | The clock was still in sync, and changes to the time settings take effect (reported by the user on 2026-12-31) |
| "Send again" on the Light bar page | Brings the saved look back (reported by the user on 2026-12-31) |
| Second PC | The app installs and works there, and the settings stayed on the keyboard (reported by the user on 2026-12-31) |
| Clock | First try reported a refusal although the time was set. After the fix (wait while byte 3 is `00`) accepted 3 of 3; the user confirmed time, date and weekday, and that the screen stayed on its page |
| Not reported one by one | Speed 1 and 5, brightness 5, effect after a replug, Fn+V on Scan, Num Lock side of the bar |

## Screen pictures, 2026-12-31

| Check | Result |
|---|---|
| First upload, slot 0 (first), 40 frames (633 chunks) | Sent by the user from the app. Every chunk was answered. 99 s from start to end, about 156 ms a chunk |
| Direction and colours | Correct (reported by the user) |
| Speed of slot 0 | Rises while typing (reported by the user), as read from the firmware |
| Four slots | Fn with the left and right arrows moves through four (reported by the user). See below for filling the last two |
| Stop, then send again | Works (reported by the user) |
| Cable pulled partway, then send again | Works, with a clear message (reported by the user) |
| **Upload to slot 2 (third), 94 frames** | **Went to slot 0**, see below |
| Not checked yet | 128 frames, keys and settings afterwards |

Later the same day an upload to slot 1 also changed slot 0. Cause: the app put the slot in byte 2 of op `72`, which the firmware ignores. The slot has to be selected before, with `5A` and its number in a clock packet, as QK Config does. So every upload up to then went to slot 0. The two with 94 frames were longer than slot 0 and also overwrote the start of slot 1; nothing was written to the second memory chip. The simulated keyboard had the same mistake, so the tests passed. Both are corrected. Checked on the keyboard with the corrected app: a picture sent to slot 1 (shown as slot 2) changed that slot only (reported by the user). An empty slot 3 shows the QK logo and "Custom 3" (reported by the user). Clearing slot 3 brought that page back, and slot 2 kept its own picture (reported by the user). Still to check: 128 frames in slot 2 next to a picture in slot 3. Setting the clock always switches the screen from a picture to the clock page (reported by the user; `327C` does it), so the app now sets it once a day instead of hourly.
