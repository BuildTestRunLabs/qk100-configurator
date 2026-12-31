//! Command-line hardware checks. An example, not a program in `src/bin`, so that the installer does not include it.

use std::error::Error;
use std::path::Path;
use std::time::Instant;

use qk100_configurator_lib::apply::{KeyEdit, LIGHTING, SETTINGS, apply};
use qk100_configurator_lib::backup;
use qk100_configurator_lib::device::{read_layer, read_section, set_clock, upload, write_layer};
use qk100_configurator_lib::protocol::{DeviceInfo, Section, parse_device_info};
use qk100_configurator_lib::screen::{FRAME, Picture};
use qk100_configurator_lib::transport::{HidTransport, claim, pc_clock, vendor_app_running};

const EXPECTED: DeviceInfo = DeviceInfo { vid: 0x05AC, pid: 0x024F, revision: 0x0127 };

const BACKUPS: &str = "hardware/backups";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if vendor_app_running() {
        return Err("QK Config is running. Close it first.".into());
    }
    let _claim = claim().ok_or("The QK100 app is open. Close it first.")?;
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["read"] => read(&mut open()?),
        ["backup"] => {
            let path = backup::save(Path::new(BACKUPS), &capture(&mut open()?)?)?;
            println!("saved {}", path.display());
            Ok(())
        }
        ["set", layer, position, code] => set(layer, position, code, false),
        ["set", layer, position, code, "--yes"] => set(layer, position, code, true),
        ["light", effect, colour, kind, brightness, speed, ref yes @ ..] => {
            let rgb = u32::from_str_radix(colour, 16)?.to_be_bytes();
            let values = [effect.parse()?, rgb[1], rgb[2], rgb[3], kind.parse()?, brightness.parse()?, speed.parse()?];
            let edits = [0, 1, 2, 3, 8, 9, 10].into_iter().zip(values);
            save(edits.map(|(position, code)| KeyEdit { layer: LIGHTING, position, code }).collect(), yes == ["--yes"])
        }
        ["setting", position, value, ref yes @ ..] => save(
            vec![KeyEdit { layer: SETTINGS, position: position.parse()?, code: value.parse()? }],
            yes == ["--yes"],
        ),
        ["clock", ref yes @ ..] => {
            println!("clock packet: {:02X?}", &pc_clock()[..11]);
            if yes != ["--yes"] {
                return Err("nothing sent. Add --yes to send.".into());
            }
            set_clock(&mut open()?, &pc_clock, &vendor_app_running).map_err(|e| format!("clock failed: {e:?}"))?;
            println!("accepted");
            Ok(())
        }
        ["picture", number @ ("1" | "2"), kind @ ("corners" | "moving"), ref yes @ ..] => picture(number == "2", kind == "moving", yes == ["--yes"]),
        ["restore", file, "--yes"] => restore(Path::new(file)),
        _ => Err("usage: probe read | backup | set <layer> <position> <hex code> --yes | light <effect> <rrggbb> <type> <brightness> <speed> --yes | setting <position> <value> --yes | clock --yes | picture <1|2> <corners|moving> --yes | restore <file> --yes".into()),
    }
}

/// Opens the keyboard and stops unless it is the analysed model and firmware.
fn open() -> Result<HidTransport, Box<dyn Error>> {
    let mut t = HidTransport::open().map_err(|e| format!("cannot open a QK100: {e:?}"))?;
    let data = read_section(&mut t, Section::DeviceInfo)
        .map_err(|e| format!("device info failed: {e:?}"))?;
    let info = parse_device_info(&data);
    println!("device info: {info:04X?}");
    if info != Some(EXPECTED) {
        return Err(format!("unexpected device info: {data:02X?}").into());
    }
    Ok(t)
}

fn read(t: &mut HidTransport) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all("hardware")?;
    let sections = [
        ("keymap0", Section::Keymap(0)),
        ("keymap1", Section::Keymap(1)),
        ("keymap2", Section::Keymap(2)),
        ("keymap3", Section::Keymap(3)),
        ("lighting", Section::Lighting),
        ("settings", Section::Settings),
        ("macros", Section::Macros),
    ];
    for (name, section) in sections {
        let data = read_section(t, section).map_err(|e| format!("{name} failed: {e:?}"))?;
        println!("{name}: {} bytes", data.len());
        for row in data.chunks(32).filter(|r| r.iter().any(|b| *b != 0)) {
            println!("  {}", row.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
        }
        std::fs::write(format!("hardware/{name}.bin"), &data)?;
    }
    Ok(())
}

fn capture(t: &mut HidTransport) -> Result<backup::Backup, String> {
    backup::capture(t).map_err(|e| format!("backup failed: {e:?}"))
}

/// Changes one key. Only runs when a saved backup holds the keyboard's current layers.
fn set(layer: &str, position: &str, code: &str, confirmed: bool) -> Result<(), Box<dyn Error>> {
    let (layer, position, code) = (layer.parse::<u8>()?, position.parse::<u8>()?, u8::from_str_radix(code, 16)?);
    if layer > 3 || position > 190 {
        return Err("layer must be 0 to 3 and position 0 to 190".into());
    }
    let mut t = open()?;
    let now = capture(&mut t)?;
    let backed_up = std::fs::read_dir(BACKUPS)?
        .filter_map(|entry| backup::load(&entry.ok()?.path()).ok())
        .any(|saved| saved.layers == now.layers);
    if !backed_up {
        return Err("no backup matches the keyboard. Run probe backup first.".into());
    }
    let old = read_layer(&mut t, layer).map_err(|e| format!("read failed: {e:?}"))?;
    let new = old.with_key(layer as usize, position, code);
    let before = old.effective(layer as usize).0[position as usize];
    println!("layer {layer} position {position}: {before:02X} -> {code:02X}");
    if !confirmed {
        return Err("nothing written. Add --yes to write.".into());
    }
    write_layer(&mut t, layer, &new.0).map_err(|e| format!("write failed: {e:?}"))?;
    println!("verified");
    Ok(())
}

/// Sends a test picture. The one it replaces cannot be read back first.
fn picture(second: bool, moving: bool, confirmed: bool) -> Result<(), Box<dyn Error>> {
    const WIDTH: usize = 135;
    const HEIGHT: usize = 240;
    let count = if !moving { 1 } else if second { 128 } else { 40 };
    let mut frames = Vec::with_capacity(count * FRAME);
    for frame in 0..count {
        for i in 0..WIDTH * HEIGHT {
            let (x, y) = (i % WIDTH, i / WIDTH);
            let bar = frame * HEIGHT / count;
            let colour: u16 = match (x < 40, x >= WIDTH - 40, y < 40, y >= HEIGHT - 40) {
                _ if moving => if (bar..bar + 10).contains(&y) { 0xFFFF } else { 0 },
                (true, _, true, _) => 0xF800,
                (_, true, true, _) => 0x07E0,
                (true, _, _, true) => 0x001F,
                (_, true, _, true) => 0xFFFF,
                _ => 0,
            };
            frames.extend(colour.to_le_bytes());
        }
    }
    let picture = Picture { slot: second.into(), delays: vec![20; count], frames };
    println!("slot {}, {count} frames, {} chunks", picture.slot, picture.chunks().len());
    if !confirmed {
        return Err("nothing sent. Add --yes to replace the picture.".into());
    }
    let mut t = open()?;
    let (start, mut last, mut slowest) = (Instant::now(), Instant::now(), 0);
    let result = upload(&mut t, &picture, &vendor_app_running, &mut |done, total| {
        if done == 0 {
            println!("started");
        } else {
            slowest = slowest.max(last.elapsed().as_millis());
        }
        if done == total || done % 200 == 0 {
            println!("{done} of {total}");
        }
        last = Instant::now();
    });
    println!("{} ms in all, slowest chunk {slowest} ms", start.elapsed().as_millis());
    result.map_err(|e| format!("picture failed: {e:?}").into())
}

/// Changes lighting or settings the way the app does: backup, write, read back.
fn save(edits: Vec<KeyEdit>, confirmed: bool) -> Result<(), Box<dyn Error>> {
    println!("{edits:?}");
    if !confirmed {
        return Err("nothing written. Add --yes to write.".into());
    }
    apply(&mut open()?, Path::new("hardware"), &edits, &vendor_app_running, &mut |_, _| {})?;
    println!("verified");
    Ok(())
}

/// Writes back the key layers that differ. The current ones are saved first.
fn restore(file: &Path) -> Result<(), Box<dyn Error>> {
    let saved = backup::load(file)?;
    if saved.revision != EXPECTED.revision {
        return Err("the backup is from other firmware".into());
    }
    let mut t = open()?;
    println!("saved {}", backup::save(Path::new(BACKUPS), &capture(&mut t)?)?.display());
    for (i, layer) in saved.layers.iter().enumerate() {
        let current = read_layer(&mut t, i as u8).map_err(|e| format!("read failed: {e:?}"))?;
        if current.0[..] == layer[..] {
            println!("layer {i}: already the same");
            continue;
        }
        let raw = layer.as_slice().try_into()?;
        write_layer(&mut t, i as u8, raw).map_err(|e| format!("layer {i} failed: {e:?}"))?;
        println!("layer {i}: restored and verified");
    }
    Ok(())
}
