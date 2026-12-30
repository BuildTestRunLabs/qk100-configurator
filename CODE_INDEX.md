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

## src-tauri/src/keymap.rs
Key layers, factory keymap and physical layout. Data files are in `src-tauri/data/`.

| Symbol | Purpose |
|--------|---------|
| `Layer::from_bytes`, `is_programmed` | Parse a stored layer; whether the keyboard uses it |
| `Layer::effective` | The stored layer, or the factory one if not programmed |
| `Layer::with_key` | Copy with one key changed, ready to write |
| `factory`, `layout` | Bundled factory codes and key shapes |

## src-tauri/src/transport.rs
Finding, opening and talking to a real keyboard.

| Symbol | Purpose |
|--------|---------|
| `Transport`, `LinkError` | What a keyboard link must do, and how it fails |
| `pick_command_interface` | Accepts only a complete QK100 |
| `keyboard_present` | Whether one is plugged in; sends nothing |
| `HidTransport` | The real USB link |
| `vendor_app_running` | Whether QK Config is open |

## src-tauri/src/bin/probe.rs
Command-line hardware checks. Small; read the whole file.

## src-tauri/src/sim.rs
Test-only. `SimTransport` is an in-memory QK100; `Fault` makes it reject commands or unplug.

## src-tauri/src/device.rs
Transactions with the keyboard.

| Symbol | Purpose |
|--------|---------|
| `command` | Send one command, check the reply, retry once |
| `read_section`, `read_layer` | Read a storage area; ends with the commit QK Config sends |

## src-tauri/src/lib.rs
Small; read the whole file.
