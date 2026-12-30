# QK100 Key Editing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Change any key in the app, media keys included, with nothing sent until Apply, a backup before every write, and a way back from every mistake.

**Architecture:** The UI holds a draft: a list of edits on top of the last read. Apply sends the edits to the worker thread, which backs up the keyboard, re-reads each layer, changes only the edited positions, writes, and verifies. Restoring a backup or the factory keys only fills the draft, so there is one write path. Guards and presets are plain TypeScript functions with no knowledge of packets.

**Tech Stack:** Rust 1.100, Tauri 2, Svelte 5, TypeScript, Vitest, Playwright. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-30-qk100-configurator-design.md`, section 4 (Shared behaviour, Window rules, Keys), section 6 rules, stage 3. Evidence: `docs/research/2026-12-30-qk100-reverse-engineering.md`, `docs/research/hardware-checks.md`.

## Global Constraints

- All Global Constraints of `2026-12-30-qk100-foundation.md` still apply. The ops this plan may send are the same: `02`, `05`, `10`, `11`, `12`, `14`, `16`, `18`, `F0`.
- Writing needs firmware `0127`, enforced in the worker, not only in the UI.
- Never stop between the first and last packet of a layer. Check for QK Config before each layer, not during one.
- No write without a backup saved in the same Apply. If saving it fails, nothing is written.
- Position 191 is the marker and is never an edit. Codes `E5` and `EA` are never offered: they switch off layer 0, which leaves dead keys.
- Pop-ups use the native `<dialog>` element, have Cancel, and close with Esc. No pop-up waits for the keyboard.
- Every action ends in a visible result: done, failed with a reason, or cancelled.
- Automated tests use the simulator or `mockIPC` stand-in only. Real hardware is Task 8, with the user present.

## Firmware facts this plan relies on

- The highest active layer wins. Code `03` falls through to the layer below (`2A08`).
- Layer hold codes: `E6`, `E7`, `E8` for layers 1 to 3. Toggles: `EB`, `EC`, `ED`. A toggle flips one bit (`27DA`).
- Media codes send standard media functions (table at `10ED2`): `B0` next, `B1` previous, `B2` stop, `B3` play/pause, `B5` mute, `B9` volume up, `BA` volume down.
- `FB`, on Fn+`` ` ``, switches between the Windows and Mac layouts. In Mac mode the keyboard swaps Win and Alt on the left side.

## Review Focus

1. The cable is pulled while a layer is being saved: the edits stay in the draft, the message says so, and Apply works after reconnecting. (Task 2)
2. The PC loses power during a save: on the next start the app offers the unfinished changes and the keys from before. (Tasks 2 and 7)
3. A toggle key switches on a layer that hides the same toggle: the user is warned before Apply. (Task 4)
4. The user presses Apply twice quickly, or edits a key while a save is running: one save runs, and the later edit is kept as unsaved. (Tasks 3 and 5)
5. The window is closed with unsaved changes or during a save: it asks once, or waits for the save to end; it never cuts a save off. (Task 7)

## File Structure

| File | Responsibility |
|---|---|
| `src-tauri/src/device.rs` | Modified: rest after a failed start, one repeat of a damaged layer |
| `src-tauri/src/transport.rs` | Modified: `Unopenable`, process check that fails safe |
| `src-tauri/src/apply.rs` | New: backup, write, verify, and the unfinished-save record |
| `src-tauri/src/worker.rs`, `lib.rs` | Modified: requests, `Applying` state, new commands |
| `src/lib/draft.ts` | New: edits, undo, redo, comparison with the last read |
| `src/lib/guards.ts` | New: layer lookup, warnings, risky codes, presets |
| `src/lib/keycodes.ts` | Modified: groups for the picker, browser key names to codes |
| `src/lib/KeyPicker.svelte`, `ChangeBar.svelte`, `Confirm.svelte`, `Backups.svelte` | New UI parts |
| `src/App.svelte`, `src/lib/KeyMap.svelte`, `src/lib/api.ts` | Modified |

---

### Task 1: Close the gaps the last review left in the write path

**Files:**
- Modify: `src-tauri/src/device.rs`, `src-tauri/src/transport.rs`, `src-tauri/src/worker.rs`, `src-tauri/src/sim.rs`, `src-tauri/src/bin/probe.rs`, `src-tauri/capabilities/default.json`

**Interfaces:**
- Produces: `LinkError::Unopenable`; `write_layer` with the same signature, now repeating a damaged layer once; `vendor_app_running()` returning true when the check itself fails

- [ ] **Step 1: Write failing tests**

```rust
// device.rs
#[test] fn a_failed_start_rests_before_returning()      // Reject(3): after NotStarted, an immediate read_layer succeeds and layers are unchanged
#[test] fn a_damaged_layer_is_written_once_more()       // corrupt_writes for the first write only: Ok(()), layer correct, op 11 sent twice
#[test] fn a_layer_damaged_twice_is_reported()          // corrupt_writes for every write: Mismatch, op 11 sent twice
#[test] fn unplugging_is_not_repeated()                 // DisconnectAfter(3): Incomplete(Disconnected), op 11 sent once
#[test] fn matching_reads_with_a_bad_sum_pass_only_for_macros() // sim adds 1 to every sum: macros Ok, layer Err(Corrupt)
// worker.rs
#[test] fn a_keyboard_that_cannot_be_opened_says_so()   // open() gives Unopenable: Failed with the message below, and no flapping over 5 ticks
```

Message: `The keyboard is plugged in but cannot be opened. Close other keyboard software, then select Read again.`

- [ ] **Step 2: Run `cargo test --lib --manifest-path src-tauri/Cargo.toml`.** Expected: the new tests FAIL. `corrupt_writes: bool` becomes `corrupt_writes: u32`, the number of writes still to damage.
- [ ] **Step 3: Implement.** The rest is `RECOVERY` (2200 ms). Do not rest or repeat after `Disconnected`. `HidTransport::open` returns `Unopenable` only when the interface was found and `open_path` failed.
- [ ] **Step 4: Make `probe restore` save a backup first and require `--yes`, as `set` does**
- [ ] **Step 5: Replace `core:default` with `core:event:default`.** Run the app once: it still shows the key map.
- [ ] **Step 6: Run the tests again.** Expected: all pass.
- [ ] **Step 7: Commit:** `fix: harden layer writes`

### Task 2: Apply edits in the worker

**Files:**
- Create: `src-tauri/src/apply.rs`
- Modify: `src-tauri/src/worker.rs`, `src-tauri/src/lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Consumes: `capture`, `save`, `load`, `read_layer`, `write_layer`, `Layer::with_key`
- Produces:
  - `struct KeyEdit { layer: u8, position: u8, code: u8 }`
  - `fn apply(t: &mut dyn Transport, dir: &Path, edits: &[KeyEdit], stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(usize, usize)) -> Result<[Vec<u8>; 4], ApplyError>`: returns the effective layers after the write
  - `enum Request { Refresh, Apply { edits: Vec<KeyEdit>, reply: Sender<Result<(), String>> } }`, replacing the `()` channel
  - `Connection::Applying { done: usize, total: usize }`
  - Commands: `apply_keys(edits)`, `get_factory() -> [Vec<u8>; 4]`, `list_backups() -> Vec<BackupInfo { file: String, created: u64 }>` newest first, `load_backup(file) -> [Vec<u8>; 4]` as effective layers, `get_unfinished() -> Option<Unfinished { backup: String, edits: Vec<KeyEdit> }>`, `dismiss_unfinished()`

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn changes_only_the_edited_positions()          // two edits on layer 1: other 190 positions keep their effective codes; layers 0, 2, 3 raw bytes untouched
#[test] fn edits_build_on_what_the_keyboard_holds_now() // sim.layers[1] changed after the snapshot: that change survives an unrelated edit
#[test] fn saves_a_backup_before_the_first_write()      // the saved file equals the sim's original raw layers
#[test] fn writes_nothing_if_the_backup_cannot_be_saved() // dir is an existing file: Err, no op 11 sent
#[test] fn refuses_bad_edits()                          // layer 4, position 191: Err, no op 11 sent
#[test] fn stops_between_layers_when_qk_config_opens()  // stop() true after the first layer: layer 0 written, layer 1 untouched, Err names layer 1
#[test] fn an_unfinished_save_is_remembered()           // DisconnectAfter inside layer 1: get_unfinished gives the edits and the backup file; a later full apply clears it
#[test] fn a_layer_already_as_wanted_is_not_written()   // edit equals the current code: Ok, no op 11 sent
// worker.rs
#[test] fn other_firmware_refuses_to_apply()            // revision 0126: Err, no op 11 sent
#[test] fn the_snapshot_shows_the_new_keys_after_apply()
#[test] fn the_state_sent_to_the_ui_matches_its_types() // serde_json of AppState equals src/lib/state.fixture.json, which api.test.ts also type-checks
#[test] fn backup_names_cannot_leave_the_folder()       // "../x.json", "C:\\x.json": Err
```

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement**

Order inside `apply`: validate; capture and save the backup; write `unfinished.json` (temporary file, sync, rename); for each edited layer: `stop()`, read, change, write, verify, report progress; delete `unfinished.json`. The worker passes the plain link, not `Watched`, because `Watched` may end a transfer partway. Files go to the app data folder, `backups/` inside it. `apply_keys` is an async command and waits on `reply` off the main thread.

- [ ] **Step 4: Use exactly these messages**

| Case | Message |
|---|---|
| QK Config running, nothing written yet | `Close QK Config, then apply again. Nothing was changed.` |
| QK Config opened between layers | `QK Config was opened, so saving stopped before layer {n}. Close it, then apply again.` |
| `NotStarted` | `The keyboard did not accept the change to layer {n}. Apply again.` |
| Unplugged | `The keyboard was unplugged while saving. Plug it in, then apply again.` |
| `Incomplete` or `Mismatch` | `Layer {n} was not saved correctly. Apply again, or restore a backup.` |
| Backup failed | `Could not save a backup, so nothing was changed: {error}` |
| View only | `This keyboard's firmware is not supported for changes.` |

- [ ] **Step 5: Run again.** Expected: all pass.
- [ ] **Step 6: Commit:** `feat: apply key edits with a backup`

### Task 3: Draft with undo

**Files:**
- Create: `src/lib/draft.ts`, `src/lib/draft.test.ts`

**Interfaces:**
- Produces:
  - `interface KeyEdit { layer: number; position: number; code: number }`
  - `class Draft`: `set(edits: KeyEdit[])` as one undo step, `undo()`, `redo()`, `discard()` as one undo step, `canUndo`, `canRedo`
  - `changes(draft, saved: number[][]): KeyEdit[]`: only edits that differ from the keyboard
  - `view(draft, saved): number[][]`: the layers as they would be after Apply

- [ ] **Step 1: Write failing tests**

```ts
test("an edit back to the saved code is not a change")
test("undo and redo step through edits, and a new edit clears redo")
test("a preset is one undo step")
test("discard can be undone")
test("after a partial save only the unsaved edits remain")        // saved now holds layer 0's edits: changes() lists layer 1 only
test("an edit made during a save is still a change afterwards")
test("undo after a save offers the old code as a new change")
test("reconnecting with the same keyboard keeps the draft")
```

- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement.** Keep a list of steps and an index. Never store the saved layers in the draft; compare on demand, so a new snapshot needs no merging.
- [ ] **Step 4: Run again.** Expected: pass.
- [ ] **Step 5: Commit:** `feat: add the key draft`

### Task 4: Guards, presets and code groups

**Files:**
- Create: `src/lib/guards.ts`, `src/lib/guards.test.ts`
- Modify: `src/lib/keycodes.ts`, `src/lib/keycodes.test.ts`, `docs/research/2026-12-30-qk100-reverse-engineering.md`

**Interfaces:**
- Produces:
  - `resolve(layers, active: number[], position): number`: the code sent, following the firmware rule above
  - `warnings(layers): string[]`, empty when safe
  - `needsConfirm(code): boolean`: `F0`, `F4` to `F8`
  - `mediaOnFn(): KeyEdit[]`, `mediaSwitch(): KeyEdit[]`, `fillFrom(layers): KeyEdit[]`, used for both factory keys and backups
  - `groups: { name: string; codes: number[] }[]`: Basic, Media, Lights, Screen, Layers, Connection
  - `codeFromKey(browserCode: string): number | undefined`, for example `"KeyA"` gives `04`, `"ControlRight"` gives `A4`

- [ ] **Step 1: Write failing tests**

```ts
test("the factory keys give no warnings")
test("warns when a letter, Enter, Esc or Backspace cannot be typed") // removed from Base and Fn: "No key types Q."
test("a letter moved to the Fn layer is still reachable")
test("warns when no key reaches the Fn layer")                      // "No key opens the Fn layer."
test("warns when a toggle hides itself")                            // EC on Fn+Esc with layer 2 a copy of Base: "Nothing turns layer 2 off again."
test("the media switch gives no warnings and works both ways")      // resolve with [0,2]: F12 is B9, Q is 14; with [0,1,2]: Esc is EC
test("media on Fn fills F7 to F12")                                 // layer 1, positions 8 to 13: B1 B3 B0 B5 BA B9
test("filling from factory keys or a backup skips unused positions (code 00) and the marker")
test("the picker never offers E5, EA or unnamed codes")
test("every drawn factory key can be recorded, except Fn")          // codeFromKey covers each base-layer code but E6
```

- [ ] **Step 2: Run `npm test`.** Expected: FAIL.
- [ ] **Step 3: Implement**

`mediaSwitch` sets every position of layer 2 to `03`, puts the same six media codes on its F7 to F12, and sets layer 1 Esc (position 1) to `EC`. Result: Fn+Esc switches the F-row between F7 to F12 and media. Rename `FB` to `Sys (Windows or Mac layout)`; keep the legend `Sys`.

- [ ] **Step 4: Add the "Firmware facts" of this plan to the findings document**
- [ ] **Step 5: Run again.** Expected: pass.
- [ ] **Step 6: Commit:** `feat: add key guards and media presets`

### Task 5: Edit keys in the window

**Files:**
- Create: `src/lib/KeyPicker.svelte`, `src/lib/ChangeBar.svelte`, `src/lib/Confirm.svelte`, `e2e/editing.spec.ts`
- Modify: `src/App.svelte`, `src/lib/KeyMap.svelte`, `src/lib/api.ts`
- Move: the `mockIPC` stand-in from `e2e/keymap.spec.ts` to `e2e/app.ts`, extended with a fake `apply_keys` that can succeed, fail with a message, save only some layers, or stay pending

**Interfaces:**
- Consumes: `Draft`, `changes`, `view`, `warnings`, `needsConfirm`, `groups`, the presets, `apply_keys`, `get_factory`

- [ ] **Step 1: Write failing browser tests**

```ts
test("pick a key, search for a function, and see it marked")        // F11 on layer 1, search "volume", choose Vol-: legend changes, key marked, "1 unsaved change"
test("apply sends only the changes and clears them")                // apply_keys called once with the exact edits; bar shows "Saved to the keyboard"
test("a failed apply keeps the edits and shows the reason")
test("a half-saved apply keeps only what is left")
test("pressing Apply twice sends once, and edits during a save survive")
test("Apply explains why it is off")                                // disconnected, QK Config running, view only, still reading
test("editing works while disconnected and survives a reconnect")
test("undo, redo and discard, by button and by Ctrl+Z, Ctrl+Y")
test("right-click or Delete resets a key to its factory function")
test("risky functions ask first, and Esc cancels")                  // choosing Reset
test("warnings are shown before Apply, and Cancel sends nothing")
test("Same as below is offered on layers 1 to 3 only")
test("both media presets fill the draft and can be undone in one step")
test("every pop-up closes with Esc while the keyboard is not answering")
test("the whole flow works by keyboard alone")
test("editing fits 1100 x 720 and passes axe in both themes")
```

- [ ] **Step 2: Run `npm run e2e`.** Expected: the new tests FAIL, the old ones pass.
- [ ] **Step 3: Implement**

Layout as drawn in design section 4: picker under the key map, change bar at the bottom in place of the plain status bar, status on its left. The bar reads `No unsaved changes`, `1 unsaved change`, `{n} unsaved changes`, or `Saving layer {done + 1} of {total}`. The picker search matches names, legends and group names. A "Media keys" button in the Media group offers both presets: `Fn + F7 to F12` and `Fn + Esc switches F7 to F12`. Changed keys have a mark that does not depend on colour. No profile picker yet: it belongs to stage 7.

- [ ] **Step 4: Run all UI suites.** Expected: all pass.
- [ ] **Step 5: Commit:** `feat: edit keys`

### Task 6: Record and key test

**Files:**
- Create: `src/lib/KeyTest.svelte`, `e2e/record.spec.ts`
- Modify: `src/lib/KeyPicker.svelte`, `src/App.svelte`

- [ ] **Step 1: Write failing browser tests**

```ts
test("Record assigns the next key pressed, including Tab and Esc")
test("Record stops when the button is clicked again or the window loses focus")
test("Record says so when a key cannot be recorded")                // unknown browser code: "That key cannot be recorded. Choose it from the list."
test("key test lights each key while held and keeps a mark after")
test("key test shows media keys by name")                           // AudioVolumeUp: "Vol+ (volume up)"
test("key test never calls the keyboard and ends with its button")
test("no key stays lit after the window loses focus")
```

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** Both listen on `window` and block the page's own shortcuts while active. Windows keeps some combinations, such as Ctrl+Alt+Del; say so in the key test's help line. Print Screen arrives only on release.
- [ ] **Step 4: Run again.** Expected: pass.
- [ ] **Step 5: Commit:** `feat: record keys and test them`

### Task 7: Ways back: factory keys, backups, unfinished saves, closing

**Files:**
- Create: `src/lib/Backups.svelte`, `e2e/recovery.spec.ts`
- Modify: `src/App.svelte`, `src-tauri/capabilities/default.json`

- [ ] **Step 1: Write failing tests**

```ts
test("Restore default keys fills the draft and sends nothing")
test("a backup is listed by local date and time and loads into the draft")
test("a damaged backup shows a message and leaves the draft alone")
test("an unfinished save is offered on start: use my changes, or the keys from before")
test("neither choice sends anything until Apply")
test("closing with nothing unsaved closes at once")
test("closing with unsaved changes asks once: Cancel or Close without saving")
test("closing during a save waits for it, then closes")
```

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** Decide with a plain function `closeAction(saving, unsaved): "close" | "ask" | "wait"`. Use `onCloseRequested` and add only `core:window:allow-destroy`.
- [ ] **Step 4: Run every suite.** Expected: all pass.
- [ ] **Step 5: Commit:** `feat: add restore and safe closing`

### Task 8: On the real keyboard, with the user

**Files:**
- Modify: `docs/research/hardware-checks.md`, `CLAUDE.md`, `CODE_INDEX.md`

- [ ] **Step 1: Ask the user before starting.** Say that this writes the Base, Fn and layer 2 key layers, that a backup is saved each time, and that a second keyboard or the on-screen keyboard should be ready.
- [ ] **Step 2: Have the user start the app from their own terminal**, so its app data folder is the real one, and go through:

| Check | Expected |
|---|---|
| Set Caps Lock to Left Ctrl, Apply, use it, undo, Apply | Works, then back to Caps Lock |
| Preset `Fn + F7 to F12`, Apply | Previous, play, next, mute, volume down, volume up |
| Preset `Fn + Esc switches F7 to F12`, Apply | Switches both ways; the rest of the keyboard is normal while on |
| Unplug and replug | Keys kept. Record whether the switch stays on |
| Pull the cable while idle, then during a read | "Disconnected" within 2 seconds; reconnects by itself |
| Open QK Config while the app is open | App asks to close it; Apply is off; carries on after |
| Restore default keys, Apply, then restore the backup | Both correct |
| Key test | Each key lights; Fn does not, because it never reaches the PC |

- [ ] **Step 3: Do not pull the cable during a save.** The simulator covers that; it risks nothing worth learning.
- [ ] **Step 4: Ask which keys the user wants to keep, and leave the keyboard that way**
- [ ] **Step 5: Measure:** window usable within 1.5 seconds, response to a click within 100 ms, time for a one-layer Apply.
- [ ] **Step 6: Record every result. If one differs from what was expected, stop writing and find out why.**
- [ ] **Step 7: Commit:** `docs: record key editing on hardware`

## Left out, with reasons

- **ISO and split layouts** (design section 4, Keys): they depend on settings bytes 12 to 14, which stage 4 works out.
- **Profiles, import and export:** stage 7. Backups cover going back.
- **Mouse functions:** no key codes for them were found in the firmware or in QK Config's name table.
- **Macro keys in the picker:** they come with macros in stage 6. Existing ones are still shown.
- **From the last review, for stage 7:** naming the vendor's updater in the view-only note, once it is known how the updater and this app behave together; and keeping `probe` out of the installer.
- **Deleting old backups:** each is about 8 KB, so none are deleted.
