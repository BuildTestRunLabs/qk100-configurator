# QK100 Screen Pictures Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Put a GIF, PNG or JPEG on the keyboard's screen from a new Screen page, with a preview, a progress bar, and a way back if it is interrupted.

**Architecture:** The page decodes and scales the picture with the browser engine's own `ImageDecoder` and a canvas, and turns it into screen pixels. Rust checks the finished data, keeps a copy on disk, and the worker thread sends it in 4096-byte chunks, waiting for the keyboard's answer to each. Pictures are not part of the draft and have their own button.

**Tech Stack:** Rust 1.100, Tauri 2, Svelte 5, TypeScript, Vitest, Playwright. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-30-qk100-configurator-design.md`, sections 4 (Screen, Window rules), 5.6, 6, 7 and stage 5. Where they differ, "Screen pictures in detail" in `docs/research/2026-12-30-qk100-reverse-engineering.md` is newer and wins.

## Decisions for the user

| Question | Proposed | Why |
|---|---|---|
| Which slots | The two that QK Config offers for the QK100, shown as "Picture 1" and "Picture 2" | Slots 2 and 3 need a second memory chip. Whether the QK100 has one is unknown |
| Editing in this version | Fit or fill, position, one speed for the whole picture, shorten a long GIF | Reordering and deleting single frames, and a delay per frame, are in the design but are the largest part of the UI. They can follow |
| Putting the original back | The user picks `0.gif` or `1.gif` from QK Config's own folder | The keyboard cannot send its pictures back, and the app must not bundle QK Config's files |
| Animations that come with the app | Two of our own, drawn by code (decided by the user on 2026-12-31) | No licence was found that allows sharing QK Config's two |
| Clock sync, if Task 1 confirms the problem | Sync on connecting and once a day, not hourly | Setting the clock sends the screen back to its main page |

## Global Constraints

- Firmware `0127` only. Nothing is sent while QK Config runs.
- Ops this plan adds: `72`. Never `38`: it writes from address 0, where the keyboard's own screen graphics may be.
- The slot sent is 0 or 1. The firmware does not check it, and another number leaves an old address in use.
- **Ask the user before the first `72` on the real keyboard**, and say that the picture in that slot cannot be read back first.
- Slot 0 holds at most 40 frames, slot 1 at most 128. Rust refuses more: a longer slot 0 runs into slot 1.
- A frame is 135 x 240 pixels, RGB565, low byte first, 64,800 bytes. The order of rows and columns is not proven until Task 3.
- A frame delay is 32 to 500 ms, sent in units of 2 ms.
- A chunk is never sent twice. The keyboard counts chunks, so a repeat would shift everything after it. Start again from the first chunk instead.
- No pop-up for progress. The app stays usable during an upload, answers clicks within 100 ms, and can be closed: it asks once, then stops cleanly.
- Automated tests use the simulator or the `mockIPC` stand-in only.

## Firmware facts this plan relies on

- Upload: `04 18`; `04 72` with byte 2 = slot and bytes 8 and 9 = number of chunks, low byte first; the chunks as output reports on interface 2; 80 ms; `04 02`.
- The data is a 256-byte header, then the frames, padded with `FF` to a whole chunk. Header: byte 0 = frames, byte 1 onward = one delay per frame, the rest `FF`.
- For each chunk the keyboard erases 4 KB, writes it, and then answers on interface 2 with `01 5A 02`. Nothing is erased before the first chunk arrives.
- After 2 seconds without data the keyboard gives up on the upload. The slot then holds the new header and a mix of new and old frames.
- After the last chunk the keyboard shows the slot by itself.
- Slot 0 ignores the stored delays. Its speed appears to follow typing: 500 ms a frame when idle, down to 50 ms when typing fast. Slot 1 uses the stored delays, but plays anything under 32 ms at 50 ms.
- 40 frames are 633 chunks, 128 frames are 2,026.

## Review Focus

1. The cable is pulled, or the PC sleeps, halfway: the page says the picture is incomplete and offers to send it again, also after the app was restarted. (Tasks 2 and 4)
2. One answer from the keyboard is lost: the upload starts again from the first chunk and never repeats one chunk. (Task 2)
3. A GIF whose frames only hold the changed part, or that has transparency: every frame is drawn whole. QK Config's `1.gif` has 88 such frames out of 94. (Task 5)
4. A huge, damaged or renamed file: a clear message, and the page keeps the picture it had. (Task 5)
5. Unsaved key changes exist, or Apply or the clock is used during an upload: the changes stay, and nothing interrupts the upload. (Tasks 4 and 7)

## File Structure

| File | Responsibility |
|---|---|
| `src-tauri/src/screen.rs` | New: checks a picture, builds header and chunks, keeps the copies on disk |
| `src-tauri/src/protocol.rs` | Modified: the `72` request |
| `src-tauri/src/transport.rs`, `sim.rs` | Modified: send a chunk on interface 2; the simulator receives pictures |
| `src-tauri/src/device.rs` | Modified: the whole upload |
| `src-tauri/src/worker.rs`, `lib.rs` | Modified: request, progress, stop, commands |
| `src-tauri/examples/probe.rs` | Modified: `picture` command for the hardware check |
| `src/lib/picture.ts` | New: decode, scale, shorten, pixels |
| `src/lib/animations.ts` | New: the two animations that come with the app |
| `src/lib/Screen.svelte` | New page |
| `src/App.svelte`, `src/lib/api.ts`, `state.fixture.ts`, `e2e/app.ts` | Modified |

---

### Task 1: Does setting the clock leave the picture?

No code. This may already affect the released app, because sync is on by default since 0.1.1.

- [ ] **Step 1:** Ask the user to show a picture on the keyboard's screen with their screen keys, then press **Set to this PC's time** in Settings.
- [ ] **Step 2:** Record in `hardware-checks.md` whether the screen went back to its main page.
- [ ] **Step 3:** If it did, ask the user to confirm the change in "Decisions". Then in `worker.rs` change `SYNC` from one hour to 24 hours, change the test `a_kept_clock_is_set_on_connecting_and_every_hour` first and see it fail, and correct "every hour" in `Settings.svelte`, `README.md` and the design. Commit.

### Task 2: Check, pack and send a picture

**Files:** Create `screen.rs`. Modify `protocol.rs`, `transport.rs`, `sim.rs`, `device.rs`.

**Interfaces, produces:**
- `screen::FRAME: usize = 64_800`, `screen::CHUNK: usize = 4096`
- `screen::Picture { pub slot: u8, pub delays: Vec<u8>, pub frames: Vec<u8> }`; `delays` are units of 2 ms
- `screen::Picture::parse(raw: &[u8]) -> Option<Picture>`; `raw` is slot, frame count, the delays, then the frames
- `screen::Picture::chunks(&self) -> Vec<[u8; CHUNK]>`
- `protocol::picture_request(slot: u8, chunks: u16) -> Payload`
- `Transport::send_chunk(&mut self, chunk: &[u8; 4096]) -> Result<(), LinkError>`; returns once the keyboard has answered, `Rejected` after 1500 ms without the right answer
- `device::upload(t: &mut dyn Transport, p: &Picture, stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(usize, usize)) -> Result<(), UploadError>`
- `enum UploadError { NotStarted(LinkError), Stopped, Incomplete(LinkError) }`

- [ ] **Step 1: Write the failing tests**

```rust
// screen.rs
fn picture(slot: u8, frames: usize) -> Vec<u8> {
    let mut raw = vec![slot, frames as u8];
    raw.extend(vec![20; frames]);
    raw.extend(vec![7; frames * FRAME]);
    raw
}

#[test]
fn only_pictures_that_fit_their_slot_are_accepted() {
    for (slot, frames, fits) in [(0, 1, true), (0, 40, true), (0, 41, false), (1, 128, true), (1, 129, false), (2, 1, false), (0, 0, false)] {
        assert_eq!(Picture::parse(&picture(slot, frames)).is_some(), fits, "{slot} {frames}");
    }
    let whole = picture(1, 2);
    assert!(Picture::parse(&whole[..whole.len() - 1]).is_none());
    assert!(Picture::parse(&[]).is_none());
    for (delay, valid) in [(15, false), (16, true), (250, true), (251, false)] {
        let mut raw = picture(1, 1);
        raw[2] = delay;
        assert_eq!(Picture::parse(&raw).is_some(), valid, "{delay}");
    }
}

#[test]
fn the_header_comes_first_and_the_end_is_padded() {
    let chunks = Picture::parse(&picture(1, 2)).unwrap().chunks();
    assert_eq!(chunks.len(), 32);
    assert_eq!(chunks[0][..4], [2, 20, 20, 0xFF]);
    assert_eq!((chunks[0][255], chunks[0][256]), (0xFF, 7));
    assert_eq!((chunks[31][2879], chunks[31][2880]), (7, 0xFF));
    assert_eq!(Picture::parse(&picture(0, 40)).unwrap().chunks().len(), 633);
    assert_eq!(Picture::parse(&picture(1, 128)).unwrap().chunks().len(), 2026);
}

// device.rs, against SimTransport. `sim.pictures[slot]` is what the slot holds, `sim.shown` the slot on screen.
#[test] fn a_picture_arrives_whole_and_is_shown()
    // ops 18, 72, 02 once each; byte 2 and bytes 8, 9 of the 72 packet; pictures[1] equals the chunks; progress ends at (32, 32)
#[test] fn a_lost_answer_starts_again_from_the_first_chunk()
    // Fault::LoseChunkReply(3): Ok, two 72 packets, pictures[1] equals the chunks, waited_ms >= 2200
#[test] fn stopping_or_unplugging_partway_is_incomplete()
    // stop after 3 chunks: Err(Stopped); unplug after 3 chunks: Err(Incomplete(Disconnected)); no 02 after either
#[test] fn a_refused_request_changes_nothing()
    // Fault::Reject(99): Err(NotStarted(Rejected)), pictures unchanged
```

- [ ] **Step 2:** Run `cargo test --manifest-path src-tauri/Cargo.toml screen` and `... device`. Expected: they do not compile, because the names do not exist yet.
- [ ] **Step 3:** Implement the interfaces. `HidTransport` opens interface 2 at the first chunk and first reads away old input reports. An answer counts only if it starts `01 5A 02`. `upload` tries three times with 2200 ms between, asks `stop` before every chunk, and does not compare a checksum. The simulator writes each chunk as it arrives and shows the slot after the last.
- [ ] **Step 4:** Run all Rust tests. Expected: PASS.
- [ ] **Step 5:** Commit `feat: send a picture to the simulated keyboard`.

### Task 3: First picture on the real keyboard

**Files:** Modify `examples/probe.rs`, `docs/research/hardware-checks.md`.

**Interfaces, produces:** `probe picture <1|2> corners|moving [--yes]`. `corners` is one frame: red top left, green top right, blue bottom left, white bottom right, each 40 x 40 on black. `moving` is 128 frames with a white bar that moves down. Without `--yes` it prints slot and number of chunks and sends nothing.

- [ ] **Step 1:** Write the command. Run it without `--yes`. Expected: `slot 1, 1 frame, 16 chunks. Nothing sent.`
- [ ] **Step 2: Ask the user.** Ask whether Picture 2 is still QK Config's own animation or one of theirs with the file at hand. Say that it will be replaced and cannot be read back. Stop here without a clear yes.
- [ ] **Step 3:** Run `probe backup`, then `probe picture 2 corners --yes`. The user says which colour is in which corner. If they differ, record it and turn the pixels in Task 5 accordingly.
- [ ] **Step 4:** Run `probe picture 2 moving --yes`. Record the slowest and the total chunk time, whether typing works meanwhile, and whether the bar moves evenly. If a chunk took more than 750 ms, stop and look again at the 1500 ms limit.
- [ ] **Step 5:** Run `probe read`. Expected: keys, lights and settings are as in the backup.
- [ ] **Step 6:** Record the results and commit. **Stop the plan if any step differs from the facts above.**

### Task 4: Upload from the app, stop, and send again

**Files:** Modify `screen.rs`, `worker.rs`, `lib.rs`, `api.ts`, `state.fixture.ts`.

**Interfaces:**
- Consumes: Task 2.
- Produces, Rust: `Connection::Uploading { done: usize, total: usize }`; `Request::Upload { picture: Picture, reply }`; `screen::keep(dir, raw)`, `screen::sent(dir, slot)`, `screen::kept(dir, slot) -> Option<(Vec<u8>, bool)>`, where the flag is true once it was sent completely. Files: `screen-<slot>.part`, renamed to `screen-<slot>.bin` after success.
- Produces, commands: `send_picture` (raw body as for `Picture::parse`), `stop_picture()`, `kept_picture(slot)` (raw reply: one byte 1 or 0 for the flag, then the data; empty if none).
- Produces, TypeScript: `sendPicture(raw: Uint8Array): Promise<void>`, `stopPicture(): Promise<void>`, `keptPicture(slot: number): Promise<{ raw: Uint8Array; whole: boolean } | null>`.

- [ ] **Step 1: Write the failing tests** in `worker.rs` and `screen.rs`:
  - `an_upload_reports_progress_and_ends_ready`: `Uploading` goes up to its total, then `Ready`; `kept` gives `true`.
  - `an_interrupted_picture_can_be_sent_again`: unplugged after 3 chunks: the reply is "The keyboard was unplugged. The picture on it is incomplete. Plug it in, then send it again."; `kept` gives the same bytes and `false`, also in a new `Worker`.
  - `stopping_says_the_picture_is_incomplete`: the reply is "Stopped. The picture on the keyboard is incomplete until you send one again."
  - `qk_config_ends_an_upload_between_chunks`
  - `other_firmware_gets_no_picture`: no op is sent and no file is written.
  - `the_clock_waits_for_an_upload`: no op `28` between the first and the last chunk; the due sync runs afterwards.
- [ ] **Step 2:** Run them. Expected: they do not compile.
- [ ] **Step 3:** Implement. The stop flag is an `AtomicBool` in `Shared`, cleared when an upload starts. Send the UI at most ten progress events a second.
- [ ] **Step 4:** Run all Rust tests and `npm run check`. Expected: PASS.
- [ ] **Step 5:** Commit `feat: send pictures from the app`.

### Task 5: From a file to screen pixels

**Files:** Create `src/lib/picture.ts`, `src/lib/picture.test.ts`, `e2e/picture.spec.ts`.

**Interfaces, produces:**
- `limits = [40, 128]`
- `interface Loaded { width: number; height: number; frames: ImageBitmap[]; delays: number[] }` (delays in ms)
- `load(file: File): Promise<Loaded>`; throws an `Error` whose message is for the user
- `shorten(count: number, limit: number, how: "end" | "even"): number[]`; the frames to keep
- `area(width: number, height: number, how: "fit" | "fill", position: number): { x: number; y: number; w: number; h: number }`; position 0 to 1 along the side that is cut
- `toPixels(rgba: Uint8ClampedArray): Uint8Array`
- `pack(slot: number, delays: number[], frames: Uint8Array[]): Uint8Array`; delays in ms, clamped to 32 to 500 and halved

- [ ] **Step 1: Write the failing unit tests**

```ts
test("a long picture loses its end, or frames all along", () => {
  expect(shorten(5, 3, "end")).toEqual([0, 1, 2]);
  expect(shorten(94, 40, "even")).toHaveLength(40);
  expect(shorten(6, 3, "even")).toEqual([0, 2, 4]);
  expect(shorten(3, 40, "even")).toEqual([0, 1, 2]);
});
test("fit shows everything, fill leaves no border", () => {
  expect(area(270, 240, "fit", 0.5)).toEqual({ x: 0, y: 60, w: 135, h: 120 });
  expect(area(270, 240, "fill", 0)).toEqual({ x: 0, y: 0, w: 270, h: 240 });
  expect(area(270, 240, "fill", 1)).toEqual({ x: -135, y: 0, w: 270, h: 240 });
});
test("pixels are RGB565, low byte first", () => {
  const rgba = new Uint8ClampedArray([255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]);
  expect([...toPixels(rgba)]).toEqual([0x00, 0xf8, 0xe0, 0x07, 0x1f, 0x00, 0xff, 0xff]);
});
test("delays are sent in units of 2 ms, within what the keyboard plays", () => {
  expect([...pack(1, [20, 40, 900], [new Uint8Array(1), new Uint8Array(1), new Uint8Array(1)]).slice(0, 5)]).toEqual([1, 3, 16, 20, 250]);
});
```

- [ ] **Step 2: Write the failing browser tests** for `load`, with small files made in the test:
  - A two-frame GIF whose second frame holds one changed pixel: both frames are 2 x 2, and the untouched pixels of the second equal the first.
  - A transparent PNG: transparent parts become black.
  - A text file named `.gif`: "This file is not a picture the app can read."
  - A file over 50 MB: "This file is too large. The limit is 50 MB." It is refused before it is decoded.
  - A picture more than 4096 pixels wide or high: "This picture is too large. The limit is 4096 x 4096 pixels."
  - A GIF with 1,000 frames loads at most 500, and says so.
- [ ] **Step 3:** Run `npm test` and `npx playwright test picture`. Expected: FAIL, the module does not exist.
- [ ] **Step 4:** Implement with `ImageDecoder`. Scale each frame as it is decoded and close it, so that a large GIF does not stay in memory at full size. A still picture is one frame of 500 ms.
- [ ] **Step 5:** Run both again. Expected: PASS. Commit `feat: turn pictures into screen pixels`.

### Task 6: Two animations of our own

**Files:** Create `src/lib/animations.ts`, `e2e/animations.spec.ts`.

**Interfaces:**
- Consumes: `Loaded` from Task 5.
- Produces: `interface Animation { name: string; draw(ctx: OffscreenCanvasRenderingContext2D, frame: number): void }`, `animations: Animation[]`, `make(animation: Animation): Promise<Loaded>`; 135 x 240, 40 frames of 50 ms.

Both are drawn by code, so there are no image files and they fall under the app's MIT license. Nothing is copied or traced from QK Config's animations, and no brand name appears.

| Name | What it shows |
|---|---|
| Falling keys | Rounded keycaps with single letters, digits and arrows fall at different speeds on a dark blue background, in the app's accent colour and white |
| Hopping key | One large keycap with two eyes and a smile squashes, hops, blinks once and lands, on a plain warm background |

40 frames fit both pictures. Picture 2 plays the stored 50 ms; Picture 1 sets its own speed.

- [ ] **Step 1: Write the failing browser tests**
  - `each animation has 40 frames of 135 x 240 and 50 ms`
  - `each animation repeats without a jump`: `draw` with frame 40 gives the same pixels as with frame 0.
  - `each animation moves`: frames 0, 10, 20 and 30 are not all the same.
  - `each animation is the same every time`: two calls of `make` give the same pixels, so no `Math.random()`.
- [ ] **Step 2:** Run `npx playwright test animations`. Expected: FAIL, the module does not exist.
- [ ] **Step 3:** Implement with canvas shapes and the system font. Every position is a function of `frame / 40`; a falling key moves a whole number of loops in 40 frames.
- [ ] **Step 4:** Run it again. Expected: PASS.
- [ ] **Step 5:** Show the user both animations as moving previews, and change them until the user is happy. Commit `feat: two animations of our own`.

### Task 7: The Screen page

**Files:** Create `src/lib/Screen.svelte`, `e2e/screen.spec.ts`. Modify `App.svelte`, `e2e/app.ts`.

**Interfaces, consumes:** Tasks 4, 5 and 6.

What the user sees:

```
Screen
[Picture 1] [Picture 2]

+---------+   Picture    [Choose a file]   sunset.gif, 94 frames
|         |              [Falling keys] [Hopping key]
|         |   Size       (Fit) (Fill)   Position ---o---
| preview |   Too long   (Cut the end) (Skip frames evenly)
|         |   Speed      ---o---   40 ms a frame
+---------+   [Send to keyboard]   about 1 minute

This replaces Picture 2 on the keyboard. The app cannot read the old one back, so keep its file.
```

- [ ] **Step 1: Write the failing browser tests**
  - `the page shows what was last sent from this PC`, and says "Nothing sent from this PC yet" if there is nothing.
  - `choosing a file shows it, and sending sends exactly that`: checks slot, frame count, delays and length of the raw data.
  - `an animation that comes with the app can be sent without a file`, to either picture.
  - `a long GIF asks how to shorten it`: only for more than 40 or 128 frames; the frame count follows the choice.
  - `Picture 1 follows typing speed`: no Speed row; the text is "The keyboard plays Picture 1 faster while you type."
  - `an upload shows its progress and can be stopped`: "Sending 316 of 633" in the bottom bar and a **Stop** button; Apply, the clock and Send are off; the Keys page can be edited.
  - `an incomplete picture can be sent again after a restart`
  - `closing during an upload asks once`: "Stop sending the picture? It will be incomplete on the keyboard." with Cancel and Esc.
  - `the preview does not move by itself with reduced motion`: a **Play** button instead.
  - `the page fits and reads well`, light and dark, at 1100 x 720, with axe, as for the other pages.
- [ ] **Step 2:** Run `npx playwright test screen`. Expected: FAIL, the Screen button is off.
- [ ] **Step 3:** Implement. Use the existing `rows`, `chip`, `row` and `hint` styles. Closing to the tray hides the window during an upload, as during a save.
- [ ] **Step 4:** Run all suites. Expected: PASS. Commit `feat: a page for the screen's pictures`.

### Task 8: Check with the user, then the documents

- [ ] **Step 1:** Build a test copy. With the user: send a GIF of their own to Picture 2 and look at colours, direction and speed; send one to Picture 1 and type, to see that it speeds up; press Stop halfway, then send again; pull the cable halfway, plug in, then send again; send Falling keys and Hopping key; put the original back from QK Config's folder.
- [ ] **Step 2:** Record the results in `hardware-checks.md`. Update `README.md` with new light and dark screenshots, `CODE_INDEX.md`, the design (sections 4 and 5.6), `CLAUDE.md` (new files) and `docs/backlog.md`.
- [ ] **Step 3:** Get one independent review of the whole branch, fix what matters, and run all suites again. Merging, pushing and releasing are the user's decisions.
