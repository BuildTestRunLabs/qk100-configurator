//! Saved copies of everything the app can read from the keyboard.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::device::{read_layer, read_section};
use crate::protocol::{Section, parse_device_info};
use crate::transport::{LinkError, Transport};

/// Raw bytes as the keyboard returned them, blank layers included.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Backup {
    /// Milliseconds since 1970, UTC.
    pub created: u64,
    pub revision: u16,
    pub layers: [Vec<u8>; 4],
    pub lighting: Vec<u8>,
    pub settings: Vec<u8>,
    pub macros: Vec<u8>,
}

/// The firmware revision and the four key layers.
pub fn read_keys(t: &mut dyn Transport) -> Result<(u16, [Vec<u8>; 4]), LinkError> {
    let info = parse_device_info(&read_section(t, Section::DeviceInfo)?).ok_or(LinkError::Corrupt)?;
    let mut layers: [Vec<u8>; 4] = Default::default();
    for (i, layer) in layers.iter_mut().enumerate() {
        *layer = read_layer(t, i as u8)?.0.to_vec();
    }
    Ok((info.revision, layers))
}

/// Everything the keyboard lets us read.
pub fn capture(t: &mut dyn Transport) -> Result<Backup, LinkError> {
    let (revision, layers) = read_keys(t)?;
    Ok(Backup {
        created: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        revision,
        layers,
        lighting: read_section(t, Section::Lighting)?,
        settings: read_section(t, Section::Settings)?,
        macros: read_section(t, Section::Macros)?,
    })
}

/// Writes a new file and returns its path. Never replaces an earlier backup.
pub fn save(dir: &Path, b: &Backup) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = (0..)
        .map(|n| dir.join(format!("qk100-{}-{n}.json", b.created)))
        .find(|p| !p.exists())
        .expect("some number is free");
    write_json(&path, b)?;
    Ok(path)
}

/// Writes a whole file or leaves the old one.
pub fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let partial = path.with_extension("tmp");
    let mut file = File::create(&partial)?;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&partial, path)
}

pub fn load(path: &Path) -> io::Result<Backup> {
    let b: Backup = serde_json::from_slice(&fs::read(path)?)?;
    let sizes_fit = b.layers.iter().all(|l| l.len() == 192)
        && b.lighting.len() == 64
        && b.settings.len() == 64
        && b.macros.len() == 3072;
    if sizes_fit {
        Ok(b)
    } else {
        Err(io::Error::new(io::ErrorKind::InvalidData, "not a complete QK100 backup"))
    }
}

/// A saved file as offered to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupInfo {
    pub file: String,
    pub created: u64,
    pub bytes: u64,
}

/// Newest first. A missing folder is an empty list.
pub fn list(dir: &Path) -> Vec<BackupInfo> {
    let mut all: Vec<BackupInfo> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let file = entry.file_name().into_string().ok()?;
            let created = file.strip_prefix("qk100-")?.strip_suffix(".json")?.split('-').next()?.parse().ok()?;
            Some(BackupInfo { file, created, bytes: entry.metadata().ok()?.len() })
        })
        .collect();
    all.sort_by(|a, b| (b.created, &b.file).cmp(&(a.created, &a.file)));
    all
}

/// Deletes the oldest backups until `keep` are left, but never the newest one.
pub fn prune(dir: &Path, keep: u16) {
    for old in list(dir).iter().skip(keep.max(1).into()) {
        // One that cannot be deleted now is tried again after the next save.
        let _ = fs::remove_file(dir.join(&old.file));
    }
}

/// Loads a file that `list` offers. Any other name, such as a path, is not found.
pub fn load_named(dir: &Path, file: &str) -> io::Result<Backup> {
    if list(dir).iter().any(|b| b.file == file) {
        load(&dir.join(file))
    } else {
        Err(io::ErrorKind::NotFound.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::SimTransport;

    /// An empty folder under the build output, unique to one test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qk100-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn round_trips_raw_bytes() {
        let mut sim = SimTransport::new();
        sim.layers[1] = std::array::from_fn(|i| i as u8);
        sim.macros[70] = 9;
        let dir = folder("round-trip");
        let saved = load(&save(&dir, &capture(&mut sim).unwrap()).unwrap()).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(saved.layers, sim.layers.map(|l| l.to_vec()));
        assert_eq!(saved.macros, sim.macros);
        assert_eq!(saved.settings, sim.settings);
        assert_eq!(saved.lighting, sim.lighting);
        assert_eq!(saved.revision, 0x0127);
    }

    #[test]
    fn second_save_does_not_replace_first() {
        let mut backup = capture(&mut SimTransport::new()).unwrap();
        let dir = folder("two");
        let first = save(&dir, &backup).unwrap();
        backup.layers[0][5] = 7;
        let second = save(&dir, &backup).unwrap();
        assert_ne!(first, second);
        assert_eq!(load(&first).unwrap().layers[0][5], 0);
        assert_eq!(load(&second).unwrap().layers[0][5], 7);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "no temporary files left");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_newest_first_and_ignores_other_files() {
        let mut backup = capture(&mut SimTransport::new()).unwrap();
        let dir = folder("list");
        assert_eq!(list(&dir), []);
        for created in [1000, 3000, 2000] {
            backup.created = created;
            save(&dir, &backup).unwrap();
        }
        fs::write(dir.join("notes.txt"), "").unwrap();
        fs::write(dir.join("qk100-5-0.tmp"), "").unwrap();
        assert_eq!(list(&dir).iter().map(|b| b.created).collect::<Vec<_>>(), [3000, 2000, 1000]);
        assert_eq!(load_named(&dir, &list(&dir)[0].file).unwrap().created, 3000);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn prune_keeps_the_newest_and_other_files() {
        let mut backup = capture(&mut SimTransport::new()).unwrap();
        let dir = folder("prune");
        prune(&dir, 2);
        for created in [1000, 3000, 2000, 900] {
            backup.created = created;
            save(&dir, &backup).unwrap();
        }
        fs::write(dir.join("notes.txt"), "").unwrap();
        let left = || list(&dir).iter().map(|b| b.created).collect::<Vec<_>>();
        assert!(list(&dir).iter().all(|b| b.bytes > 1000));
        prune(&dir, 9);
        assert_eq!(left().len(), 4);
        prune(&dir, 2);
        assert_eq!(left(), [3000, 2000]);
        prune(&dir, 0);
        assert_eq!(left(), [3000]);
        assert!(dir.join("notes.txt").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn backup_names_cannot_leave_the_folder() {
        let backup = capture(&mut SimTransport::new()).unwrap();
        let dir = folder("names");
        let inner = dir.join("inner");
        let outside = save(&dir, &backup).unwrap();
        save(&inner, &backup).unwrap();
        let name = outside.file_name().unwrap().to_str().unwrap();
        for bad in [format!("../{name}"), format!("..\\{name}"), outside.display().to_string(), String::new()] {
            assert_eq!(load_named(&inner, &bad).unwrap_err().kind(), io::ErrorKind::NotFound, "{bad}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_wrong_lengths() {
        let mut backup = capture(&mut SimTransport::new()).unwrap();
        backup.layers[2].pop();
        let dir = folder("short");
        let path = save(&dir, &backup).unwrap();
        assert_eq!(load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        fs::remove_dir_all(dir).unwrap();
    }
}
