# QK100 Configurator Code Index

Find functions here before reading source. Update it in the same commit as any function added, renamed, moved or removed.

## src-tauri/src/protocol.rs
Packet building and parsing. No I/O.

| Symbol | Purpose |
|--------|---------|
| `Section`, `Section::packets` | Readable storage areas and their size in packets |
| `read_request`, `write_keymap_request` | Command packets with parameters |
| `begin`, `commit`, `finish` | Session control packets |
| `is_ack` | Whether a reply accepts the command |
| `parse_device_info` | USB IDs and revision from op `05` |

## src-tauri/src/lib.rs
Small; read the whole file.
