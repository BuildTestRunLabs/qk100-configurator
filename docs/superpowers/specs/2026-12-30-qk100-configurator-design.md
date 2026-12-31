# QK100 Configurator: Design

Date: 2026-12-30
Status: design approved 2026-12-30, then revised the same day with firmware findings. No app code exists yet.
Evidence: [reverse engineering findings](../../research/2026-12-30-qk100-reverse-engineering.md)

## 1. Intent

Replace QK Config 1.7.3.2 for one keyboard, the QK100 tri-mode. QK Config works but is awkward to use, and QwertyKey Studio does not list this keyboard. The replacement must be clean, modern, fast, and have a UI that works without surprises.

### Goals

1. Cover what QK Config does for the QK100: key remapping, lighting effects, macros, LCD animations, clock and device settings.
2. Show clearly what is on the keyboard, what is an unsaved edit, and whether an apply worked.
3. Never leave the user guessing after a failure: every error says what happened and what state the keyboard is in.

4. Work for any QK100 owner, not only the author. The user wants to share it.

### Non-goals

- Firmware flashing. A failed flash could disable the keyboard. The device already reports revision 1.27, the latest version supplied. The vendor's updater remains the tool for this.
- Other QK models. They share USB ID `05AC:024F` but have different layouts.
- Configuration over Bluetooth or 2.4 GHz. The app needs the USB cable. It does say when the keyboard is on Bluetooth, with its battery level, from what Windows reports.
- Per-key colour and the music visualiser. QK Config's `device.xml` disables them for the QK100 (`userlightmode`, `customlight` and `music` are all 0), and nothing in its firmware uses the stored per-key colours.
- Vendor update checks, accounts, telemetry, or any network access.

### Anti-goals

The project has failed, even if it technically works, if:

- a click appears to do nothing, or the UI freezes while the keyboard is busy;
- the app shows a setting as applied when the keyboard did not accept it;
- a remap leaves the user unable to type or unable to undo it.

## 2. Constraints

- Windows 11, x86-64. Rust 1.100, Node 24 and WebView2 are already installed. The Tauri CLI is not; add it as a project dev dependency.
- The protocol comes from static analysis of QK Config and the keyboard's own firmware image. No command has been sent to the keyboard yet. Section 5 marks what is still unproven.
- QK Config must be closed while this app is writing. Two programs interleaving commands could corrupt a transfer.
- The app does not bundle QK Config's images, fonts or binaries.
- Nothing specific to one owner is built in: defaults come from the firmware, and personal data stays in that person's app data folder.
- Writing is enabled only for firmware revision `0127`, the one analysed. On any other revision the app opens view-only, says why, and names the vendor's updater. It does not flash anything.
- The installer must work on a clean Windows 11 PC without developer tools, including one without WebView2.

## 3. Approaches considered

| Approach | For | Against |
|---|---|---|
| **Rust + Tauri 2 (chosen)** | Most polished UI; the whole UI can be tested in a browser against a simulated keyboard | WebView2 uses more memory than native drawing |
| Rust + egui | Single small native executable | Plainer look; more custom work for the key map and LCD editor |
| Blood + its `ui` package | Native GPU UI, small binaries | Pre-alpha, experimental on Windows, no USB HID package found, needs Clang |

The user chose Rust + Tauri.

## 4. User experience

One window, minimum 1100 x 720, following the Windows light or dark setting.

```
+----------------------------------------------------------------------+
| QK100  * Connected, fw 1.27          [Profile: Default v]            |
+----------+-----------------------------------------------------------+
| Keys     |  Layer: [0 Base] [1 Fn] [2] [3]                           |
| Lighting |  +-----------------------------------------------------+  |
| Macros   |  | Esc  F1 F2 F3 F4  F5 F6 F7 F8  F9 ... Del End Ins   |  |
| Screen   |  | `  1  2  3  4  5  6  7  8  9  0  -  =  Bksp  Num /  |  |
| Settings |  | ...          live key map, click to select ...      |  |
|          |  +-----------------------------------------------------+  |
|          |  Caps Lock ->  [search: "ctrl"            ]               |
|          |  Basic | Media | Mouse | Lighting | Layers | Macros        |
+----------+-----------------------------------------------------------+
| 2 unsaved changes            [Undo] [Redo] [Discard]  [Apply]        |
+----------------------------------------------------------------------+
```

### Shared behaviour

- **Draft model.** Edits change a draft. Nothing reaches the keyboard until Apply. The bottom bar lists the number of changes and is present on every tab.
- **Apply** sends only the sections that changed (keys, lighting, macros, settings) and shows progress per section. If one fails, the sections already applied stay applied, the failed one stays in the draft, and the message names it.
- **Undo and redo** cover all draft edits in the session.
- **Disconnected.** Editing still works; Apply is disabled with the reason beside it. Reconnecting does not discard the draft.
- **Keyboard and screen reader access.** Every control is reachable by keyboard with a visible focus ring. Keys in the key map have text labels. Reduced-motion is respected.

### Window rules

These respond to faults seen in QK Config, including the user's report that its time-sync window cannot be closed without quitting the app.

- No floating windows for settings. Options such as clock format sit on the Settings page.
- The only pop-ups are file pickers and short confirmations. Every confirmation has Cancel and closes with Esc.
- Closing or cancelling never changes anything or sends anything.
- No pop-up waits for the keyboard. Keyboard work happens in the background with its status in the bottom bar.
- Every action ends in a visible result: done, failed with a reason, or cancelled.
- The app can always be closed. If an upload is running, it asks once, then stops cleanly.
- The window resizes, and stays sharp at any Windows display scale.

A UI test must cover each rule, including pressing Esc on every pop-up while the simulated keyboard is not responding.

### Keys

- Four layers, 0 to 3, as in QK Config. Layer 0 is Base and layer 1 is Fn. From the factory, layers 2 and 3 are copies of Base and no key reaches them.
- On layers 1 to 3 a key can be set to "Same as layer below" (code `03`).
- **Media keys preset:** one action that puts previous, play, next, mute, volume down and volume up on Fn+F7 to F12. The factory Fn layer has no media keys. macOS supplies them itself because the keyboard uses an Apple USB ID; Windows does not. An optional layer toggle can put them on the plain F-row.
- **Key test:** a mode that lights each key on the map as it is pressed. It sends nothing to the keyboard.
- **Physical layout:** options for ISO Enter, split Backspace and split left Shift, which change the key map drawn.
- Click a key, then choose from a searchable list or press "Record" and type the key wanted. Changed keys are marked; right-click resets a key to its default.
- Risky functions are labelled and need a confirmation when assigned: `Reset` (F8) and the connection keys (`Mode`, `BT1` to `BT3`, `2.4G`).
- **Lockout guard.** Apply warns if the draft leaves no way to type any letter, Enter, Esc or Backspace, or no key that reaches the Fn layer. The mouse can always operate the whole app, including "Restore default keys".

### Light bar

- The board has six lights in the bar above the screen and none under the keys.
- Six effects: Wave, Breathe, Cycle, Bright, Scan (QK Config: Extension) and Off. Brightness and speed 1 to 5. One colour or many for Wave and Breathe, one colour for Bright, their own colours for the others. Every effect shows the same choice, with what it cannot do switched off; Bright shows only one colour.
- The white Caps Lock and Num Lock lights are drawn by the firmware over the bar. Their colour cannot be changed.
- No direction control: the firmware does not appear to use the value.

### Macros

- Sixteen slots. Record from the keyboard, or add key, mouse-button and delay steps by hand. Steps can be reordered and edited.
- Macros play once per press; the firmware's macro key always starts them in single-play mode.
- A bar shows how much of the keyboard's macro memory is used. Saving over the limit is refused before anything is sent.

### Screen

- 135 x 240 portrait LCD. Import GIF, PNG or JPEG, then fill or fit, move, and set one speed. Reordering and deleting frames, and a delay for each, may follow.
- Limit of 40 frames in slot 0 and 128 in the others.
- The library is a folder of picture files inside the backup folder. The app remembers which of them it sent to each slot.
- Before a picture is replaced or its slot cleared, the app offers to save its copy of what was sent, as a PNG that moves. The box is ticked unless the library has the file. Without a copy it asks first.
- Clearing slots 2 and 3 sends one chunk of `FF`, which the firmware takes as an empty slot. Slots 0 and 1 have no such check, so they get one black frame. A longer GIF asks whether to trim the end or drop frames evenly.
- Two original animations come with the app, drawn by code and under its MIT license.
- Upload has its own button and progress bar, separate from Apply, because it takes longer.
- Drawing tools and text overlays from QK Config are left out of version 1.

### Settings

- Sleep after 1, 2, 5 or 10 minutes (wireless only), clock, 12/24-hour, date order. No key response level: the firmware does not appear to use the value.
- Clock sync is on unless turned off. It runs on connect and once a day, because the keyboard then leaves the picture for its clock page, while the app is running, also in the tray; a failed sync is tried again after 5 minutes. It must not change the sleep or response settings (see 5.5).
- Close to the tray (on), minimise to the tray (off), start with Windows (off), as in SockWatch. Without a tray icon, closing quits. A window closed before its page has loaded follows the same choice. In the tray the window is let go of to free its memory, unless it holds unsaved changes or a save is running; then it is only hidden. Unsaved changes are also kept on disk, for a shutdown.
- Backups to keep: all (default) or the newest 1 to 999. Deletes after a good save, never the newest, never while a save is unfinished, and asks before a new number deletes any.
- Import from QK Config, export and import a profile file, restore defaults.

## 5. Keyboard protocol

Confidence: **A** read directly from the code path, **B** inferred from surrounding code, **C** unknown. Every item needs one hardware check before the app relies on it.

### 5.1 Device identification

Match all of: VID `05AC`, PID `024F`, product string exactly `QK100`, and the two vendor interfaces below. Any mismatch means no writes. (A, read from the live device)

| Interface | Usage | Use | Report size, including report ID 0 |
|---|---|---|---|
| 3 | `FF13:0001` | Commands, feature reports | 65 |
| 2 | `FF68:0061` | LCD data, output reports | 4097 out, 65 in |

### 5.2 Transactions

Offsets below are into the 64-byte payload, after the report ID.

1. `04 18` begin
2. `04 <op>` with parameters. Byte 8 is normally the number of data packets.
3. Data packets of 64 bytes
4. `04 02` commit
5. `04 F0` finish (keymap and lighting only)

A keymap read is shorter: send `04 10`, check the acknowledgement, fetch each 64-byte packet with a feature-report read 10 ms apart, wait 36 ms, then send `04 02`. There is no `04 18` first. (A) Other reads are assumed to work the same way (B).

For control packets, QK Config waits 10 ms, reads a feature report, and treats payload byte 3 equal to 1 as success, retrying once. Data packets are 10 ms apart. (A) It mostly ignores failed acknowledgements; this app must not.

Measured on hardware: a reply must repeat the command's first three bytes, and the commit reply carries a checksum of the transfer. After an unfinished transfer the keyboard needs 2 seconds of silence before it accepts anything, so the app retries whole transactions after 2.2 seconds rather than single commands after 10 ms.

### 5.3 Operations

| Op | Purpose | Data | Confidence |
|---|---|---|---|
| `10` | Read a keymap layer | Request: byte 2 = layer, byte 8 = 3. Returns 3 packets | A |
| `11` | Write a keymap layer | Byte 2 = layer. 3 packets: 192 bytes, one code per key position; unused positions `03`, byte 191 = `A5` | A |
| `05` | Read device information | Returns VID, PID and revision. The first command to try on hardware | A |
| `12` | Read lighting effect | 1 packet, same layout as `13` | A, layout B |
| `14` | Read macros | Up to 48 packets, same layout as `15` | A, layout B |
| `16` | Read settings | 1 packet, same layout as `17` | A, layout B |
| `13` | Lighting effect | 1 packet: 0 = effect, 1 to 3 = RGB, 8 = colour type, 9 = brightness, 10 = speed, 11 = direction, 14 and 15 = `AA 55`. Brightness and speed are table indexes: use 1 to 5 | A |
| `19`, then `15` | Write all macros | See 5.4 | A |
| `17` | Device settings | See 5.5 | B |
| `28` | Set clock | 1 packet: `5A, slot, 5A, year-2000, month, day, hour, minute, second, 00, weekday`, `AA 55` at 62 | A |
| `72` | Upload LCD animation | See 5.6 | A |
| `20` | Lighting-related live mode | Not used | C |

The QK100 has six effects, 1 to 6. The firmware treats 0 as 6, which blanks the lights. (A) QK Config's names in list order are Wave, Breathe, Cycle, Bright, Extension, Off; all six match, seen on the keyboard; this app calls Extension "Scan". (A) The 20 rows in QK Config's database are shared by all models.

The firmware can read back every section the app writes, except LCD animations and the clock. The app reads all of them on connect and verifies each write. Only the LCD tab says "last uploaded from this PC".

Never send `20`, `22`, `23`, `26`, `27`, `38`, `AB`, `E0` or `F5`. Their purpose is unknown or they do nothing useful on this keyboard. `38` starts an LCD upload like `72`, but to address 0, where the keyboard's own graphics may be.

### 5.4 Macros

One block holds all macros; the maximum is 3,072 bytes (48 packets). QK Config allows 3,584, but the firmware rejects blocks that large.

- From byte 0: one 4-byte entry per macro, whose first two bytes are the body offset, little-endian. The first body is at 400.
- Body: event count (2 bytes, little-endian), 6 bytes of zero, then 4 bytes per event: delay low, delay high, code, action.
- Actions: `50` delay, `B0` key down, `30` key up, `90` mouse down, `10` mouse up. Mouse codes: 1 left, 2 right, 4 middle, with right and middle to be confirmed (B).
- **Records must alternate: one action, then one delay.** The player reads them in pairs, taking the action from the first and the wait from the second. Two actions in a row would be played wrongly. The app always writes a delay after each action, 0 if none, and the event count includes both. (A)
- The block is padded to 64-byte packets ending in `AA 55`. Byte 8 of op `15` is the packet count.

Key codes `74` to `83` trigger macros M0 to M15. (A) The firmware has no way to receive a repeat count, so repeat is left out.

### 5.5 Settings

QK Config has two writers for op `17`:

| Byte | Settings page | Clock sync |
|---|---|---|
| 6 | sleep time | fixed `02` |
| 7 | not set | fixed `07` |
| 8 | key response level | fixed `02` |
| 9, 10 | not set | 12/24-hour, date order |
| 12 to 14 | layout flags | not set |

As read, its hourly clock sync overwrites the chosen sleep and response values. This app reads the packet from the keyboard, changes only the wanted bytes, and writes it back. The meaning of byte 7 is unknown (C). Newer details are in the research notes, "Lighting, settings and clock in detail".

### 5.6 LCD animation

- Header of 256 bytes, filled with `FF`: byte 0 = frame count, byte 1 onward = one delay per frame in units of 2 ms. Clamp to 32 to 500 ms: the firmware plays anything shorter at 50 ms. Slot 0 ignores the delays and follows typing speed.
- Then each frame as 135 x 240 RGB565, 64,800 bytes. Low byte first (A). Rows from top to bottom, each from left to right, as the first upload showed.
- The slot is selected first, in a transfer of its own: op `28`, then a packet with `5A` in byte 0 and the slot in byte 1, then op `02`. Byte 2 stays 0, so the clock is not set.
- Op `72`: bytes 8 and 9 = chunk count, little-endian. It cannot name a slot. Slots 0 to 3 are shown as 1 to 4. Slot 0 holds 40 frames; the app allows 128 in each of the others.
- Send 4096-byte chunks on interface 2, padded with `FF`, and wait for the answer `01 5A 02` after each, up to 1500 ms. One takes about 156 ms. After a lost answer, start again from the first chunk. Then wait 80 ms and commit.
- A full 128-frame animation is 2,026 chunks. An interrupted upload may leave a corrupt animation, so the app keeps the frames and offers to send them again.

### 5.7 Key positions and codes

- Standard keys use USB HID usage codes. Modifiers and special functions use vendor codes, for example `A0` left Ctrl, `A1` left Shift, `A2` left Alt, `A3` left Win, `E6` Fn (hold), `B9` volume up, `9D` lighting toggle, `AB` / `AC` LCD previous and next.
- Key rectangles and positions are in `src-tauri/data/layout.json`: 99 drawn keys with unique positions and no overlaps, plus three positions used by ISO and split layouts (110, 111, 129).
- Layer keys: `E5` to `E8` hold layers 0 to 3, `EA` to `ED` toggle them. Assigning one warns if the target layer is empty.
- Factory codes for all four layers are in `src-tauri/data/factory-keymap.json`, taken from the firmware.
- **A stored layer counts only if byte 191 is `A5`.** Without it the keyboard ignores the stored bytes and uses the factory layer, so the app must show the factory layer in that case. (A)

## 6. Architecture

```
Svelte + TypeScript UI  --Tauri commands-->  app state (Rust)
        ^                                         |
        +-------- progress/connection events -----+
                                                  v
                                 protocol: pure encode/decode
                                                  v
                              Transport trait: HID | Simulator
```

| Part | Responsibility |
|---|---|
| `protocol` | Turns typed values into packets and back. No I/O, so it is fully unit-tested |
| `transport` | `HidTransport` using the `hidapi` crate, and `SimTransport`, an in-memory QK100 that can inject failures |
| `device` | One worker thread owns the keyboard. Runs transactions in order, checks acknowledgements, emits progress |
| `store` | Profiles as JSON in the app data folder, written to a temporary file and then renamed |
| `import` | Reads a copy of `qk100_data_v5.db`; never modifies the original |
| UI | Draft state, undo history, five tabs. Holds no protocol knowledge |

Rules:

- One worker thread means no two transactions can interleave.
- On connect, if the keyboard differs from the open profile, the keyboard's keymap is shown and the user chooses whether to load the profile as a draft. Nothing is applied automatically, except the clock if sync is on.
- Clock sync stays off until its packet has passed the hardware check.
- The device is polled once a second for connection changes.
- Before the first write, every readable section is saved as a backup the user can restore.
- The firmware erases a section when a write command arrives, before the data. The app keeps the old and new contents on disk until the write is verified, so an interrupted write can be repeated. Layers the write did not reach are read from the keyboard again, because another program may have changed them.
- The keyboard's own keys change the lights but not the stored lighting. "Send again" writes the saved lighting once more, unchanged.
- "Restore default keys" uses the bundled default map (5.7). "Restore backup" uses the layers saved on first connect. They are separate actions.
- A keymap write starts from the bytes just read, changes only the edited positions, and reads the layer back to verify.
- Unplugging mid-transfer ends the transaction with an error. Reconnecting starts from a fresh read.
- If `DeviceDriver.exe` is running, Apply and Upload are disabled with a message to close it. The app does not close it.
- Tauri permissions are limited to this app's own commands and the file dialogs. Content security policy blocks remote content.
- Imported images are size-checked before decoding, and imported profiles are validated before use.

## 7. Testing

- **Protocol:** unit tests for each packet against bytes worked out from the disassembly, plus encode/decode round trips.
- **Device:** tests against the simulator for success, rejected acknowledgement, timeout, and unplugging at each stage.
- **UI:** Playwright runs every tab against the simulator, including undo, failed apply, disconnect mid-edit, keyboard-only use, and both themes.
- **Hardware:** a manual checklist, run with the user, for each operation in section 5.

Performance targets, measured on this PC: window usable within 1.5 seconds, UI response to a click within 100 ms, including during an LCD upload.

## 8. Build order

Each stage ends with something that can be checked.

| Stage | Result | Check |
|---|---|---|
| 1. Read only | Project scaffold, layout data, connection, read-back of every section | App shows the keyboard's real state; nothing but read requests, and the commit QK Config itself sends after a read, reaches the keyboard |
| 2. First write | Change one position on layer 3, which no factory key reaches, verify, restore. Then the same for one Fn-layer key | **Needs the user's go-ahead just before it runs.** Read-back matches; key behaves; original restored |
| 3. Keys tab | Full remapping with backup and restore | Checklist passes on hardware |
| 4. Lighting and settings | Effects, sleep, clock | Effect names and spare bytes in 5.5 resolved |
| 5. Screen | Import, edit, upload | Corner pattern correct; user GIF plays |
| 6. Macros | Record, edit, assign | Macro plays; oversize macro refused |
| 7. Finish | QK Config import, installer, README, docs | Clean install works on a second PC, ideally with another owner's keyboard, including one on different firmware. A licence is chosen. The installer is unsigned, so Windows may show a warning |

Stop condition: if stage 2 does not behave as predicted, stop writing to the keyboard and return to analysis. A fallback is to capture QK Config's own USB traffic, which would need a capture tool and the user's agreement to install it.

## 9. Decisions

**Made by the user:** Rust with Tauri; replace QK Config for the QK100; clean, modern, fast, dependable UI.

**Proposed here, open to change:**

1. No firmware flashing, other models, or wireless configuration.
2. Apply button with a draft, not live changes on every click.
3. LCD drawing and text tools are left out of version 1.
4. "Open program", "open website" and "send text" key actions are left out. QK Config lists them in its text file, but the QK100 key writer only sends key codes, so they would need a background program.
5. Svelte for the UI and JSON files for profiles.
6. Working name "QK100 Configurator". The app does not use QwertyKey branding.

**Left to the builder:** visual styling within section 4, component structure, exact wording, and test tooling details.

## 10. Project setup, after approval

The folder is not a git repository yet. Stage 1 creates one, adds `CLAUDE.md` and `CODE_INDEX.md` from the workspace templates, and adds the project to the workspace project table. Nothing is published.

## Release

Free, on the buildtestrunlabs GitHub account, once the app fully works. Needs a `README.md` with screenshots, build and install instructions, a license, an installer tested on a clean PC, and a check that no commit holds personal details.
