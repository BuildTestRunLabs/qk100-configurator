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
| Two reads in a row | Identical | Pass |

Settings bytes 6 to 8 are exactly the fixed values QK Config's clock sync writes, and its factory reset would leave `01 00 02`. This supports the finding that its clock sync overwrites the sleep setting.

Not checked yet: every write, clock, screen upload, and which effect number has which name.
