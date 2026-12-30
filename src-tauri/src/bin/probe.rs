//! Command-line hardware checks.

use std::error::Error;

use qk100_configurator_lib::device::read_section;
use qk100_configurator_lib::protocol::{DeviceInfo, Section, parse_device_info};
use qk100_configurator_lib::transport::{HidTransport, vendor_app_running};

const EXPECTED: DeviceInfo = DeviceInfo { vid: 0x05AC, pid: 0x024F, revision: 0x0127 };

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if vendor_app_running() {
        return Err("QK Config is running. Close it first.".into());
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["read"] => read(&mut open()?),
        _ => Err("usage: probe read".into()),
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
