# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Writing Style

- Use plain, technical language. Clear enough to understand without being simplified.
- No em dashes. Use a comma, colon, semicolon, or rewrite the sentence.
- No emoji unless the user explicitly asks.
- No filler phrases. Keep descriptions succinct.

## README Format (if public GitHub project)

- **Hero** -- project name, one-line tagline, one paragraph: what it does and who it is for
- **Pipeline/phase table** -- multi-step processes go in a table, not a flat list
- **Features by area** -- group features into logical sections rather than one flat list
- **No stale backlog** -- remove shipped or outdated "planned" items
- **Build and storage** -- commands only, no narrative padding
- **License** -- always include

## Privacy and Security Directive

**Never include in git commits:**
- Filesystem paths containing usernames or home directories (e.g. `/home/username/`, `/mnt/c/Users/...`)
- Usernames, email addresses, real names, or any personal identifiers
- SSH keys, API tokens, credentials, or secrets of any kind
- Hostnames, internal IPs, or network details
- Any other personally identifiable information (PII)

If this project is hosted publicly, every commit is visible. When in doubt, leave it out.
Make changes path-agnostic rather than hardcoding local paths.

## What This Is

A Windows desktop app that replaces QK Config for one keyboard, the QK100 tri-mode. Rust and Tauri 2 core, Svelte 5 UI. It talks to the keyboard over USB HID.

- Design: `docs/superpowers/specs/2026-12-30-qk100-configurator-design.md`
- Protocol evidence: `docs/research/2026-12-30-qk100-reverse-engineering.md`
- Function map: `CODE_INDEX.md`; read it before source files

## Resuming Work

1. Run `graphify update .` (local, free), then `graphify query "<question>"` to locate code. The graph is git-ignored.
2. Read `git log --oneline` and the newest plan in `docs/superpowers/plans/`.
3. Read `docs/research/hardware-checks.md` for what has been proven on a real keyboard.
4. Read `docs/backlog.md` for what is wanted next.

The app is shared for free on GitHub with other QK100 owners, under the MIT license. Keep `README.md` and `docs/images/` (screenshots of the UI with test data, light and dark) in step with the app.

## Safety Rules

- Never send an op that the design does not list. Never flash firmware.
- Ask the user before the first hardware write of any new kind.
- Never talk to the keyboard while `DeviceDriver.exe` (QK Config) is running.

## Commands

```bash
npm install
npm run tauri dev                                      # run the app
cargo test --manifest-path src-tauri/Cargo.toml        # Rust tests
cargo test --manifest-path src-tauri/Cargo.toml keymap # one module
npm test                                               # UI unit tests
npm run e2e                                            # UI browser tests
node scripts/index-check.mjs                           # CODE_INDEX.md against the code; run before each commit
pwsh scripts/release.ps1                               # release files in target/release-files; use this, not a plain build, for anything shared by hand
gh workflow run release.yml -f draft=true              # a real release: GitHub builds and signs main, and leaves a draft; publish only when the user says so
cargo run --manifest-path src-tauri/Cargo.toml --example probe -- read    # read the real keyboard
cargo run --manifest-path src-tauri/Cargo.toml --example probe -- backup  # save it under hardware/backups
```

## Architecture Summary

- `src-tauri/src/protocol.rs`: packet building and parsing, no I/O
- `src-tauri/src/keymap.rs`, `src-tauri/data/`: layers, factory keymap, key shapes
- `src-tauri/src/lights.rs`: safe and starting values for lighting and settings
- `src-tauri/src/transport.rs`, `sim.rs`: real and simulated keyboard links
- `src-tauri/src/device.rs`: transactions
- `src-tauri/src/screen.rs`: pictures for the screen, and the copies kept on the PC
- `src-tauri/src/backup.rs`: saved copies of the keyboard
- `src-tauri/src/apply.rs`: saving key edits
- `src-tauri/src/worker.rs`: the one thread that owns the keyboard
- `src-tauri/src/tray.rs`, `autostart.rs`, `preferences.rs`: tray icon, start with Windows, choices about the app
- `src-tauri/src/lib.rs`: Tauri entry point and commands
- `src/App.svelte`: UI; `src/lib/picture.ts`, `animations.ts`: picture files and built-in animations to screen pixels

## Documentation Maintenance

Keep these files current whenever code changes:

| Change | Update required |
|--------|----------------|
| Function added, renamed, moved, or removed | `CODE_INDEX.md` — update or add the entry with correct `file:line` |
| New source file added | `CODE_INDEX.md` — add a section; `CLAUDE.md` Architecture Summary — add the file |
| Architecture or pipeline changes | `CLAUDE.md` Architecture Summary |
| New dependency | `CLAUDE.md`, What This Is; run `node scripts/licences.mjs` for `THIRD-PARTY-LICENSES.txt` |

Do not wait until the end of a task — update documentation as part of the same change.
