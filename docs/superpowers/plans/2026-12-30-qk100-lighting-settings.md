# QK100 Lighting and Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Change the lights, the sleep time and the clock in the app, with the same Apply, undo and backup as keys, and no pop-up windows.

**Architecture:** Lighting and settings join the existing draft as two more "layers" of 64 bytes, numbers 4 and 5. Undo, discard, re-read and the unfinished-save record then work on them without new logic. The worker reads both just after the keys are shown, so the start stays as fast as it is. The clock is separate: it is sent at once, never drafted.

**Tech Stack:** Rust 1.100, Tauri 2, Svelte 5, TypeScript, Vitest, Playwright. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-30-qk100-configurator-design.md`, sections 4 (Lighting, Settings), 5.2 to 5.5, stage 4. Where they differ, "Lighting, settings and clock in detail" in `docs/research/2026-12-30-qk100-reverse-engineering.md` is newer and wins.

## Global Constraints

- All Global Constraints of the foundation and key editing plans still apply: firmware `0127` only, backup before every write, no write while QK Config runs, read back and compare.
- Ops this plan adds: `13`, `17`, `28`. Nothing else new is sent.
- **Ask the user before the first `13`, the first `17` and the first `28` on the real keyboard.** Three separate questions.
- Brightness and speed sent are 1 to 5, effect 1 to 6, colour type 0 or 1, sleep 0 to 3, formats 0 or 1. The firmware uses some of these as table indexes without a check, so Rust refuses anything else.
- A write starts from the bytes just read and changes only the edited ones. Unknown bytes are kept.
- No pop-up for any setting. Every action ends in a visible result.
- Start to keys drawn stays at or under 1.5 s.
- Automated tests use the simulator or the `mockIPC` stand-in only.

## Firmware facts this plan relies on

- Accepting op `13` or `17` erases the section before any data arrives. From that moment a failure means damaged, never "nothing changed".
- Lighting write: `18`, `13` (byte 8 = 1), one packet, `02`, `F0`. Settings write: the same with `17` and without `F0`.
- Lighting packet: 0 effect, 1 to 3 colour, 8 colour type, 9 brightness, 10 speed, 11 direction, 14 and 15 = `AA 55`. Settings packet: 6 sleep, 9 time format, 10 date order, 62 and 63 = `AA 55`.
- Lights changed with the keyboard's own keys cannot be read. The page shows what a PC last saved.

## Review Focus

1. The cable is pulled just after the keyboard accepts a lighting change: the section is erased, so the app must offer the change and the values from before, as it does for keys. (Task 2)
2. The user changed the lights with the keyboard's keys: the page must not claim to show the present lights. (Task 5)
3. A keyboard whose lighting or settings were never written holds blank bytes: the page shows sensible starting values and does not count them as unsaved changes. (Tasks 1 and 5)
4. A backup or an unfinished-save file from today's version, which has key layers only, still loads. (Task 2)
5. The clock is set while a save runs, or the PC wakes from sleep with sync on: the save is not disturbed, and one sync follows, not many. (Task 6)

## File Structure

| File | Responsibility |
|---|---|
| `src-tauri/src/protocol.rs` | Modified: write requests, clock packet |
| `src-tauri/src/lights.rs` | New: allowed values and starting values for both sections |
| `src-tauri/src/device.rs`, `sim.rs` | Modified: write one section; the simulator erases on accept |
| `src-tauri/src/apply.rs`, `worker.rs`, `lib.rs` | Modified: layers 4 and 5, late read, `set_clock` |
| `src-tauri/src/bin/probe.rs` | Modified: `light`, `setting` and `clock` commands for the hardware checks |
| `src/lib/device.ts` | New: byte positions, names and helpers for both pages |
| `src/lib/Lighting.svelte`, `Settings.svelte` | New pages |
| `src/App.svelte`, `src/lib/api.ts`, `draft.ts`, `state.fixture.ts`, `e2e/app.ts` | Modified |

---

### Task 1: Packets, allowed values and writing one section

**Files:** Modify `protocol.rs`, `device.rs`, `sim.rs`. Create `lights.rs`.

**Interfaces, produces:**
- `protocol::write_section_request(s: Section) -> Payload` for `Lighting` and `Settings`
- `protocol::clock(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8, weekday: u8) -> Payload` (weekday 0 = Sunday)
- `lights::allowed(s: Section, position: u8, value: u8) -> bool`
- `lights::in_effect(s: Section, raw: &[u8]) -> Vec<u8>`: the bytes, or starting values if the end mark is missing
- `device::write_section(t, s: Section, raw: &[u8; 64]) -> Result<(), WriteError>`

- [ ] **Step 1: Write failing tests**

```rust
// protocol.rs
#[test] fn section_write_requests()  // Lighting: 04 13, byte 8 = 1. Settings: 04 17, byte 8 = 1. All other bytes 0
#[test] fn clock_packet()            // clock(2026,12,30,14,5,9,3): byte 0 = 0, [2..11] = 5A 1A 0C 1E 0E 05 09 00 03, [62..] = AA 55
// lights.rs
#[test] fn only_safe_values_are_allowed()
// Lighting: 0 → 1..=6; 1,2,3 → any; 8 → 0..=1; 9,10 → 1..=5. Settings: 6 → 0..=3; 9,10 → 0..=1. Everything else false
#[test] fn blank_sections_get_starting_values()
// All 00 and all FF. Lighting: 4, FF FF FF, type 0, brightness 3, speed 3, AA 55 at 14. Settings: 6=1, 7=7, 8=2, AA 55 at 62
#[test] fn stored_sections_are_kept_as_they_are()   // The two real packets from the research notes come back unchanged
// device.rs
#[test] fn lighting_is_written_in_the_analysed_order()  // sent ops: 18, 13, data, 02, F0, then the read-back 12, 02
#[test] fn settings_are_written_without_finish()        // 18, 17, data, 02, then 16, 02
#[test] fn a_lost_reply_after_the_erase_is_not_unchanged() // LoseWriteReply on 13: never NotStarted
#[test] fn a_damaged_section_is_written_once_more()     // corrupt_writes = 1: Ok, op 13 sent twice
#[test] fn unplugging_after_the_erase_is_incomplete()   // DisconnectAfter(2): Incomplete(Disconnected)
```

- [ ] **Step 2:** `cargo test --manifest-path src-tauri/Cargo.toml` → the new tests fail to compile or fail.
- [ ] **Step 3: Implement.** The simulator fills the section with `FF` when it accepts `13` or `17`, then stores the packet. `write_section` shares the retry and rest rules of `write_layer`; pull the common part out rather than copying it. A failed `18` is `NotStarted`; any failure from the write request on is `Incomplete`.
- [ ] **Step 4:** Same command → all pass, the existing ones included.
- [ ] **Step 5:** Commit `feat: write lighting and settings packets`.

### Task 2: One save for keys, lighting and settings

**Files:** Modify `apply.rs`, `worker.rs`, `lib.rs`, `state.fixture.ts`, `api.ts`.

**Interfaces:**
- Consumes: Task 1.
- Produces: `KeyEdit.layer` 4 = lighting, 5 = settings, position = byte. `Snapshot.lighting: Option<Vec<u8>>`, `Snapshot.settings: Option<Vec<u8>>` (in effect, 64 bytes; TypeScript `number[] | null`). `load_backup` returns six lists instead of four, lighting and settings last.

- [ ] **Step 1: Write failing tests**

```rust
// apply.rs
#[test] fn saves_keys_then_lighting_then_settings()      // one edit each: write ops in the order 11, 13, 17; other bytes unchanged
#[test] fn an_unsafe_value_is_refused_before_anything()  // {4, 9, 15} → BadEdit, nothing sent
#[test] fn unchanged_lighting_is_not_written()           // key edit only: no 13 or 17 sent
#[test] fn an_interrupted_lighting_save_is_remembered()  // unplug after 13: record.before[4] = old 64 bytes; next apply(&[]) restores them
#[test] fn a_record_with_key_layers_only_still_loads()   // unfinished.json as written today
// worker.rs
#[test] fn keys_are_shown_before_lighting_is_read()
// First Ready snapshot has lighting None and only the ops of today; the next tick sends 12 and 16 and announces a snapshot with both
#[test] fn a_failed_late_read_keeps_the_keys()           // Reject during 12: layers still shown, state Failed with the existing message
#[test] fn reading_again_keeps_the_old_lighting_until_the_new_arrives()
// lib.rs: the contract test gains both fields, one state with null and one with values
```

- [ ] **Step 2:** Run → fail. **Step 3: Implement.** Error texts name the part: "Lighting was not saved correctly. Apply again, or restore a backup." and the same for "Settings"; layers keep their present texts. The status line says "Saving lighting" and "Saving settings" in place of a layer number, so `Applying` gains `part: u8`.
- [ ] **Step 4:** Run Rust and `npm test` → pass. **Step 5:** Commit `feat: save lighting and settings with the keys`.

### Task 3: First hardware checks, with the user

Settles what the firmware could not tell, before any page is built on it. Uses `probe`, which takes a backup first and refuses values `lights::allowed` refuses.

- [ ] **Step 1:** Add `probe light <effect> <rrggbb> <type> <brightness> <speed> --yes`, `probe setting <position> <value> --yes`, `probe clock --yes`. Without `--yes` each prints the bytes and sends nothing. Commit.
- [ ] **Step 2: Ask the user for the first lighting write.** Then, one at a time, with the user saying what they see:

| Check | Answer needed |
|---|---|
| Effects 1 to 6 in green, type 0, brightness 3, speed 3 | Do the names Wave, Breathe, Cycle, Bright, Extension, Off fit? Which show green? |
| Effects 1 to 5, type 1 | Which show many colours? |
| Brightness 1 and 5, speed 1 and 5 | Is 5 brighter, and faster? |
| Lights switched off with the keyboard's key, then a write | Do they come on? |
| Unplug, plug in | Is the last effect still there? |

- [ ] **Step 3: Ask for the first settings write.** Time format 0 and 1, date order 0 and 1: what does the screen show? Sleep 0, then on battery and wireless: how long until it sleeps?
- [ ] **Step 4: Ask for the first clock write.** Is the time right to the second, and the weekday right? If an animation was showing, is it still?
- [ ] **Step 5:** Put the user's own lighting and settings back, and confirm by reading. Record everything in `docs/research/hardware-checks.md`, correct the tables in Task 4 if an answer differs, commit.

**Stop** if any read-back does not match what was sent.

### Task 4: The draft and the names

**Files:** Create `src/lib/device.ts`, `device.test.ts`. Modify `draft.ts`, `guards.ts`, `App.svelte`, `e2e/app.ts`.

**Interfaces, produces:**

```ts
export const LIGHTING = 4, SETTINGS = 5;
export const effects: { value: number; name: string; colour: boolean; speed: boolean }[]; // Wave 1 ... Off 6; flags from Task 3
export const sleepTimes: { value: number; name: string }[]; // 0 "1 minute", 1 "2 minutes", 2 "5 minutes", 3 "10 minutes"
export const sectionsOf = (s: Snapshot): number[][];        // the four layers, then lighting and settings, [] while unread
export const colourOf = (lighting: number[]): string;       // "#rrggbb"
export const colourEdits = (hex: string): KeyEdit[];
export const count = (changes: KeyEdit[]): number;          // the three colour bytes count as one change
```

- [ ] **Step 1: Write failing tests:** `colourOf` and `colourEdits` round trip `#ff8000`; `count` of a colour change plus one key is 2; undo steps back over a lighting edit and then a key edit; an edit made before a re-read survives it; restoring a backup fills keys, lighting and settings, and skips values that are not allowed.
- [ ] **Step 2:** `npm test` → fail. **Step 3: Implement.** `draft.ts` should need no change beyond its comment; if it does, say why in the commit.
- [ ] **Step 4:** `npm test`, `npm run e2e` → pass. **Step 5:** Commit `feat: draft lighting and settings`.

### Task 5: The Lighting and Settings pages

**Files:** Create `Lighting.svelte`, `Settings.svelte`, `e2e/lighting.spec.ts`. Modify `App.svelte`.

```
Lighting                                Settings
 [Wave] [Breathe] [Cycle]                Sleep on battery  (1) (2) (5) (10) minutes
 [Bright] [Extension] [Off]              Time format       (24 hours) (12 hours)
 Colour      [##] (one colour)           Date              (month/day) (day/month)
             ( ) Many colours            Clock             [Set to this PC's time]
 Brightness  1 --o-- 5                                     [ ] Keep it in step
 Speed       1 --o-- 5
 Shows what was last saved from a PC. Lights changed with the
 keyboard's own keys do not appear here.
```

- Same card style as the media key choice: "On the keyboard now" on the saved effect, "Not applied yet" on a new one.
- Controls an effect ignores are hidden. Off hides all of them.
- Native `input type="color"` and `type="range"`. A slider drag is one undo step: edit on `change`, not on `input`.
- The clock row stays out of the page until Task 6.

- [ ] **Step 1: Write failing browser tests:** the section buttons switch pages and keep the draft; choosing an effect, colour, brightness and speed sends exactly those edits on Apply; Off hides the other controls; a slider drag is one undo step; "Reading..." shows while `lighting` is null; view-only firmware disables the controls; both pages pass axe in light and dark and work by keyboard alone; nothing overflows at 1100 x 720.
- [ ] **Step 2:** `npm run e2e` → fail. **Step 3: Implement. Step 4:** all suites pass. Look at screenshots of both pages in both themes.
- [ ] **Step 5:** Commit `feat: lighting and settings pages`.

### Task 6: The clock

**Files:** Modify `worker.rs`, `lib.rs`, `api.ts`, `App.svelte`, `Settings.svelte`.

**Interfaces, produces:** command `set_clock(year, month, day, hour, minute, second, weekday) -> Result<(), String>`, with the PC's local time taken in the UI just before the call.

- "Set to this PC's time" sends once and shows "Clock set".
- "Keep it in step" is off at first and remembered in `localStorage`. When on: send once each time the keyboard becomes ready, and each hour. Failures are silent and tried at the next hour; the button's failures are shown.
- If Task 3 showed that a clock packet stops an animation, say so beside the option.
- It touches only the clock: no op `17`, so sleep and formats are never overwritten.

- [ ] **Step 1: Write failing tests.** Rust: sends 18, 28, packet, 02; refused for other firmware, while QK Config runs and while not ready; out-of-range values refused. Browser, with a fake clock: off sends nothing; on sends once at ready and once an hour; after a jump of five hours one call follows, not five; a call due during a save waits for its end.
- [ ] **Step 2:** Run → fail. **Step 3: Implement. Step 4:** all suites pass. **Step 5:** Commit `feat: set the clock`.

### Task 7: Final hardware check and records

- [ ] **Step 1:** Release build. With the user: change effect, colour and a key in one Apply; undo and redo; restore a backup that has other lighting; set sleep; set the clock; unplug and replug.
- [ ] **Step 2:** Time 12 starts. Expected: 11 or more at or under 1.5 s. Read the keyboard with `probe read` and compare with the app.
- [ ] **Step 3:** Update `hardware-checks.md`, `CODE_INDEX.md`, `CLAUDE.md` and design sections 4, 5.3 and 5.5. Commit. One independent review of the whole branch, then offer the merge.

## Left out, with reasons

- **"No sleep":** this firmware has no such value. QK Config's choice would not do what it says.
- **Key response level:** the firmware stores it, but no code that uses it was found. A control with no effect is worse than none. Its byte is kept.
- **Direction:** same reason.
- **Live preview while dragging:** each change is an erase of the keyboard's flash memory, which wears out.
- **Unread lights:** the app cannot see changes made with the keyboard's own keys.
- **ISO and split layouts** (settings bytes 12 to 14): no code that reads them was found. Stage 7, if an owner of such a board asks.
