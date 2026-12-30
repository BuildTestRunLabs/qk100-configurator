# QK100 Configurator Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A desktop app that connects to the QK100, shows what is really stored on it, and has a proven, reversible way to write a key layer.

**Architecture:** A Rust core encodes packets (`protocol`), moves them (`transport`: real HID or simulator) and runs transactions on one worker thread (`device`). Tauri 2 exposes it to a Svelte UI. Writing is exercised only against the simulator until Task 9, which the user runs with the implementer.

**Tech Stack:** Rust 1.100, Tauri 2, `hidapi`, `serde`, Svelte 5, TypeScript, Vite, Vitest, Playwright.

**Spec:** `docs/superpowers/specs/2026-12-30-qk100-configurator-design.md`, stages 1 and 2. Evidence: `docs/research/2026-12-30-qk100-reverse-engineering.md`.

**Later plans:** stages 3 to 7 (Keys editor, Lighting and Settings, Screen, Macros, Finish) each get their own plan once Task 9 has shown the protocol works.

## Global Constraints

- Match all of: VID `05AC`, PID `024F`, product string exactly `QK100`, usages `FF13:0001` and `FF68:0061`. Any mismatch: do not open the device.
- Payloads are 64 bytes, sent as 65 with report ID `00` first. Offsets in this plan are into the payload.
- The only ops this plan may send: `02`, `05`, `10`, `11`, `12`, `14`, `16`, `18`, `F0`. Op `11` and `F0` reach real hardware only in Task 9.
- Wait 10 ms between packets and before reading a reply. A reply must repeat the command's first 3 bytes with byte 3 = `01`. On any other reply or a wrong checksum, wait 2200 ms and repeat the whole transaction, 3 attempts in all.
- Do not talk to the keyboard while `DeviceDriver.exe` is running.
- No network access, telemetry, firmware flashing, or QK Config images, fonts or binaries.
- Window: minimum 1100 x 720, resizable, sharp at any display scale, follows the Windows light or dark setting.
- No pop-up waits for the keyboard. Every pop-up has Cancel and closes with Esc.
- Plain technical language in all text. No em dashes, no emoji.
- Update `CODE_INDEX.md` in the same commit as any function added, moved, renamed or removed.

## Review Focus

1. The cable is unplugged partway through a read: the UI shows "Disconnected" within 2 seconds, keeps the last data marked as old, and reconnects by itself. (Task 5)
2. QK Config is already open when the app starts: the app says to close it, sends nothing, and carries on once it closes. (Task 5)
3. Another QK keyboard with the same USB ID is plugged in: it is never opened. (Task 4)
4. A layer was never programmed, so it reads as zeros: the UI shows the factory keys, not a blank keyboard. (Task 2)
5. A write is interrupted after the keyboard erased the layer: the original is still on disk and can be written back. (Task 8)

## File Structure

| File | Responsibility |
|---|---|
| `src-tauri/src/protocol.rs` | Packet building and parsing. No I/O |
| `src-tauri/src/keymap.rs` | `Layer` type, factory layers, layout data |
| `src-tauri/src/transport.rs` | `Transport` trait and `HidTransport` |
| `src-tauri/src/sim.rs` | `SimTransport`, an in-memory QK100 with faults |
| `src-tauri/src/device.rs` | Transactions: read a section, write a layer |
| `src-tauri/src/worker.rs` | The thread that owns the keyboard; connection state |
| `src-tauri/src/backup.rs` | Saving and loading backups |
| `src-tauri/src/lib.rs` | Tauri commands and events |
| `src-tauri/src/bin/probe.rs` | Command-line tool for hardware checks |
| `src/lib/api.ts` | Typed wrappers for commands and events |
| `src/lib/keycodes.ts` | Code to label table |
| `src/lib/KeyMap.svelte`, `src/App.svelte` | UI |

---

### Task 1: Project scaffold and packet protocol

**Files:**
- Create: Tauri 2 + Svelte + TypeScript scaffold in the project root, `.gitignore`, `CLAUDE.md`, `CODE_INDEX.md`, `src-tauri/src/protocol.rs`
- Modify: workspace `../CLAUDE.md` (add a row to the Projects table)

**Interfaces:**
- Produces:
  - `type Payload = [u8; 64]`
  - `enum Section { DeviceInfo, Keymap(u8), Lighting, Macros, Settings }`
  - `Section::packets(self) -> u8`: 1, 3, 1, 48, 1 in the order above
  - `fn read_request(s: Section) -> Payload`, `fn write_keymap_request(layer: u8) -> Payload`
  - `fn begin() -> Payload`, `fn commit() -> Payload`, `fn finish() -> Payload`
  - `fn is_ack(sent: &Payload, reply: &Payload) -> bool`
  - `struct DeviceInfo { vid: u16, pid: u16, revision: u16 }`, `fn parse_device_info(data: &[u8]) -> Option<DeviceInfo>`

- [ ] **Step 1: Run `git init -b main`, scaffold with `npm create tauri-app@latest` (Svelte, TypeScript, npm) in a temporary folder, and move the result beside `docs/`**

Identifier `local.qk100.configurator`, title "QK100 Configurator". `.gitignore` covers `node_modules`, `dist`, `target`, `graphify-out`. Fill `CLAUDE.md` and `CODE_INDEX.md` from `../_templates/`.

- [ ] **Step 2: Set the window to 1240 x 800, `minWidth` 1100, `minHeight` 720, `resizable` true, and a content security policy of `default-src 'self'; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost`**

Run: `npm run tauri dev`
Expected: a window opens, resizes, and its text is sharp at the current display scale.

- [ ] **Step 3: Write failing tests in `protocol.rs`**

```rust
#[test]
fn requests_match_the_analysed_bytes() {
    let r = read_request(Section::Keymap(2));
    assert_eq!((r[0], r[1], r[2], r[8]), (0x04, 0x10, 2, 3));
    assert_eq!(read_request(Section::DeviceInfo)[1], 0x05);
    assert_eq!(read_request(Section::Lighting)[1], 0x12);
    let m = read_request(Section::Macros);
    assert_eq!((m[1], m[8]), (0x14, 48));
    assert_eq!(read_request(Section::Settings)[1], 0x16);
    let w = write_keymap_request(3);
    assert_eq!((w[1], w[2], w[8]), (0x11, 3, 3));
    assert_eq!(begin()[..2], [0x04, 0x18]);
    assert_eq!(commit()[..2], [0x04, 0x02]);
    assert_eq!(finish()[..2], [0x04, 0xF0]);
}

#[test]
fn only_one_means_accepted() {
    let mut p = [0u8; 64];
    assert!(!is_ack(&p));
    p[3] = 0xFF;
    assert!(!is_ack(&p));
    p[3] = 1;
    assert!(is_ack(&p));
}

#[test]
fn device_info_from_the_firmware_image() {
    let d = parse_device_info(&[0x40, 0x30, 0, 0, 0xAC, 0x05, 0x4F, 0x02, 0x27, 0x01]).unwrap();
    assert_eq!((d.vid, d.pid, d.revision), (0x05AC, 0x024F, 0x0127));
    assert!(parse_device_info(&[0xAC]).is_none());
}
```

- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml protocol`.** Expected: FAIL, names not found.
- [ ] **Step 5: Implement the interface above in `protocol.rs`. All unnamed bytes are 0.**
- [ ] **Step 6: Run the same command.** Expected: 3 passed.
- [ ] **Step 7: Commit:** `feat: scaffold app and add packet protocol`

### Task 2: Layers, factory keys and layout

**Files:**
- Create: `src-tauri/src/keymap.rs`
- Uses: `src-tauri/data/factory-keymap.json` (`layers`: 4 arrays of 192), `src-tauri/data/layout.json` (`keys`: position, name, x, y, w, h; `extraPositions`)

**Interfaces:**
- Produces:
  - `struct Layer(pub [u8; 192])`
  - `Layer::from_bytes(&[u8]) -> Option<Layer>`: needs exactly 192 bytes
  - `Layer::is_programmed(&self) -> bool`: byte 191 is `0xA5`
  - `Layer::effective(&self, index: usize) -> Layer`: itself if programmed, otherwise the factory layer
  - `Layer::with_key(&self, index: usize, position: u8, code: u8) -> Layer`: starts from `effective`, turns `00` into `03`, sets byte 191 to `A5`
  - `fn factory(index: usize) -> Layer`
  - `struct KeyShape { position: u8, name: String, x: u16, y: u16, w: u16, h: u16 }`, `fn layout() -> Vec<KeyShape>`

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn unprogrammed_layer_shows_factory_keys() {
    let blank = Layer([0; 192]);
    assert!(!blank.is_programmed());
    assert_eq!(blank.effective(0).0[1], 0x29); // Esc
    assert_eq!(blank.effective(1).0[38], 0xF4); // Fn+Q = BT1
}

#[test]
fn with_key_changes_one_position_and_marks_the_layer() {
    let f = factory(1);
    let l = Layer([0; 192]).with_key(1, 13, 0x04);
    assert_eq!((l.0[13], l.0[191]), (0x04, 0xA5));
    for p in (0..191).filter(|p| *p != 13) {
        assert_eq!(l.0[p], if f.0[p] == 0 { 0x03 } else { f.0[p] }, "position {p}");
    }
}

#[test]
fn every_drawn_key_has_one_position_and_a_factory_code() {
    let keys = layout();
    let unique: std::collections::HashSet<_> = keys.iter().map(|k| k.position).collect();
    assert_eq!((keys.len(), unique.len()), (99, 99));
    assert!(keys.iter().all(|k| factory(0).0[k.position as usize] != 0));
}
```

- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml keymap`.** Expected: FAIL.
- [ ] **Step 3: Implement. Embed both JSON files with `include_str!` and parse once with `LazyLock`.**
- [ ] **Step 4: Run again.** Expected: 3 passed.
- [ ] **Step 5: Commit:** `feat: add layers, factory keymap and layout data`

### Task 3: Simulator and section reads

**Files:**
- Create: `src-tauri/src/transport.rs` (trait and error only), `src-tauri/src/sim.rs`, `src-tauri/src/device.rs`

**Interfaces:**
- Consumes: Task 1 `protocol`, Task 2 `Layer`
- Produces:
  - `enum LinkError { Disconnected, Rejected, Corrupt }`
  - `trait Transport: Send { fn send(&mut self, p: &Payload) -> Result<(), LinkError>; fn receive(&mut self) -> Result<Payload, LinkError>; fn pause(&mut self, ms: u64); }`
  - `enum Fault { Reject(u32), DisconnectAfter(u32) }`: reject the next n commands; fail everything after n sends
  - `SimTransport::new() -> Self` (a factory-fresh QK100), fields `pub layers: [[u8; 192]; 4]`, `pub sent: Vec<Payload>`, `pub fault: Option<Fault>`; its `pause` does nothing
  - `fn read_section(t: &mut dyn Transport, s: Section) -> Result<Vec<u8>, LinkError>`
  - `fn read_layer(t: &mut dyn Transport, index: u8) -> Result<Layer, LinkError>`

- [ ] **Step 1: Write failing tests in `device.rs`**

```rust
#[test]
fn reading_a_layer_sends_only_the_request_and_commit() {
    let mut sim = SimTransport::new();
    sim.layers[1] = Layer([0; 192]).with_key(1, 13, 0x04).0;
    assert_eq!(read_layer(&mut sim, 1).unwrap().0[13], 0x04);
    let ops: Vec<u8> = sim.sent.iter().map(|p| p[1]).collect();
    assert_eq!(ops, [0x10, 0x02]);
}

#[test]
fn one_rejection_is_retried_and_two_fail() {
    let mut sim = SimTransport::new();
    sim.fault = Some(Fault::Reject(1));
    assert!(read_layer(&mut sim, 0).is_ok());
    sim.fault = Some(Fault::Reject(2));
    assert_eq!(read_layer(&mut sim, 0).unwrap_err(), LinkError::Rejected);
}

#[test]
fn unplugging_reports_disconnected() {
    let mut sim = SimTransport::new();
    sim.fault = Some(Fault::DisconnectAfter(1));
    assert_eq!(read_section(&mut sim, Section::Macros).unwrap_err(), LinkError::Disconnected);
}
```

- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml device`.** Expected: FAIL.
- [ ] **Step 3: Implement.**

`read_section` order: send request, pause 10, receive acknowledgement; then for each packet pause 10 and receive; then pause 36, send commit, pause 10, receive and check its acknowledgement, pause 36. The simulator answers the first `receive` after a command with the command bytes and byte 3 set to `01` or `FF`, then returns data packets. It rejects any op outside Global Constraints and any packet count above the section's own.

- [ ] **Step 4: Run again.** Expected: 3 passed.
- [ ] **Step 5: Commit:** `feat: read keyboard sections through a simulator`

### Task 4: Real keyboard and read-only probe

**Files:**
- Modify: `src-tauri/src/transport.rs`
- Create: `src-tauri/src/bin/probe.rs`, `docs/research/hardware-checks.md`

**Interfaces:**
- Consumes: `read_section`, `parse_device_info`, `Transport`
- Produces:
  - `struct Candidate { vid: u16, pid: u16, product: String, usage_page: u16, usage: u16, path: std::ffi::CString }`
  - `fn pick_command_interface(all: &[Candidate]) -> Option<&Candidate>`
  - `HidTransport::open() -> Result<HidTransport, LinkError>`
  - `fn vendor_app_running() -> bool`

- [ ] **Step 1: Write failing tests**

```rust
fn c(product: &str, usage_page: u16, usage: u16) -> Candidate {
    Candidate { vid: 0x05AC, pid: 0x024F, product: product.into(), usage_page, usage, path: Default::default() }
}

#[test]
fn accepts_only_a_complete_qk100() {
    let ok = [c("QK100", 0xFF68, 0x61), c("QK100", 0xFF13, 1)];
    assert_eq!(pick_command_interface(&ok).unwrap().usage_page, 0xFF13);
    assert!(pick_command_interface(&[c("QK75N", 0xFF68, 0x61), c("QK75N", 0xFF13, 1)]).is_none());
    assert!(pick_command_interface(&[c("QK100", 0xFF13, 1)]).is_none());
    assert!(pick_command_interface(&[]).is_none());
}
```

- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml transport`.** Expected: FAIL.
- [ ] **Step 3: Implement with `hidapi`: `send_feature_report` for `send`, `get_feature_report` for `receive`, `thread::sleep` for `pause`. A failed call maps to `Disconnected`. `vendor_app_running` runs `tasklist /FI "IMAGENAME eq DeviceDriver.exe" /NH` with `CREATE_NO_WINDOW` and looks for the name in its output.**
- [ ] **Step 4: Run again.** Expected: 1 passed.
- [ ] **Step 5: Write `probe read`**

It refuses to start if `vendor_app_running()`. It reads `DeviceInfo` first and stops unless it gives `05AC`, `024F`, `0127`. It then reads layers 0 to 3, `Lighting`, `Settings` and `Macros`, prints each as hex, and saves them as `hardware/<section>.bin`. Add `hardware/` to `.gitignore`.

- [ ] **Step 6: HARDWARE CHECK, read only. Tell the user what will be sent (read requests and the commit QK Config sends after a read), then run `cargo run --manifest-path src-tauri/Cargo.toml --bin probe -- read`**

Expected: device info matches; each layer is either programmed (`A5` at 191) or all zeros; the keyboard still types. Record the results, and whether any read needed `04 18` first, in `docs/research/hardware-checks.md`. If device info does not match, stop the plan and return to analysis.

- [ ] **Step 7: Commit:** `feat: read a real QK100`

### Task 5: Worker thread and app commands

**Files:**
- Create: `src-tauri/src/worker.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `read_section`, `read_layer`, `HidTransport::open`, `vendor_app_running`, `layout`, `Layer::effective`
- Produces:
  - `enum Connection { Disconnected, VendorAppRunning, Reading, Ready, Failed { message: String } }`, serialised as `{ "state": "ready" }` style, camelCase
  - `struct Snapshot { revision: u16, writable: bool, layers: [Vec<u8>; 4], programmed: [bool; 4], lighting: Vec<u8>, settings: Vec<u8>, macros: Vec<u8> }`: `layers` holds effective codes; `writable` is true only for revision `0127`
  - `trait Host: Send { fn vendor_app_running(&self) -> bool; fn open(&self) -> Result<Box<dyn Transport>, LinkError>; }`
  - `struct Worker<H: Host>`, `Worker::new(host: H)`, `Worker::tick(&mut self) -> Option<Connection>`: one poll, returns a changed state; `Worker::snapshot(&self) -> Option<&Snapshot>`
  - Tauri commands `get_state() -> { connection, snapshot }`, `get_layout() -> Vec<KeyShape>`, `refresh()`; events `connection` and `snapshot`

- [ ] **Step 1: Write failing tests using a fake `Host` that hands out `SimTransport`s**

```rust
#[test] fn stays_silent_while_vendor_app_runs_then_connects() // VendorAppRunning and 0 opens; app closed: next ticks reach Ready
#[test] fn unplug_during_read_keeps_the_old_snapshot()        // Ready, then refresh with DisconnectAfter(3): Disconnected, snapshot() still Some
#[test] fn reconnects_without_help()                          // Disconnected, host opens again: Ready within 2 ticks
#[test] fn blank_layers_arrive_as_factory_keys()              // layers[0][1] == 0x29, programmed == [false; 4]
#[test] fn other_firmware_is_view_only()                      // sim.revision = 0x0126: Ready, snapshot().writable == false
```

Each comment states that test's required assertions.

- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml worker`.** Expected: FAIL.
- [ ] **Step 3: Implement. One thread calls `tick` every second and is the only owner of the transport. When `Ready`, a tick checks presence by listing HID devices, not by sending a command: add `fn present(&self) -> bool` to `Host`. Commands reach the thread over an `mpsc` channel, so no Tauri command blocks.**
- [ ] **Step 4: Run again.** Expected: 5 passed.
- [ ] **Step 5: Commit:** `feat: add device worker and app commands`

### Task 6: Read-only key map UI

**Files:**
- Create: `src/lib/api.ts`, `src/lib/keycodes.ts`, `src/lib/keycodes.test.ts`, `src/lib/KeyMap.svelte`, `e2e/keymap.spec.ts`, `playwright.config.ts`
- Modify: `src/App.svelte`, `package.json` (scripts `test`: `vitest run`, `e2e`: `playwright test`)

**Interfaces:**
- Consumes: commands and events from Task 5
- Produces: `label(code: number): string`; `KeyMap` props `{ keys: KeyShape[], codes: number[], selected: number | null, onselect: (position: number) => void }`

- [ ] **Step 1: Write failing unit tests**

```ts
expect(label(0x04)).toBe("A");
expect(label(0x03)).toBe("Same as below");
expect(label(0xa4)).toBe("Right Ctrl");
expect(label(0xe6)).toBe("Fn");
expect(label(0xf4)).toBe("BT1");
expect(label(0x74)).toBe("M0");
expect(label(0x83)).toBe("M15");
expect(label(0xfc)).toBe("Unknown (FC)");
```

- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement `label`**

`04` to `65` use USB HID names. The rest: `A0` to `A7` Left Ctrl, Left Shift, Left Alt, Left Win, Right Ctrl, Right Shift, Right Alt, Right Win; `A9` Sleep; `AA` Wake; `AB` Screen Previous; `AC` Screen Next; `B9` Volume Up; `9D` Lights On/Off; `C7` Calculator; `E5` MO(0); `E6` Fn; `E7` MO(2); `E8` MO(3); `EA` to `ED` TG(0) to TG(3); `F0` Mode; `F4` to `F6` BT1 to BT3; `F7` 2.4G; `F8` Reset; `FA` Win Lock; `FB` System; `74` to `83` M0 to M15. Anything else is `Unknown (XX)`.

- [ ] **Step 4: Run `npm test`.** Expected: PASS.
- [ ] **Step 5: Write failing Playwright tests, using `mockIPC` from `@tauri-apps/api/mocks` with a fixture snapshot of the factory layers**

```ts
test("shows 99 keys and switches layer")       // getByRole("button", { name: /^Q,/ }) reads "Q, Q"; after clicking layer 1 it reads "Q, BT1"
test("disconnected keeps the map, marked old") // text "Disconnected" and "Showing the last read"; 99 keys still present
test("asks to close QK Config")                // state vendorAppRunning shows "Close QK Config to continue"
test("works by keyboard alone")                // Tab to the map, arrow right, Enter: that key has aria-pressed="true"
test("other firmware is marked view only")    // writable false shows "View only: this app supports firmware 1.27"
test("fits at 1100 x 720 in light and dark")   // no horizontal scrollbar; axe reports no contrast failures in either theme
```

Add `@axe-core/playwright` as a dev dependency for the last test.

- [ ] **Step 6: Run `npm run e2e`.** Expected: FAIL.
- [ ] **Step 7: Build the UI**

Draw each key as an absolutely positioned `<button>` inside a container that scales with its width, using `x`, `y`, `w`, `h` over a 891 x 282 canvas. Text stays real text, never an image, so it is sharp at any scale. Accessible name: `<layout name>, <label>`. Left rail lists Keys, Lighting, Macros, Screen, Settings; only Keys is enabled in this plan. The bottom bar shows connection state.

- [ ] **Step 8: Run `npm run e2e`, then `npm run tauri dev` with the keyboard attached.** Expected: all pass; the window shows the user's real key map and stays usable while reading.
- [ ] **Step 9: Commit:** `feat: show the keyboard's real key map`

### Task 7: Backup

**Files:**
- Create: `src-tauri/src/backup.rs`

**Interfaces:**
- Consumes: `Section`, `read_section`
- Produces:
  - `struct Backup { created: String, revision: u16, layers: [Vec<u8>; 4], lighting: Vec<u8>, settings: Vec<u8>, macros: Vec<u8> }`: raw bytes as read, not effective ones
  - `fn capture(t: &mut dyn Transport) -> Result<Backup, LinkError>`
  - `fn save(dir: &Path, b: &Backup) -> std::io::Result<PathBuf>`, `fn load(path: &Path) -> std::io::Result<Backup>`

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn round_trips_raw_bytes()             // capture from sim, save, load: layers equal sim.layers, zeros included
#[test] fn second_save_does_not_replace_first() // two saves give two different paths, both load
#[test] fn rejects_wrong_lengths()             // a file with a 191-byte layer gives Err with kind InvalidData
```

- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml backup`.** Expected: FAIL.
- [ ] **Step 3: Implement as JSON. Write to `<name>.tmp`, flush, then rename.**
- [ ] **Step 4: Run again.** Expected: 3 passed.
- [ ] **Step 5: Commit:** `feat: back up the keyboard`

### Task 8: Verified layer write, simulator only

**Files:**
- Modify: `src-tauri/src/device.rs`, `src-tauri/src/sim.rs`

**Interfaces:**
- Consumes: `Layer`, `Backup`, `read_layer`, `write_keymap_request`
- Produces:
  - `enum WriteError { NotStarted(LinkError), Incomplete(LinkError), Mismatch }`
  - `fn write_layer(t: &mut dyn Transport, index: u8, raw: &[u8; 192]) -> Result<(), WriteError>`

- [ ] **Step 1: Teach the simulator to erase a layer to `FF` when its first data packet arrives, as the firmware does, and to store the packets that follow**
- [ ] **Step 2: Write failing tests**

```rust
#[test] fn writes_in_the_analysed_order()         // command ops 18, 11, 02, F0 then the verify read's 10, 02; 3 data packets between 11 and 02
#[test] fn rejected_request_changes_nothing()     // Reject(2) at the start: NotStarted, sim.layers unchanged
#[test] fn interrupted_write_can_be_restored()    // DisconnectAfter(3): Incomplete; clear the fault, write_layer with the backup bytes: layer equals the original
#[test] fn restoring_an_unprogrammed_layer_works() // 192 zeros written and verified; is_programmed() is false
#[test] fn a_wrong_read_back_is_reported()        // sim field corrupt_writes = true: Mismatch
```

- [ ] **Step 3: Run `cargo test --manifest-path src-tauri/Cargo.toml device`.** Expected: the new tests FAIL.
- [ ] **Step 4: Implement**

Order: begin, write request, three data packets 10 ms apart, commit, finish, pause 100, read the layer back, compare all 192 bytes. Check the acknowledgement of begin, write request, commit and finish. A failure before the first data packet is `NotStarted`; after it, `Incomplete`.

- [ ] **Step 5: Run again.** Expected: all pass.
- [ ] **Step 6: Commit:** `feat: write and verify a key layer`

### Task 9: First write to the real keyboard

**Files:**
- Modify: `src-tauri/src/bin/probe.rs`, `docs/research/hardware-checks.md`

**Interfaces:**
- Consumes: everything above
- Produces: `probe backup`, `probe set <layer> <position> <hex code>`, `probe restore <backup file>` (key layers only)

- [ ] **Step 1: Add the three commands**

`set` refuses to run unless a backup file exists, refuses any revision other than `0127`, prints the exact change, and needs `--yes`. `restore` writes back only layers that differ from the file.

- [ ] **Step 2: Run `probe backup`.** Expected: a file that `load` accepts, with bytes equal to Task 4's reads.
- [ ] **Step 3: STOP AND ASK THE USER**

Say that this is the first write, that it changes one entry on layer 3, which no factory key reaches, that the layer is briefly erased during the write, that a backup exists, and that a second keyboard or the Windows on-screen keyboard is a sensible precaution. Also check in the backup that no key on the user's own layers is set to `E8` or `ED`. Continue only on a clear yes.

- [ ] **Step 4: Run `probe set 3 1 04 --yes`.** Expected: "verified", typing unchanged, and the lights and screen as before.
- [ ] **Step 5: Run `probe restore <file>`, then `probe read`.** Expected: every layer equals the backup.
- [ ] **Step 6: Ask the user again, then run `probe set 1 13 B9 --yes` (Fn+F12 becomes Volume Up)**

Expected: Fn+F12 raises the volume, F12 alone is unchanged. Unplug and replug: still true. Ask whether to keep it or restore.

- [ ] **Step 7: Record all results in `hardware-checks.md`. If any step differed from its expected result, stop writing to the keyboard and return to analysis.**
- [ ] **Step 8: Commit:** `test: confirm key layer writes on hardware`

## Carried Over

Found in the final review and left for the next plan:

- After a failed start of a write, wait 2.2 seconds before any other command, so a late command cannot be stored as key data.
- A keyboard that is present but cannot be opened shows "Disconnected"; it needs its own message.
- Two identical reads with a wrong checksum are accepted for every section; limit that to macros.
- `probe restore` should save the current layers first and need `--yes`.
- If listing processes fails, the app assumes QK Config is closed.
- The view-only note should name the vendor's updater. Check first how the updater and this app behave together.
- Reduce `core:default` to `core:event:default`.
- Check whether the installer includes `probe`; leave it out if so.
- Add a test that the Rust state matches the TypeScript types.
- Before the app can write: enforce `writable`, and save a backup before the first write.
