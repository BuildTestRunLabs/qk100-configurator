//! Saving key edits to the keyboard: back up, write, verify, and remember an unfinished save.

use std::fmt;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::backup;
use crate::device::{WriteError, write_layer};
use crate::keymap::Layer;
use crate::transport::{LinkError, Transport};

/// Folder for backups, inside the app data folder.
pub const BACKUPS: &str = "backups";
const UNFINISHED: &str = "unfinished.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEdit {
    pub layer: u8,
    pub position: u8,
    pub code: u8,
}

/// A save that started and did not finish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unfinished {
    /// File name of the backup taken just before.
    pub backup: String,
    pub edits: Vec<KeyEdit>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApplyError {
    BadEdit,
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
/// `stop` is asked before each layer, never during one. `progress` gets layers done and in total.
pub fn apply(
    t: &mut dyn Transport,
    dir: &Path,
    edits: &[KeyEdit],
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<[Vec<u8>; 4], ApplyError> {
    // Position 191 holds the marker, and no key is above it.
    if edits.iter().any(|e| e.layer > 3 || e.position > 190) {
        return Err(ApplyError::BadEdit);
    }
    if stop() {
        return Err(ApplyError::Stopped(None));
    }
    let before = backup::capture(t).map_err(|e| match e {
        LinkError::Disconnected => ApplyError::Unplugged,
        e => ApplyError::Backup(format!("the keyboard could not be read ({e:?})")),
    })?;
    let path = backup::save(&dir.join(BACKUPS), &before).map_err(|e| ApplyError::Backup(e.to_string()))?;
    let record = Unfinished {
        backup: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        edits: edits.to_vec(),
    };

    let mut effective: [Layer; 4] = std::array::from_fn(|i| {
        Layer::from_bytes(&before.layers[i]).expect("capture reads whole layers").effective(i)
    });
    let changed: Vec<usize> = (0..4)
        .filter(|&i| edits.iter().any(|e| e.layer as usize == i && effective[i].0[e.position as usize] != e.code))
        .collect();
    for (done, &i) in changed.iter().enumerate() {
        progress(done, changed.len());
        if stop() {
            return Err(ApplyError::Stopped((done > 0).then_some(i as u8)));
        }
        if done == 0 {
            backup::write_json(&dir.join(UNFINISHED), &record).map_err(|e| ApplyError::Backup(e.to_string()))?;
        }
        let layer = edits
            .iter()
            .filter(|e| e.layer as usize == i)
            .fold(effective[i].clone(), |l, e| l.with_key(i, e.position, e.code));
        write_layer(t, i as u8, &layer.0).map_err(|e| {
            if done == 0 && matches!(e, WriteError::NotStarted(_)) {
                forget_unfinished(dir);
            }
            match e {
                WriteError::NotStarted(LinkError::Disconnected)
                | WriteError::Incomplete(LinkError::Disconnected) => ApplyError::Unplugged,
                WriteError::NotStarted(_) => ApplyError::Refused(i as u8),
                WriteError::Incomplete(_) | WriteError::Mismatch => ApplyError::Damaged(i as u8),
            }
        })?;
        effective[i] = layer;
    }
    progress(changed.len(), changed.len());
    forget_unfinished(dir);
    Ok(effective.map(|l| l.0.to_vec()))
}

pub fn unfinished(dir: &Path) -> Option<Unfinished> {
    serde_json::from_slice(&fs::read(dir.join(UNFINISHED)).ok()?).ok()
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
        assert!(backup::load(&dir.0.join("backups").join(&left.backup)).is_ok());
        sim.fault = None;
        run(&mut sim, &dir, &edits).unwrap();
        assert_eq!(unfinished(&dir.0), None);
        assert_eq!(sim.layers[1][13], 0xB9);
    }

    #[test]
    fn a_layer_already_as_wanted_is_not_written() {
        let dir = Folder::new("same");
        let mut sim = SimTransport::new();
        run(&mut sim, &dir, &[e(1, 13, 0x45)]).unwrap();
        assert_eq!(writes(&sim), 0);
    }
}
