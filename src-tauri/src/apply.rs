//! Saving key edits to the keyboard: back up, write, verify, and remember an unfinished save.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::backup;
use crate::device::{WriteError, write_layer};
use crate::keymap::Layer;
use crate::transport::{LinkError, Transport};
use crate::worker::SUPPORTED_REVISION;

/// Folder for backups, inside the app data folder.
pub const BACKUPS: &str = "backups";
const UNFINISHED: &str = "unfinished.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEdit {
    pub layer: u8,
    pub position: u8,
    pub code: u8,
}

/// A save that started and did not finish. A layer stays here until it is verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unfinished {
    /// Codes in effect before the save, because the keyboard may have lost them.
    pub before: BTreeMap<u8, Vec<u8>>,
    /// The changes wanted on those layers.
    pub edits: Vec<KeyEdit>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApplyError {
    BadEdit,
    Unsupported,
    Backup(String),
    /// QK Config opened before this layer. None: before anything was written.
    Stopped(Option<u8>),
    Refused(u8),
    Unplugged,
    Damaged(u8),
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ApplyError::BadEdit => write!(f, "One of the changes is not valid. Nothing was changed."),
            ApplyError::Unsupported => write!(f, "This keyboard's firmware is not supported for changes."),
            ApplyError::Backup(e) => write!(f, "Could not save a backup, so nothing was changed: {e}"),
            ApplyError::Stopped(None) => write!(f, "Close QK Config, then apply again. Nothing was changed."),
            ApplyError::Stopped(Some(n)) => {
                write!(f, "QK Config was opened, so saving stopped before layer {n}. Close it, then apply again.")
            }
            ApplyError::Refused(n) => write!(f, "The keyboard did not accept the change to layer {n}. Apply again."),
            ApplyError::Unplugged => write!(f, "The keyboard was unplugged while saving. Plug it in, then apply again."),
            ApplyError::Damaged(n) => {
                write!(f, "Layer {n} was not saved correctly. Apply again, or restore a backup.")
            }
        }
    }
}

/// Saves the edits and returns the codes now in effect on every layer.
/// The edits go on top of what `read_layers` shows, so a layer damaged by an earlier save is
/// repaired as well. `stop` is asked before each layer, never during one. `progress` gets
/// layers done and in total.
pub fn apply(
    t: &mut dyn Transport,
    dir: &Path,
    edits: &[KeyEdit],
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<[Layer; 4], ApplyError> {
    if !edits.iter().all(valid) {
        return Err(ApplyError::BadEdit);
    }
    if stop() {
        return Err(ApplyError::Stopped(None));
    }
    let now = backup::capture(t).map_err(|e| match e {
        LinkError::Disconnected => ApplyError::Unplugged,
        e => ApplyError::Backup(format!("the keyboard could not be read ({e:?})")),
    })?;
    if now.revision != SUPPORTED_REVISION {
        return Err(ApplyError::Unsupported);
    }
    backup::save(&dir.join(BACKUPS), &now).map_err(|e| ApplyError::Backup(e.to_string()))?;

    let earlier = unfinished(dir).is_some();
    let base = read_layers(dir, &now.layers).expect("capture reads whole layers");
    let wanted: [Layer; 4] = std::array::from_fn(|i| {
        edits
            .iter()
            .filter(|e| e.layer as usize == i && base[i].0[e.position as usize] != e.code)
            .fold(base[i].clone(), |l, e| l.with_key(i, e.position, e.code))
    });
    let changed: Vec<usize> = (0..4)
        .filter(|&i| Layer::from_bytes(&now.layers[i]).is_none_or(|l| l.effective(i) != wanted[i]))
        .collect();
    let mut record = Unfinished {
        before: changed.iter().map(|&i| (i as u8, base[i].0.to_vec())).collect(),
        edits: edits.iter().filter(|e| changed.contains(&(e.layer as usize))).copied().collect(),
    };
    for (done, &i) in changed.iter().enumerate() {
        progress(done, changed.len());
        if stop() {
            return Err(ApplyError::Stopped((done > 0).then_some(i as u8)));
        }
        if done == 0 {
            backup::write_json(&dir.join(UNFINISHED), &record).map_err(|e| ApplyError::Backup(e.to_string()))?;
        }
        write_layer(t, i as u8, &wanted[i].0).map_err(|e| {
            if done == 0 && !earlier && matches!(e, WriteError::NotStarted(_)) {
                forget_unfinished(dir);
            }
            match e {
                WriteError::NotStarted(LinkError::Disconnected)
                | WriteError::Incomplete(LinkError::Disconnected) => ApplyError::Unplugged,
                WriteError::NotStarted(_) => ApplyError::Refused(i as u8),
                WriteError::Incomplete(_) | WriteError::Mismatch => ApplyError::Damaged(i as u8),
            }
        })?;
        record.before.remove(&(i as u8));
        record.edits.retain(|e| e.layer as usize != i);
        // If this fails, the old record only offers changes that are already saved.
        let _ = backup::write_json(&dir.join(UNFINISHED), &record);
    }
    progress(changed.len(), changed.len());
    forget_unfinished(dir);
    Ok(wanted)
}

/// The layers in effect. One that an unfinished save may have damaged shows its keys from before.
pub fn read_layers(dir: &Path, raw: &[Vec<u8>; 4]) -> Option<[Layer; 4]> {
    let record = unfinished(dir);
    let mut layers = Vec::new();
    for (i, bytes) in raw.iter().enumerate() {
        let before = record.as_ref().and_then(|r| r.before.get(&(i as u8)));
        layers.push(match before {
            Some(codes) => Layer::from_bytes(codes)?,
            None => Layer::from_bytes(bytes)?.effective(i),
        });
    }
    layers.try_into().ok()
}

/// Position 191 holds the marker, and no key is above it.
fn valid(e: &KeyEdit) -> bool {
    e.layer <= 3 && e.position <= 190
}

pub fn unfinished(dir: &Path) -> Option<Unfinished> {
    let record: Unfinished = serde_json::from_slice(&fs::read(dir.join(UNFINISHED)).ok()?).ok()?;
    let whole = record.before.iter().all(|(&i, codes)| i <= 3 && codes.len() == 192);
    (whole && record.edits.iter().all(valid) && !record.before.is_empty()).then_some(record)
}

pub fn forget_unfinished(dir: &Path) {
    // Usually there is no such file.
    let _ = fs::remove_file(dir.join(UNFINISHED));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;

    use super::*;
    use crate::keymap::factory;
    use crate::sim::{Fault, SimTransport};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("qk100-apply-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Folder(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn e(layer: u8, position: u8, code: u8) -> KeyEdit {
        KeyEdit { layer, position, code }
    }

    fn run(sim: &mut SimTransport, dir: &Folder, edits: &[KeyEdit]) -> Result<(), ApplyError> {
        apply(sim, &dir.0, edits, &|| false, &mut |_, _| {}).map(drop)
    }

    fn writes(sim: &SimTransport) -> usize {
        sim.sent.iter().filter(|p| p[..2] == [0x04, 0x11]).count()
    }

    #[test]
    fn changes_only_the_edited_positions() {
        let dir = Folder::new("positions");
        let mut sim = SimTransport::new();
        run(&mut sim, &dir, &[e(1, 12, 0xBA), e(1, 13, 0xB9)]).unwrap();
        let expected = Layer([0; 192]).with_key(1, 12, 0xBA).with_key(1, 13, 0xB9);
        assert_eq!(sim.layers[1], expected.0);
        assert_eq!([sim.layers[0], sim.layers[2], sim.layers[3]], [[0; 192]; 3]);
        assert_eq!(writes(&sim), 1);
    }

    #[test]
    fn edits_build_on_what_the_keyboard_holds_now() {
        let dir = Folder::new("current");
        let mut sim = SimTransport::new();
        sim.layers[1] = Layer([0; 192]).with_key(1, 20, 0x05).0;
        run(&mut sim, &dir, &[e(1, 13, 0xB9)]).unwrap();
        assert_eq!((sim.layers[1][20], sim.layers[1][13]), (0x05, 0xB9));
    }

    #[test]
    fn saves_a_backup_before_the_first_write() {
        let dir = Folder::new("backup");
        let mut sim = SimTransport::new();
        sim.layers[2] = factory(2).with_key(2, 5, 9).0;
        let before = sim.layers;
        run(&mut sim, &dir, &[e(1, 13, 0xB9)]).unwrap();
        let files: Vec<_> = fs::read_dir(dir.0.join("backups")).unwrap().collect();
        assert_eq!(files.len(), 1);
        let saved = backup::load(&files[0].as_ref().unwrap().path()).unwrap();
        assert_eq!(saved.layers, before.map(|l| l.to_vec()));
    }

    #[test]
    fn writes_nothing_if_the_backup_cannot_be_saved() {
        let dir = Folder::new("blocked");
        fs::write(&dir.0, "a file where the folder should be").unwrap();
        let mut sim = SimTransport::new();
        let result = run(&mut sim, &dir, &[e(1, 13, 0xB9)]);
        fs::remove_file(&dir.0).unwrap();
        assert!(matches!(result, Err(ApplyError::Backup(_))), "{result:?}");
        assert_eq!(writes(&sim), 0);
    }

    #[test]
    fn refuses_bad_edits() {
        let dir = Folder::new("bad");
        let mut sim = SimTransport::new();
        for bad in [e(4, 1, 4), e(0, 191, 4), e(0, 255, 4)] {
            assert_eq!(run(&mut sim, &dir, &[bad]), Err(ApplyError::BadEdit));
        }
        assert!(sim.sent.is_empty());
    }

    #[test]
    fn stops_between_layers_when_qk_config_opens() {
        let dir = Folder::new("stop");
        let mut sim = SimTransport::new();
        let started = Cell::new(false);
        let result = apply(
            &mut sim,
            &dir.0,
            &[e(0, 5, 9), e(1, 5, 9)],
            &|| started.get(),
            &mut |done, _| started.set(done > 0),
        )
        .map(drop);
        assert_eq!(result, Err(ApplyError::Stopped(Some(1))));
        assert_eq!((sim.layers[0][5], sim.layers[1]), (9, [0; 192]));
    }

    #[test]
    fn does_not_start_while_qk_config_runs() {
        let dir = Folder::new("busy");
        let mut sim = SimTransport::new();
        let result = apply(&mut sim, &dir.0, &[e(0, 5, 9)], &|| true, &mut |_, _| {}).map(drop);
        assert_eq!(result, Err(ApplyError::Stopped(None)));
        assert!(sim.sent.is_empty());
    }

    #[test]
    fn an_unfinished_save_is_remembered() {
        let dir = Folder::new("unfinished");
        let mut sim = SimTransport::new();
        let edits = [e(1, 13, 0xB9)];
        // Count the packets of a whole save, then unplug during the layer's data.
        run(&mut sim, &dir, &edits).unwrap();
        let request = sim.sent.iter().position(|p| p[..2] == [0x04, 0x11]).unwrap() as u32;
        let mut sim = SimTransport::new();
        sim.fault = Some(Fault::DisconnectAfter(request + 2));
        assert_eq!(run(&mut sim, &dir, &edits), Err(ApplyError::Unplugged));
        let left = unfinished(&dir.0).unwrap();
        assert_eq!(left.edits, edits);
        sim.fault = None;
        run(&mut sim, &dir, &edits).unwrap();
        assert_eq!(unfinished(&dir.0), None);
        assert_eq!(sim.layers[1][13], 0xB9);
    }

    /// A keyboard with two keys on layer 1 changed earlier, and a save of a third cut off after the erase.
    fn interrupted(dir: &Folder) -> SimTransport {
        let mut sim = SimTransport::new();
        sim.layers[1] = Layer([0; 192]).with_key(1, 20, 0x05).with_key(1, 21, 0x06).0;
        cut_off(&mut sim, dir, &[e(1, 13, 0xB9)]);
        assert_ne!(sim.layers[1][191], 0xA5, "the layer should be damaged");
        sim
    }

    /// Unplugs just after the first data packet of the next save.
    fn cut_off(sim: &mut SimTransport, dir: &Folder, edits: &[KeyEdit]) {
        let mut trial = SimTransport::new();
        crate::backup::capture(&mut trial).unwrap();
        sim.sent.clear();
        // The capture, then lead-in, request and one data packet.
        sim.fault = Some(Fault::DisconnectAfter(trial.sent.len() as u32 + 3));
        assert_eq!(run(sim, dir, edits), Err(ApplyError::Unplugged));
        sim.fault = None;
    }

    fn keys(sim: &SimTransport) -> [u8; 3] {
        [13, 20, 21].map(|p| sim.layers[1][p])
    }

    #[test]
    fn applying_again_after_an_interruption_keeps_the_other_keys() {
        let dir = Folder::new("again");
        let mut sim = interrupted(&dir);
        run(&mut sim, &dir, &[e(1, 13, 0xB9)]).unwrap();
        assert_eq!(keys(&sim), [0xB9, 0x05, 0x06]);
        assert_eq!(unfinished(&dir.0), None);
    }

    #[test]
    fn two_interruptions_keep_the_other_keys() {
        let dir = Folder::new("twice");
        let mut sim = interrupted(&dir);
        cut_off(&mut sim, &dir, &[e(1, 13, 0xB9)]);
        run(&mut sim, &dir, &[e(1, 13, 0xBA)]).unwrap();
        assert_eq!(keys(&sim), [0xBA, 0x05, 0x06]);
    }

    #[test]
    fn a_refused_retry_does_not_forget_the_damaged_layer() {
        let dir = Folder::new("refused");
        let mut sim = interrupted(&dir);
        sim.fault = Some(Fault::RefuseWrites);
        assert_eq!(run(&mut sim, &dir, &[e(1, 13, 0xB9)]), Err(ApplyError::Refused(1)));
        sim.fault = None;
        run(&mut sim, &dir, &[e(1, 13, 0xB9)]).unwrap();
        assert_eq!(keys(&sim), [0xB9, 0x05, 0x06]);
    }

    #[test]
    fn saving_another_layer_repairs_the_damaged_one() {
        let dir = Folder::new("repair");
        let mut sim = interrupted(&dir);
        run(&mut sim, &dir, &[e(0, 5, 0x09)]).unwrap();
        assert_eq!((sim.layers[0][5], keys(&sim)), (0x09, [0x45, 0x05, 0x06]));
        assert_eq!(unfinished(&dir.0), None);
    }

    #[test]
    fn applying_nothing_puts_the_keys_from_before_back() {
        let dir = Folder::new("before");
        let mut sim = interrupted(&dir);
        run(&mut sim, &dir, &[]).unwrap();
        assert_eq!(keys(&sim), [0x45, 0x05, 0x06]);
    }

    #[test]
    fn a_finished_layer_is_no_longer_unfinished() {
        let dir = Folder::new("half");
        let mut sim = SimTransport::new();
        let started = Cell::new(false);
        let edits = [e(0, 5, 9), e(1, 5, 9)];
        apply(&mut sim, &dir.0, &edits, &|| started.get(), &mut |done, _| started.set(done > 0)).unwrap_err();
        assert_eq!(unfinished(&dir.0).unwrap().edits, [e(1, 5, 9)]);
    }

    #[test]
    fn other_firmware_is_never_written() {
        let dir = Folder::new("firmware");
        let mut sim = SimTransport::new();
        sim.revision = 0x0126;
        let error = run(&mut sim, &dir, &[e(1, 13, 0xB9)]).unwrap_err().to_string();
        assert_eq!(error, "This keyboard's firmware is not supported for changes.");
        assert_eq!(writes(&sim), 0);
    }

    #[test]
    fn a_layer_already_as_wanted_is_not_written() {
        let dir = Folder::new("same");
        let mut sim = SimTransport::new();
        run(&mut sim, &dir, &[e(1, 13, 0x45)]).unwrap();
        assert_eq!(writes(&sim), 0);
    }
}
