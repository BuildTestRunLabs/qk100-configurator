# QK100 Reverse Engineering Findings

Date: 2026-12-30. Mostly static analysis. QK Config was also opened once, with the user's agreement, to capture its pages. This project's own code has sent nothing to the keyboard. QK Config talks to the keyboard by itself when it opens.

## Sources

| File | SHA-256 | Notes |
|---|---|---|
| `DeviceDriver.exe` (QK Config 1.7.3.2) | `0752e67b...a5171f` | REA evidence `ev_f5171a39...0283` |
| `QK100_V1.27_20240227.exe` (vendor updater) | `8a9b5ad1...85a58c` | REA evidence `ev_410f4780...55c9` |
| Firmware image inside the updater | `3ea88ec8...76171f` | File offset `0x1C8DCC`, 0x114E0 bytes kept, maps to address 0 |

The firmware image is not encrypted. It is Cortex-M Thumb code containing the string `QK100`, USB ID `05AC:024F` and revision `0127`, which matches the connected keyboard.

Method: REA 6.7.0 for file inventory, `dumpbin` for the Windows program, and Ghidra 12.1.4 for the firmware (363 functions decompiled). Ghidra was run directly, not through REA.

Tags: **[O]** observed in code, **[I]** inferred, **[U]** unknown.

## Firmware command table

Commands start with `04`. The accept list is at `0x3772` and the handlers at `0x384A`. [O]

| Op | Meaning | Storage address | Max packets | QK Config uses it |
|---|---|---|---|---|
| `02` / `18` / `19` / `F0` | Session control | | | Yes |
| `05` | Read device information: VID, PID, revision | `8F80` | 2 | Not seen |
| `10` / `11` | Read / write keymap, layers 0 to 3 | `9400`, `B000`, `B400`, `B800` | 9 | Yes |
| `12` / `13` | Read / write lighting effect | `9800` | 1 | Write only seen |
| `14` / `15` | Read / write macros | `A000` | 48 / 49 | Write only seen |
| `16` / `17` | Read / write settings | `9000` | 1 | Write only seen |
| `22` / `23` | Read / write saved per-key colours | `9C00` | 9 | Write only seen |
| `26` / `27` | Read / write an unidentified block | `AC00` | 9 | Not seen |
| `28` | Set clock | | | Yes |
| `72` | Upload LCD animation | External flash | | Yes |
| `F5` | Read live key colours | | | Not used for the QK100 |
| `20` | Live lighting | | | Not used for the QK100 |
| `38`, `AB`, `E0` | [U] Do not send | | | Not seen |

Consequences:

- **Lighting, macros and settings can be read back.** The earlier design assumed they could not.
- Accepted commands set reply byte 3 to `01`; rejected ones set it to `FF`. [O]
- Ops `13`, `17`, `23` and `27` call the flash page erase routine at `0xFD0C` when the command arrives, before any data does. [O] Unplugging at that moment can lose that section. [I]
- Each apply is a flash erase and write, and flash has limited erase cycles. This supports an Apply button over live writes. [I]

## Resolved questions

| Question | Answer | Tag |
|---|---|---|
| Key code that triggers a macro | `74` to `83` = M0 to M15 (name table at `46DE60`) | O |
| Lighting byte 9 | Brightness. Its slider label is text 262, "Brightness" | O |
| Lighting byte 10 | Speed. The second slider is text 263, "Speed" | I |
| LCD pixel byte order | RGB565, low byte first (`mui.dll` `10059C80`) | O |
| LCD slots | 0 to 3 | O |

LCD slot start addresses at firmware `0x3AD8` are `498000` (slot 0), `711000` (slot 1), then 0 and `800000` with a second-bank flag set (slots 2 and 3). [O] The gap between slots 0 and 1 is 2,592,768 bytes, which holds exactly 40 frames plus the header. [I] QK Config's stock animation for the first slot has 40 frames, which fits this.

## Weaknesses in QK Config to improve on

| Finding | Evidence | What the new app does |
|---|---|---|
| Ignores most keyboard replies | A result check follows only 1 of 51 calls to the main send routine; the LCD chunk sender's result is not checked | Checks every reply, reads back, and reports failure |
| Macro limit is larger than the firmware's | App allows 3,584 bytes; firmware rejects more than 49 packets (3,136 bytes) and the block is only 3,072 bytes before the next one | Caps at 48 packets (3,072 bytes) |
| Upload can exceed a slot | Allows 128 frames for any slot; slot 0 appears to hold 40, so a longer upload would run into slot 1 [I] | Per-slot frame limit |
| A failed command is retried once after 10 ms | The keyboard ignores commands until 2 seconds of silence after an unfinished transfer, so this retry cannot work then (measured) | Repeats the whole transaction after 2.2 seconds |
| Clock sync overwrites settings | Hourly sync writes fixed sleep and response values with op `17` | Reads settings first and changes only the date and time format |
| Long frame delays wrap | Delay is halved and cut to one byte, so values over 510 ms become short | Clamps the delay |
| Does not read lighting, macros or settings back | Read ops exist in the firmware but no use was found in the QK Config code examined | Shows what is really on the keyboard |
| Macro repeat setting does nothing | The firmware's macro key always starts single-play mode [O] | Does not offer it |
| Updater runs a downloaded program | Downloads over HTTPS and opens the file; no signature-check import was found | No updater or network access |

## Still unknown

1. Meaning of ops `26`/`27`, `AB`, `E0`.
2. Which of effects 1 to 5 is which name. Needs a look at the keyboard.
3. Why the time-sync window stays open after Apply (see below).
4. Settings bytes not written by QK Config.
5. LCD image orientation, which needs a hardware test.

## Firmware decompilation results

- **Factory keymaps** for all four layers are in the firmware, 102 positions each. Layers 2 and 3 equal Base. Saved in `src-tauri/data/factory-keymap.json`. [O]
- A stored layer is used only if its byte 191 is `A5`; otherwise the factory layer applies. Code `03` means "use the layer below". [O] (function `2A08`)
- **Macros** play in pairs of records, action then delay (function `2322`). [O]
- **Six lighting effects**, 1 to 6, with 0 treated as 6, which blanks the lights (functions `3460`, `5444`, `517C`). [O]
- Brightness (byte 9) and speed (byte 10) are used as table indexes with no limit check seen. Brightness entries 0 to 5 rise from off to full. QK Config's database default of 15 reads past the table. [O]
- **No per-key colour.** Only the command handler touches the stored colours, and QK Config's `device.xml` disables the feature for the QK100. [O]
- A macro write of 49 packets would run past the macro area into the next one, so 48 is the safe limit. [I]
- Factory reset sets sleep to 1 and response to 2. [O]

## Observed UI

Pages seen: Keymap, Layouts, Documents and Macro. Key Test, Light, TFT and Settings were not captured, because the app stopped responding to simulated clicks.

- Four layers, 0 to 3, are selectable for the QK100.
- Layouts has switches for ISO Enter, split Backspace and split left Shift. Documents saves and loads a layout file.
- The window drew at 1256 x 720 inside an 1884 x 1080 frame at 150% scaling, so Windows appears to be stretching it, which looks soft. [I]
- The key picker needs scrolling at the default size.

### Time-sync window

Reported by the user: it opens, never closes, and cannot be closed until the whole app closes.

- It is modal, so it blocks the main window. [O]
- The controls it creates are two labels, four radio buttons and one Apply button. No close or cancel button was found. [O]
- The caller ignores how the window was closed. It saves the choices and queues a clock sync regardless. [O]
- Apply does ask the window to close, so why it stays open is [U]. It was not reproduced.

## When a keymap write erases

- Accepting op `11` erases nothing: the accept routine `3772` returns without calling the erase routine. [O]
- The data routine `34C0` erases a 1 KB page when a data packet lands on its start, then stores 64 bytes per packet. Each layer has its own page, so the first packet erases the layer. [O]

## Media keys and the F-row

- The firmware's key handler (`27DA`) passes F1 to F12 through unchanged. It has no F-row to media conversion.
- No layer of the factory keymap holds a media code (`B0` to `BA`).
- The keyboard uses an Apple USB ID (`05AC:024F`). A likely explanation for media keys working elsewhere is that macOS converts the F-row itself. Not tested.

## Layers and special codes

- The highest active layer wins. Code `03` falls through to the layer below, down to layer 0 (`2A08`). [O]
- `E5` to `E8` hold layers 0 to 3, `EA` to `ED` flip them. Each layer is one bit (`27DA`). Releasing `E5` clears layer 0 itself, which would leave most keys dead. [O]
- Media codes index a table of standard media functions at `10ED2`: `B0` next, `B1` previous, `B2` stop, `B3` play/pause, `B5` mute, `B6` fast forward, `B7` rewind, `B9` volume up, `BA` volume down, `C7` calculator, `CE` and `CF` screen brightness. [O]
- `FB` flips a stored mode in which the left Win and Alt keys are swapped (`244C`, `27DA`): the Windows or Mac layout. From the factory it is Fn and the backtick key. [O]

## Lighting, settings and clock in detail

Found on 2026-12-30 while planning the lighting stage. Corrects design sections 5.3 and 5.5.

| Topic | Finding | Tag |
|---|---|---|
| Effect order | 1 to 6 follow QK Config's list: Wave (`53AA`), Breathe (`51A6`), Cycle (`5248`), Bright (`5290`), Extension (`530A`), Off (`517C`). The code of 2, 4 and 6 fits its name | I |
| Lighting byte 8 | 1 = many colours, 0 = the colour in bytes 1 to 3. Which effects follow it needs a look | O |
| Lighting byte 11, direction | Copied to memory (`3460`). No code that reads it was found | I |
| Brightness and speed | The keyboard's own keys stay within 1 to 5 | O |
| Settings byte 6, sleep | 0, 1, 2, 3 count down from 600, 1200, 3000, 6000. Any other value becomes 1 (`3C3C`). QK Config's texts are 1, 2, 5 and 10 min, which fits ten counts a second | O, minutes I |
| When sleep counts | Only in the wireless modes. The main loop (`07F2`) runs the countdown (`01CC`) when the mode byte `200000DE` is not 0. In mode 0 it runs `02AA` instead, which sleeps on a USB suspend flag, and `3C3C` leaves the countdown alone | O |
| Mode byte `200000DE` | 0 = USB cable, 1 and 2 = the wireless modes. Packets to the wireless chip are skipped in mode 0 (`3CD6`) | I |
| Flag `20000051` | Also stops the countdown in the wireless modes. Nothing that sets it was found, so whether charging stops sleep is not known | O, meaning open |
| "No sleep" | QK Config has the text. This firmware has no such value | O |
| Settings byte 8, key response | Stored and loaded. No code that reads it was found | I |
| Settings bytes 9 and 10 | Time format and date order. Which value means which needs a look | I |
| Accepting op `13` or `17` | Erases the section at once, before any data (`3772`). Op `11` does not | O |
| Lights changed with the keyboard's own keys | Kept at `8000`, which no read op returns. Op `12` returns what a PC last wrote | O |
| Clock packet | Byte 2 = `5A` sets the time from bytes 3 to 8 and the weekday from byte 10. Byte 0 = `5A` selects the picture slot in byte 1 for the next op `72`; leave it 0 to set only the clock (`327C`). QK Config sends both at once (`0044F105` to `0044F1CD`) | O |
| Busy after a clock packet | The commit that follows is answered with byte 3 = `00` at first, and `01` about 16 ms after it is sent. `00` means not processed yet, so ask again; it is not a refusal | Seen on the keyboard |
| After a clock packet | The packet that sets the time also sets the page number to 0 and redraws the main page (`327C`). A picture on the screen should therefore disappear; not yet seen on a keyboard | O |
| What is lit | Six RGB lights in the bar above the screen, three on each side. This board has no lights under the keys (reported by the user; the firmware drives six) | O |
| Colour of effect 5 (Scan) | `530A` and `58A8` use one of 8 built-in colours if the colour number at `20000191` is below 8, else the rainbow. They never read the stored RGB or byte 8. `3460` sets the number to `FF` when lighting is loaded, so a PC write gives the rainbow. Only events `99` and `9A` (Light Clr+ and Light Clr-) are seen to change it | O |
| Several chosen colours | Not possible. Lighting holds one RGB (`3460`), and many colours come from fixed tables in the firmware | O |
| Live lighting, op `20` | Accepted, but `34C0` drops the data when the flag at `200000B7` is set, which op `20` does. The output buffer `20001D4A` is filled only by `5570` from the built-in effects | O |
| Smoothness of the effects | Scan switches lights fully on or off, two at a time, with no fade (`58A8`). Breathe has 64 levels up and down (table at `1141F`), multiplied by the brightness and cut to whole numbers (`5570`), so low brightness leaves fewer steps. No stored value changes this | O |
| Caps Lock light | While Caps Lock is on, `5570` draws lights 0 to 2 with red, green and blue all equal to the brightness: white, dimmer at lower brightness. No stored value sets the colour | O |
| Num Lock light | Lights 3 to 5 are drawn white the same way. The code does it while the Num Lock bit is 0, which looks like "off"; the user describes "on". Needs a look | O, meaning open |

The keyboard as read: effect 4, colour `FF0000`, one colour, brightness 1, speed 3; sleep 2, byte 7 = 7, byte 8 = 2, bytes 9 and 10 = 0.

## Screen pictures in detail

Added 2026-12-31, from the firmware and QK Config's upload routine (`43A2F6`). `hardware-checks.md` has what a real keyboard confirmed.

| Item | Finding | Tag |
|---|---|---|
| Slot addresses | Slot 0 `498000` and slot 1 `711000` in the first memory chip; slots 2 and 3 at `0` and `800000` in a second one (`384A`) | O |
| Empty slot | Slots 2 and 3 show a page with the QK logo if the number of frames is 0, or if it and the first delay are `FF`. Slots 0 and 1 are not checked (`EA14`) | O |
| Slot choice | Op `72` does not name a slot. The one selected before by a clock packet is used, slot 0 after a start (`327C`, `384A`). Any number above 3 leaves the address from before in use | O |
| Op `38` | Uploads to address 0 of the chip last used. Must never be sent | O |
| Chunk | 4096 bytes. The keyboard erases one 4 KB sector, writes it, then answers `01 5A 02` on interface 2 (`32EC`, `698A`) | O |
| Start of an upload | Erases nothing by itself. The first chunk replaces the header | O |
| Stalled upload | Given up after 2000 timer steps without data, 2 seconds as measured for other ops (`3BD6`). Chunks already written stay | O |
| End of an upload | The keyboard switches to the slot just written | O |
| Room | Slot 0 has 2,592,768 bytes up to slot 1: 633 chunks, exactly 40 frames. 128 frames in slot 1 end at `EFB000`. In the second chip, 128 frames in slot 2 end at `7EA000`, before slot 3. Pictures in slots 2 and 3 do not disturb each other on a real keyboard; not checked with 128 frames | O |
| Delays, slot 1 | Units of 2 ms. Values below 16 (32 ms) are played as 25 (50 ms) (`EF92`) | O |
| Delays, slot 0 | The stored ones are not used. The frame time falls from 250 to 25 units, 500 to 50 ms, by the keys pressed in the last full second: 0, 1 to 3, 4 to 8, 9 to 12, or more give 500, 166, 82, 62, 50 ms (`0476`, counted in `27DA`). The other slots never do this (`EF92`) | O |
| Reading pictures back | No command for it was found | I |
| QK Config's own pictures | `led\qk100\0.gif`: 40 frames, 40 ms. `1.gif`: 94 frames, 20 ms, so it plays at 50 ms. Both 135 x 240 | O |
| Slots in QK Config | Its data file lists two layers for the QK100, with those two pictures | O |

## Bluetooth and battery, 2026-12-31

| Topic | Finding | Tag |
|---|---|---|
| Name over Bluetooth | `QK100 BT`, Bluetooth LE, with the same USB ID as on the cable | O |
| What it offers there | Keyboard, media, system and mouse collections only. The interfaces for commands (`FF13`) and pictures (`FF68`) are missing, so the app's way of configuring does not work | O |
| Cable while in Bluetooth mode | Windows shows no USB device, even with the cable in (the user reported it plugged in) | O |
| Battery | A gauge chip gives the level: `FC40` reads its registers 4 and 5 and scales them to 0 to 100. `0476` refreshes it from its timer, and `3CD6` sends it to the wireless chip as message `A7` | I |
| Other battery values | The firmware also reads the voltage (`F958`) and what looks like the temperature (`F930`), and keeps both to itself. It reads no cycle count or battery health. No command was found that returns any battery value over the cable | I |
| Battery in Windows | Property `{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2` of the `BTHLE` device. It read 100. Another value has not been seen yet | O |
| Connected or not | Property `{83DA6326-97A6-4088-9453-A1923F573B29} 15` of the same device. Its value while the keyboard sleeps or is off has not been seen yet | O |
