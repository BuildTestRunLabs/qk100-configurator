# QK100 Configurator

**A clean, fast Windows app for setting up the QK100 tri-mode keyboard.**

Change what your keys do, set the light bar, put your own pictures on the small screen, and set the keyboard's clock and sleep time. It is a free replacement for QK Config, for people who own a QK100 and want an app that is sharp, quick and hard to break things with.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/keys-dark.png">
  <img alt="The Keys page: a drawing of the keyboard with F12 changed to volume up" src="docs/images/keys-light.png">
</picture>

> **Unofficial.** Not made or approved by Qwertykeys, who make the QK100. Use it at your own risk. For their guide, software and firmware, see [Official Qwertykeys links](#official-qwertykeys-links).

## Will it work with my keyboard?

| You need | Details |
|---|---|
| Keyboard | QK100 tri-mode, the one with the small screen |
| Firmware | 1.27. With any other version the app shows your keys but will not change anything |
| Connection | The USB cable. Your saved changes stay on the keyboard, but the app cannot change anything over Bluetooth or 2.4 GHz. Over Bluetooth it shows the battery level |
| PC | Windows 11, 64-bit. Windows 10 is not supported |

## How it works

| Step | What happens |
|---|---|
| 1. Connect | Close QK Config and plug in the cable. The app reads what is on the keyboard |
| 2. Change | Click a key or a setting. Nothing is sent yet, and you can undo everything |
| 3. Apply | The app saves a backup, writes only what changed, and reads it back to check |

## What you can do

### Keys
- Change any key on four layers, including the Fn layer.
- Find a function by searching, or press **Record** and type the key you want.
- Set up media keys in one click: hold Fn with F7 to F12, or switch the whole row with Fn+Esc.
- Try out every key with **Key test**, which changes nothing.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/media-dark.png">
  <img alt="The media key choices: none, hold Fn, or a Fn and Esc switch" src="docs/images/media-light.png">
</picture>

### Light bar
- Six effects: Wave, Breathe, Cycle, Bright, Scan and Off.
- Set colour, brightness and speed where the effect uses them.
- Bring your saved look back after changing the lights with the keyboard's own keys.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/light-bar-dark.png">
  <img alt="The Light bar page with the Wave effect in purple" src="docs/images/light-bar-light.png">
</picture>

### Screen
- Put your own GIF, PNG or JPEG in any of the keyboard's four slots. Fn with the left and right arrows shows them.
- The preview plays as the keyboard will, with its speed and its colours.
- Files you add stay in a library, next to the backups. Two animations come with the app. The two your keyboard came with are copied there if QK Config is installed.
- Choose the part that shows: fill or fit, zoom, and drag. Set the speed, and shorten GIFs that are too long.
- Before a picture is replaced, the app can save a copy of it. Each slot names the file it holds if your library has it, and the app then does not suggest a copy. It warns you if it has no copy.
- Clear a slot. Slots 3 and 4 then show the QK logo; slots 1 and 2 cannot be empty, so they show black.
- Sending 40 frames takes about 2 minutes. You can stop it, and send the picture again if something interrupts it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/screen-dark.png">
  <img alt="The Screen page with four slots, a preview of falling keys and the library" src="docs/images/screen-light.png">
</picture>

| | Frames | Speed |
|---|---|---|
| Slot 1 | Up to 40 | Set by the keyboard: faster while you type |
| Slots 2 to 4 | Up to 128 | Yours, 32 to 500 ms a frame |

### Settings and clock
- Choose the sleep time, 12 or 24 hour time, and the date order. The keyboard sleeps only over Bluetooth or the wireless receiver, not on the cable.
- The app keeps the clock in sync with your PC: each time the keyboard connects and once a day, also from the tray. The keyboard then shows its clock page; Fn with the left and right arrows brings your picture back. You can turn that off, or set the clock once.
- The clock, the time settings and sleep over Bluetooth have been checked on a real keyboard.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png">
  <img alt="The Settings page with sleep time, time format, date and clock" src="docs/images/settings-light.png">
</picture>

### Safety and privacy
- Every Apply makes a backup first. **Restore** brings back a backup or the default keys.
- Keep all backups, or only the newest 1 to 999. **Open backup folder** on the Settings page shows where they are.
- If the cable comes out during a save, the app offers to finish the save or put back what was there.
- It warns you before a change that could leave you without a key you need.
- It never changes the keyboard's firmware.
- It has no account, no tracking and no internet access.
- [SECURITY.md](SECURITY.md) lists what the app can do on your PC, and how to report a security problem privately.

## What it cannot do

- Record macros yet, see [To do](#to-do). Use QK Config for those, but not at the same time as this app.
- Copy the pictures that are on the keyboard now. It cannot send them back, so one without a file is gone once you replace it.
- Make slots 2 to 4 follow your typing. The keyboard does that for slot 1 only.
- Light the keys. The QK100 has six lights in the bar above the screen, and none under the keys.
- Show several colours of your choice. The keyboard stores one colour, and "Many colours" is a set built into it.
- Change the white Caps Lock and Num Lock lights, or smooth out the effects. Both are fixed in the keyboard.
- Show changes you made to the lights with the keyboard's own keys. The keyboard does not report them.

## To do

- [ ] **Macros:** record a series of key presses and put it on a key.
- [ ] **Frame editing on the Screen page:** change the order of frames, delete single frames, and set a time for each. Adding, previewing and sending pictures already works.

## Get the app

Download it from the [latest release](https://github.com/BuildTestRunLabs/qk100-configurator/releases/latest):

| File | For |
|---|---|
| `qk100-configurator-<version>-setup.exe` | Most people. Installs the app for your Windows user |
| `qk100-configurator-<version>.exe` | The app as a single file, nothing to install |

The app is not signed, so Windows may show "Windows protected your PC". The release page explains how to check your download against `SHA256SUMS.txt`. If it matches, choose **More info**, then **Run anyway**.

To remove an installed app, use **Settings > Apps > Installed apps** in Windows. For the single file, turn off **Start with Windows**, exit it from the tray, then delete that file and the two folders below.

| Folder | Holds |
|---|---|
| `%APPDATA%\local.qk100.configurator` | Backups of your keyboard, your pictures in `backups\pictures`, and your choices about the app |
| `%LOCALAPPDATA%\local.qk100.configurator` | Window data and unsaved changes |

### Build it yourself

You need [Git](https://git-scm.com), [Node.js](https://nodejs.org) 24, [Rust](https://rustup.rs) 1.100 or newer, and the "Desktop development with C++" part of the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).

```powershell
git clone https://github.com/BuildTestRunLabs/qk100-configurator.git
cd qk100-configurator
npm ci
npm run tauri build -- --no-bundle
```

The app is a single file, `src-tauri\target\release\qk100-configurator.exe`. Put it where you like and open it.

## If something goes wrong

| Problem | Try this |
|---|---|
| "Plug in the QK100 with its USB cable" | Use the cable, and set the keyboard to wired mode |
| "The QK100 is connected over Bluetooth" | Set the keyboard to wired mode. In Bluetooth mode the PC cannot see it over the cable |
| "Close QK Config to continue" | Close QK Config, also from the tray. Two apps must not talk to the keyboard at once |
| You can look but not change | Your firmware is not 1.27 |
| A key does the wrong thing | Open **Restore**, pick a backup or **Restore default keys**, then press **Apply** |

## Official Qwertykeys links

| Link | For |
|---|---|
| [QK100 Wireless PCB Guide](https://qwertykeys.notion.site/QK100-Wireless-PCB-Guide-2a172f718bf14d1b8e8679b5f12a96a7) | Official documentation and downloads |
| [Firmware page](https://www.qwertykeys.com/pages/fw) | Official firmware |
| [Qwertykeys Discord](https://discord.com/invite/qwertykeys) | Their community |

Please report problems with this app here on GitHub, not to Qwertykeys.

## For developers

Rust and Tauri 2, with a Svelte 5 interface. The tests use a simulated keyboard, so you do not need a real one. The browser tests run in Microsoft Edge.

```powershell
npm run tauri dev                                 # run the app
cargo test --manifest-path src-tauri/Cargo.toml   # core tests
npm test                                          # interface logic
npm run e2e                                       # browser tests
```

- [CODE_INDEX.md](CODE_INDEX.md): where everything is
- [How the keyboard talks to a PC](docs/research/2026-12-30-qk100-reverse-engineering.md)
- [What has been checked on a real keyboard](docs/research/hardware-checks.md)
- [Design](docs/superpowers/specs/2026-12-30-qk100-configurator-design.md)

## License

[MIT](LICENSE). The open source code inside the app has its own licences, listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
