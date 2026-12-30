# Hardware Checks

Results from a real QK100 on firmware 1.27. Commands are run with `src-tauri/src/bin/probe.rs`.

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
