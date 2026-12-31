# QK100 Configurator Code Index

Find functions here before reading source. Update it in the same commit as any function added, renamed, moved or removed. `node scripts/index-check.mjs` finds names that are gone and files that are left out.

## src-tauri/src/protocol.rs
Packet building and parsing. No I/O.

| Symbol | Purpose |
|--------|---------|
| `Section`, `Section::packets` | Readable storage areas and their size in packets |
| `read_request`, `write_request`, `clock_request` | Command packets with parameters |
| `clock` | The data packet that sets the clock |
| `select_slot` | Selects the slot for the next picture |
| `picture_request` | Announces a picture |
| `begin`, `commit`, `finish` | Session control packets |
| `is_ack`, `is_pending`, `checksum` | Whether a reply accepts the command; the sum a commit reply carries |
| `parse_device_info` | USB IDs and revision from op `05`, as `DeviceInfo` |

## src-tauri/src/keymap.rs
Key layers, factory keymap and physical layout. Data files are in `src-tauri/data/`.

| Symbol | Purpose |
|--------|---------|
| `Layer::from_bytes`, `is_programmed` | Parse a stored layer; whether the keyboard uses it |
| `Layer::effective` | The stored layer, or the factory one if not programmed |
| `Layer::with_key` | Copy with one key changed, ready to write |
| `factory`, `layout` | Bundled factory codes and key shapes (`KeyShape`) |

## src-tauri/src/lights.rs
| Symbol | Purpose |
|--------|---------|
| `allowed` | Whether a lighting or settings value is safe to write |
| `written` | Whether the section was ever written |
| `in_effect` | The stored section, or starting values if it was never written |

## src-tauri/src/transport.rs
Finding, opening and talking to a real keyboard.

| Symbol | Purpose |
|--------|---------|
| `Transport`, `LinkError` | What a keyboard link must do, and how it fails |
| `pick_command_interface` | Accepts only a complete QK100 among the interfaces found (`Candidate`) |
| `keyboard_present` | Whether one is plugged in; sends nothing |
| `on_bluetooth` | Whether one is connected over Bluetooth, and its battery level; asks Windows only |
| `HidTransport` | The real USB link; opens the screen interface for the first picture |
| `vendor_app_running` | Whether QK Config is open |
| `pc_clock` | Clock packet for the PC's local time |
| `wide` | Text as Windows functions expect it |

`claim` in `transport.rs` is a named Windows mutex held by the app or `probe`, so only one of them uses the keyboard. `show_running_copy` in `lib.rs` handles a second start.

## src-tauri/examples/probe.rs
Hardware checks from the command line: `read`, `backup`, `set` (needs a matching backup and `--yes`), `light`, `setting`, `picture` and `clock` (need `--yes`; the first two save through `apply`), `restore` (key layers only, saves a backup first, needs `--yes`). `open` stops on any other model or firmware.

## src-tauri/src/sim.rs
Test-only. `SimTransport` is an in-memory QK100; `Fault` makes it reject commands or unplug.

## src-tauri/src/device.rs
Transactions with the keyboard.

| Symbol | Purpose |
|--------|---------|
| `command` | Send one command and check the reply |
| `write_section`, `write_layer`, `WriteError` | Replace one section and read it back; the error says whether anything was erased |
| `set_clock`, `send_clock_packet` | Set the keyboard's clock; the transfer for that and for selecting a slot |
| `upload`, `upload_once`, `UploadError` | Replace a picture; a lost answer starts again from the first chunk |
| `write_once`, `start_write`, `send_data` | The safe-to-repeat and the erasing halves of a write |
| `read_once` | One read with its checksum result |
| `read_section`, `read_layer` | Read a storage area; retries the whole read after 2.2 s of silence |

## src-tauri/src/screen.rs
| Symbol | Purpose |
|--------|---------|
| `Picture::parse`, `Picture::chunks` | Check a picture against its slot; the bytes the keyboard stores |
| `keep`, `sent`, `forget`, `incomplete`, `kept` | The copy on this PC: `.part` until all of it arrived, then `.bin` |
| `folder`, `save`, `saved`, `open` | The library, in `backups\pictures` |
| `original` | A picture the keyboard came with, copied from QK Config |

## src-tauri/src/backup.rs
| Symbol | Purpose |
|--------|---------|
| `read_keys` | Read the firmware revision and the four layers, all the window shows |
| `capture` | Read every section as raw bytes, for a backup |
| `Backup`, `BackupInfo` | What a file holds; what the list shows |
| `save`, `load` | JSON file; `load` checks sizes |
| `write_json` | Writes a whole file or leaves the old one |
| `list`, `load_named` | Backups offered to the user; only listed names can be loaded |
| `prune` | Deletes the oldest beyond a number, never the newest |

## src-tauri/src/apply.rs
| Symbol | Purpose |
|--------|---------|
| `apply` | Back up, change only the edited positions, write, verify |
| `KeyEdit` | One changed byte: layer, position and code |
| `ApplyError` | Its text is what the user reads |
| `LIGHTING`, `SETTINGS` | Layer numbers 4 and 5 in edits and saves |
| `effective`, `in_effect` | Stored bytes as the keyboard uses them; what an unfinished save may have damaged shows its bytes from before |
| `Unfinished`, `unfinished`, `forget_unfinished` | The record of a save that did not finish: bytes from before for damaged layers, and all changes still wanted |

## src-tauri/src/worker.rs
The only owner of the keyboard. Runs on its own thread.

| Symbol | Purpose |
|--------|---------|
| `Connection`, `Snapshot` | What the UI is told |
| `Host` | Access to the PC, faked in tests |
| `Watched` | The link during a read; ends it when QK Config opens or the cable is pulled |
| `Worker::tick` | One poll: vendor app, presence on the cable, Bluetooth, then read |
| `Worker::refresh`, `dismiss` | Ask for a new read; leave the keyboard as it is after an unfinished save |
| `Worker::apply` | Save edits, report progress, update the snapshot |
| `Worker::set_clock`, `writable` | Set the clock; the checks before any change |
| `Worker::upload`, `Worker::stop` | Send a picture and report progress; the flag that ends it |
| `Worker::prune` | Applies the backup limit after a good save or a new limit; not while a save is unfinished |
| `Worker::sync_clock` | Sets the clock on connecting and once a day, if wanted; tries a failed sync or read again after 5 minutes |
| `Request`, `Worker::run` | Poll loop that serves read and save requests |
| `read_all` | `read_keys` turned into a `Snapshot` with effective layers |
| `Worker::read_late` | Lighting and settings, read just after the keys are shown |

## src-tauri/src/tray.rs
`add` makes the tray icon and its menu; `show` brings the window back, or makes it again; `set_clock` serves the menu while there is no window; `exit` asks the page, and quits if no page answers; `listen` and `show_running` let a second start show the first window.

## src-tauri/src/autostart.rs
Start with Windows, kept only in the registry: `enabled`, `set`, `update_path`.

## src-tauri/src/preferences.rs
`Preferences` (clock sync, tray choices, backups to keep) with `load` and `save`, in `preferences.json`.

## src-tauri/src/lib.rs
Started by `main.rs`; `build.rs` is Tauri's build step. Tauri setup, the commands, the `state` event, minimising to the tray, and staying alive without a window.

## src/lib/keycodes.ts
| Symbol | Purpose |
|--------|---------|
| `label` | Full name of a key code |
| `legend` | Short text for the key face; always part of the label |
| `groups` | What the picker offers |
| `codeFromKey` | Browser key name to key code |

## src/lib/draft.ts
| Symbol | Purpose |
|--------|---------|
| `edit`, `discard`, `undo`, `redo` | Return a new draft |
| `rebase` | Follows keys another program changed |
| `put` | Layers with edits in place |
| `changes`, `view` | Edits that differ from the keyboard; layers as they would be after saving |

## src/lib/guards.ts
| Symbol | Purpose |
|--------|---------|
| `resolve` | The code a key sends while given layers are on |
| `closeAction` | What quitting does: close, ask or wait |
| `warnings`, `needsConfirm` | Ways the user could get stuck; functions that ask first |
| `mediaMode`, `mediaKeys` | Which media option is set; edits that choose one and remove the others |
| `fillFrom` | Edits from a whole set of layers, lighting and settings |

## src/lib/device.ts
| Symbol | Purpose |
|--------|---------|
| `LIGHTING`, `SETTINGS`, `EFFECT` to `DATE_ORDER` | Layer numbers and byte positions |
| `allowed` | Safe values, the same as `lights.rs` |
| `effects`, `sleepTimes`, `timeFormats`, `dateOrders` | Names shown for the values |
| `COLOUR` to `SPEED`, `SLEEP`, `TIME_FORMAT` | More byte positions |
| `sectionsOf` | A snapshot as six lists for the draft |
| `colourOf`, `colourEdits`, `count` | Colour bytes to and from `#rrggbb`; changes as the user counts them |

## src/lib/LightBar.svelte, Settings.svelte
The two pages. They show draft bytes and report edits; the clock row and "Send again" act at once.

## src/lib/Screen.svelte
The Screen page: four slots, one choice for each, the moving preview, the library, and `packed`, which makes the bytes to send. It stays loaded once opened.

## src/lib/picture.ts
| Symbol | Purpose |
|--------|---------|
| `WIDTH`, `HEIGHT`, `limits`, `FASTEST`, `SLOWEST`, `CLOSEST` | Screen size, frames for each slot, limits of speed and zoom |
| `sizeOf`, `load` | Type and size before decoding; a file as frames |
| `first` | First frame of a file, for the library |
| `shorten`, `pace`, `typingPace`, `duration`, `area` | Frames to keep, their speed, slot 1's speed, time to send, place on the screen |
| `toFile`, `frameOf` | A sent picture as a PNG file; one of its frames |
| `toPixels`, `fromPixels`, `pack` | RGB565 and back; what `send_picture` takes |

## src/lib/apng.ts
`apng` joins PNG pictures into one that moves.

## src/lib/animations.ts
`animations`, the two that come with the app, drawn by code; `make` turns one into frames.

## src/lib/AppOptions.svelte
Tray and start-with-Windows choices on the Settings page; they work without a keyboard.

## src/lib/BackupOptions.svelte
How many backups to keep, their number and size, and the button for their folder. `setKeepBackups` in `App.svelte` asks before any are deleted.

## src/lib/api.ts
Types shared with Rust (checked by `state.fixture.ts`), one function per command, and `watchState` (current state, then every change).

## src/lib/KeyMap.svelte
The drawn keyboard. `move` picks the next key for an arrow press.

## src/lib/capture.ts, KeyTest.svelte
`captureKeys` takes key presses away from the page, for Record and the key test. `KeyTest` tracks held and tested keys.

## src/lib/Backups.svelte
The Restore panel: default keys and the list of backups.

## src/lib/KeyPicker.svelte, ChangeBar.svelte, Confirm.svelte
Function search and Record for the selected key; undo, redo, discard and apply; the one kind of pop-up.

## src/App.svelte
Window layout, the draft, and the save flow: `pick` and `reset` edit the draft, `apply` asks about `warnings`, `save` sends, `restore` and `restoreBackup` fill the draft, `askToClose` guards the close button, `show` switches pages, `setClockNow` and the effect above it set the clock. `status` and `blocked` hold the texts of the bottom bar; the battery is drawn at the end of the menu. `src/main.ts` starts it.

## e2e/
`app.ts` is the stand-in for the Rust side and shared helpers. The `*.spec.ts` files are browser tests, including contrast and overflow checks. `gif.ts` makes small GIF files for them.

## scripts/release.ps1
Builds the release files into `target/release-files`: the app, the installer and their checksums. It takes the user name out of the source paths Rust writes into the app, and stops if the name is still found. Publishes nothing.

## scripts/licences.mjs
Writes `THIRD-PARTY-LICENSES.txt` from the packages linked into the app, and stops if one has no licence text. `scripts/licences/` holds the texts that packages leave out.

## scripts/index-check.mjs
Compares this file with the code.

## .github/
`workflows/checks.yml` runs all tests and `index-check.mjs` on every push. `workflows/release.yml` is started by hand: it builds the release files with `scripts/release.ps1`, and if asked signs them and makes a draft release. `dependabot.yml` proposes updates of the actions it uses.

## src-tauri/windows/hooks.nsh
Adds to the installer: it asks to exit the app if a copy runs from any folder. Tauri only checks the folder it installs to.
