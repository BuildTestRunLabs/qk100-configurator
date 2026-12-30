//! Saving edits to the keyboard: back up, write, verify, and remember an unfinished save.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::backup;
use crate::device::{WriteError, write_section};
use crate::keymap::Layer;
use crate::lights;
use crate::protocol::Section;
use crate::transport::{LinkError, Transport};
use crate::worker::SUPPORTED_REVISION;

/// Folder for backups, inside the app data folder.
pub const BACKUPS: &str = "backups";
const UNFINISHED: &str = "unfinished.json";

/// Edits and saves count the lighting and the settings as two more layers.
pub const LIGHTING: u8 = 4;
pub const SETTINGS: u8 = 5;

fn section(layer: u8) -> Section {
    match layer {
        LIGHTING => Section::Lighting,
        SETTINGS => Section::Settings,
        n => Section::Keymap(n),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEdit {
    /// 0 to 3, `LIGHTING` or `SETTINGS`.
    pub layer: u8,
    /// Key position, or byte in the lighting or settings.
    pub position: u8,
    pub code: u8,
}

/// A save that started and did not finish. A layer stays here until it is verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unfinished {
    /// Bytes in effect before the save, for the layers the keyboard may have lost.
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

fn name(layer: u8) -> String {
    match layer {
        LIGHTING => "the lighting".into(),
        SETTINGS => "the settings".into(),
        n => format!("layer {n}"),
    }
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ApplyError::BadEdit => write!(f, "One of the changes is not valid. Nothing was changed."),
            ApplyError::Unsupported => write!(f, "This keyboard's firmware is not supported for changes."),
            ApplyError::Backup(e) => write!(f, "Could not save a backup, so nothing was changed: {e}"),
            ApplyError::Stopped(None) => write!(f, "Close QK Config, then apply again. Nothing was changed."),
            ApplyError::Stopped(Some(n)) => {
                write!(f, "QK Config was opened, so saving stopped before {}. Close it, then apply again.", name(*n))
            }
            ApplyError::Refused(n) => write!(f, "The keyboard did not accept the change to {}. Apply again.", name(*n)),
            ApplyError::Unplugged => write!(f, "The keyboard was unplugged while saving. Plug it in, then apply again."),
            ApplyError::Damaged(n) => {
                let what = match *n {
                    LIGHTING => "The lighting was".into(),
                    SETTINGS => "The settings were".into(),
                    n => format!("Layer {n} was"),
                };
                write!(f, "{what} not saved correctly. Apply again, or restore a backup.")
            }
        }
    }
}

impl std::error::Error for ApplyError {}

/// Saves the edits and returns the bytes now in effect: four layers, lighting, settings.
/// The edits go on top of what `in_effect` shows, so a layer damaged by an earlier save is
/// repaired as well. `stop` is asked before each layer, never during one. `progress` gets
/// layers done and in total.
pub fn apply(
    t: &mut dyn Transport,
    dir: &Path,
    edits: &[KeyEdit],
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<[Vec<u8>; 6], ApplyError> {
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

    let [a, b, c, d] = now.layers;
    let stored = [a, b, c, d, now.lighting, now.settings];
    let earlier = unfinished(dir);
    let damaged = |i: usize| earlier.as_ref().is_some_and(|r| r.before.contains_key(&(i as u8)));
    let base: [Vec<u8>; 6] =
        std::array::from_fn(|i| in_effect(dir, i as u8, &stored[i]).expect("capture reads whole sections"));
    let wanted: [Vec<u8>; 6] = std::array::from_fn(|i| {
        edits.iter().filter(|e| e.layer as usize == i && base[i][e.position as usize] != e.code).fold(
            base[i].clone(),
            |mut bytes, e| match section(e.layer) {
                Section::Keymap(_) => {
                    let layer = Layer::from_bytes(&bytes).expect("a layer stays whole");
                    layer.with_key(i, e.position, e.code).0.to_vec()
                }
                _ => {
                    bytes[e.position as usize] = e.code;
                    bytes
                }
            },
        )
    });
    // The keyboard replaces a damaged layer with the factory one, but not damaged lighting or settings.
    // The keyboard's own keys change the lights without changing what is stored, so lighting that was
    // asked for is written even if it is the same.
    let again = |i: usize| i == LIGHTING as usize && edits.iter().any(|e| e.layer == LIGHTING);
    let changed: Vec<usize> = (0..6)
        .filter(|&i| effective(i as u8, &stored[i]).as_ref() != Some(&wanted[i]) || (i > 3 && damaged(i)) || again(i))
        .collect();
    let mut record = Unfinished {
        before: changed.iter().map(|&i| (i as u8, base[i].clone())).collect(),
        edits: edits.iter().filter(|e| changed.contains(&(e.layer as usize))).copied().collect(),
    };
    // The save ends early: what it did not reach is as the keyboard has it, and another program may change it.
    let keep_damaged = |cut_off: Option<u8>, record: &mut Unfinished| {
        record.before.retain(|&n, _| damaged(n as usize) || cut_off == Some(n));
        // If this fails, the old record still covers the damaged layers.
        let _ = backup::write_json(&dir.join(UNFINISHED), record);
    };
    for (done, &i) in changed.iter().enumerate() {
        progress(done, changed.len());
        if stop() {
            if done > 0 {
                keep_damaged(None, &mut record);
            }
            return Err(ApplyError::Stopped((done > 0).then_some(i as u8)));
        }
        if done == 0 {
            backup::write_json(&dir.join(UNFINISHED), &record).map_err(|e| ApplyError::Backup(e.to_string()))?;
        }
        write_section(t, section(i as u8), &wanted[i]).map_err(|e| {
            let started = !matches!(e, WriteError::NotStarted(_));
            if done == 0 && earlier.is_none() && !started {
                forget_unfinished(dir);
            } else {
                keep_damaged(started.then_some(i as u8), &mut record);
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

/// The stored bytes as the keyboard uses them. None if the length is wrong.
pub fn effective(layer: u8, raw: &[u8]) -> Option<Vec<u8>> {
    match section(layer) {
        Section::Keymap(n) => Some(Layer::from_bytes(raw)?.effective(n as usize).0.to_vec()),
        s => (raw.len() == 64).then(|| lights::in_effect(s, raw)),
    }
}

/// The bytes in effect. What an unfinished save may have damaged shows its bytes from before.
pub fn in_effect(dir: &Path, layer: u8, raw: &[u8]) -> Option<Vec<u8>> {
    match unfinished(dir).and_then(|mut r| r.before.remove(&layer)) {
        Some(bytes) => Some(bytes),
        None => effective(layer, raw),
    }
}

/// Position 191 of a layer holds the marker, and no key is above it.
fn valid(e: &KeyEdit) -> bool {
    match e.layer {
        0..=3 => e.position <= 190,
        LIGHTING | SETTINGS => lights::allowed(section(e.layer), e.position, e.code),
        _ => false,
    }
}

pub fn unfinished(dir: &Path) -> Option<Unfinished> {
    let record: Unfinished = serde_json::from_slice(&fs::read(dir.join(UNFINISHED)).ok()?).ok()?;
    let whole = record.before.iter().all(|(&i, bytes)| i <= SETTINGS && bytes.len() == section(i).packets() as usize * 64);
    (whole && record.edits.iter().all(valid) && !(record.before.is_empty() && record.edits.is_empty())).then_some(record)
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
        for bad in [e(6, 1, 4), e(0, 191, 4), e(0, 255, 4), e(LIGHTING, 9, 15), e(LIGHTING, 5, 1), e(SETTINGS, 6, 4)] {
            assert_eq!(run(&mut sim, &dir, &[bad]), Err(ApplyError::BadEdit));
        }
        assert!(sim.sent.is_empty());
    }

    fn write_ops(sim: &SimTransport) -> Vec<u8> {
        sim.sent.iter().filter(|p| p[0] == 4 && matches!(p[1], 0x11 | 0x13 | 0x17)).map(|p| p[1]).collect()
    }

    /// Lighting as read from a real keyboard.
    fn lit() -> [u8; 64] {
        let mut l = [0; 64];
        l[..16].copy_from_slice(&[4, 0xFF, 0, 0, 0, 0, 0, 0, 0, 1, 3, 0, 0, 0, 0xAA, 0x55]);
        l
    }

    #[test]
    fn saves_keys_then_lighting_then_settings() {
        let dir = Folder::new("all");
        let mut sim = SimTransport::new();
        sim.lighting = lit();
        let parts = apply(
            &mut sim,
            &dir.0,
            &[e(SETTINGS, 6, 3), e(LIGHTING, 9, 5), e(1, 13, 0xB9)],
            &|| false,
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(write_ops(&sim), [0x11, 0x13, 0x17]);
        let mut expected = lit();
        expected[9] = 5;
        assert_eq!(sim.lighting, expected);
        // Never written before, so the starting values come with it.
        assert_eq!(sim.settings[6..9], [3, 7, 2]);
        assert_eq!((&parts[4][..], &parts[5][..]), (&sim.lighting[..], &sim.settings[..]));
    }

    #[test]
    fn only_lighting_is_written_again_unchanged() {
        let dir = Folder::new("unchanged");
        let mut sim = SimTransport::new();
        sim.lighting = lit();
        run(&mut sim, &dir, &[e(1, 13, 0xB9), e(SETTINGS, 6, 1)]).unwrap();
        assert_eq!(write_ops(&sim), [0x11]);
        run(&mut sim, &dir, &[e(LIGHTING, 0, 4)]).unwrap();
        assert_eq!((write_ops(&sim), sim.lighting), (vec![0x11, 0x13], lit()));
    }

    #[test]
    fn an_interrupted_lighting_save_is_remembered() {
        for before in [lit(), crate::lights::in_effect(section(LIGHTING), &[0; 64]).try_into().unwrap()] {
            let dir = Folder::new("lights");
            let mut sim = SimTransport::new();
            sim.lighting = before;
            let mut trial = SimTransport::new();
            crate::backup::capture(&mut trial).unwrap();
            // Unplugged once the write request is accepted, which erases the lighting.
            sim.fault = Some(Fault::DisconnectAfter(trial.sent.len() as u32 + 2));
            assert_eq!(run(&mut sim, &dir, &[e(LIGHTING, 9, 5)]), Err(ApplyError::Unplugged));
            assert_eq!(sim.lighting, [0xFF; 64]);
            let left = unfinished(&dir.0).unwrap();
            assert_eq!((&left.before[&LIGHTING][..], &left.edits[..]), (&before[..], &[e(LIGHTING, 9, 5)][..]));
            sim.fault = None;
            run(&mut sim, &dir, &[]).unwrap();
            assert_eq!((sim.lighting, unfinished(&dir.0)), (before, None));
        }
    }

    #[test]
    fn a_record_with_key_layers_only_still_loads() {
        let dir = Folder::new("old");
        fs::create_dir_all(&dir.0).unwrap();
        let codes = vec!["3"; 192].join(",");
        let json = format!(r#"{{"before":{{"1":[{codes}]}},"edits":[{{"layer":1,"position":13,"code":185}}]}}"#);
        fs::write(dir.0.join(UNFINISHED), json).unwrap();
        assert_eq!(unfinished(&dir.0).unwrap().edits, [e(1, 13, 0xB9)]);
    }

    #[test]
    fn failures_name_what_failed() {
        assert_eq!(ApplyError::Damaged(1).to_string(), "Layer 1 was not saved correctly. Apply again, or restore a backup.");
        assert_eq!(ApplyError::Damaged(LIGHTING).to_string(), "The lighting was not saved correctly. Apply again, or restore a backup.");
        assert_eq!(ApplyError::Damaged(SETTINGS).to_string(), "The settings were not saved correctly. Apply again, or restore a backup.");
        assert!(ApplyError::Refused(LIGHTING).to_string().contains("change to the lighting."));
        assert!(ApplyError::Stopped(Some(SETTINGS)).to_string().contains("before the settings."));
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

    /// What another program saves after an interrupted save is what the keyboard holds.
    #[test]
    fn what_a_save_did_not_reach_is_read_from_the_keyboard() {
        let edits = [e(0, 5, 9), e(1, 5, 9), e(LIGHTING, 9, 5)];
        let mut whole = SimTransport::new();
        run(&mut whole, &Folder::new("whole"), &edits).unwrap();
        let request = whole.sent.iter().position(|p| p[..2] == [0x04, 0x11]).unwrap() as u32;
        for unplugged in [false, true] {
            let dir = Folder::new("reach");
            let mut sim = SimTransport::new();
            sim.fault = unplugged.then_some(Fault::DisconnectAfter(request + 2));
            let started = Cell::new(false);
            apply(&mut sim, &dir.0, &edits, &|| started.get(), &mut |done, _| started.set(done > 0)).unwrap_err();
            let left = unfinished(&dir.0).unwrap();
            assert_eq!(left.before.contains_key(&0), unplugged, "only the layer that was cut off is damaged");
            assert_eq!(left.edits, edits[usize::from(!unplugged)..]);
            assert_eq!(in_effect(&dir.0, LIGHTING, &lit()).unwrap(), lit());
            sim.fault = None;
            sim.lighting = lit();
            run(&mut sim, &dir, &[]).unwrap();
            assert_eq!((sim.lighting, unfinished(&dir.0)), (lit(), None));
        }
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
