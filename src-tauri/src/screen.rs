//! Pictures for the keyboard's screen: checking, packing, and the copies kept on this PC.

use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{fs, io};

use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

use crate::apply::BACKUPS;
use crate::transport::wide;

/// One frame: 135 x 240 pixels of two bytes.
pub const FRAME: usize = 64_800;
/// The keyboard takes and erases this much at a time.
pub const CHUNK: usize = 4096;
const HEADER: usize = 256;
/// Most frames each slot holds. More would run into the next slot.
const LIMITS: [usize; 4] = [40, 128, 128, 128];
const ORIGINALS: [&str; 2] = ["Original 1.gif", "Original 2.gif"];
/// The page opens no larger file.
const MOST_BYTES: usize = 50 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub slot: u8,
    /// One per frame, in units of 2 ms.
    pub delays: Vec<u8>,
    pub frames: Vec<u8>,
}

impl Picture {
    /// `raw` is the slot, the number of frames, their delays, then the frames.
    /// No frames clear a slot. The keyboard has a page for that in slots 2 and 3 only.
    /// None if the slot cannot hold it or a delay is not played as given.
    pub fn parse(raw: &[u8]) -> Option<Picture> {
        let (&[slot, count], rest) = raw.split_first_chunk()?;
        let count = usize::from(count);
        let (delays, frames) = rest.split_at_checked(count)?;
        let valid = (usize::from(slot < 2)..=*LIMITS.get(usize::from(slot))?).contains(&count)
            && frames.len() == count * FRAME
            // The keyboard plays anything under 32 ms at 50 ms.
            && delays.iter().all(|d| (16..=250).contains(d));
        valid.then(|| Picture { slot, delays: delays.to_vec(), frames: frames.to_vec() })
    }

    /// The data as the keyboard stores it: header, frames, and `FF` up to a whole chunk.
    pub fn chunks(&self) -> Vec<[u8; CHUNK]> {
        let mut data = Vec::new();
        // Without a number of frames the header stays erased, which marks an empty slot.
        if !self.delays.is_empty() {
            data.push(self.delays.len() as u8);
            data.extend(&self.delays);
        }
        data.resize(HEADER, 0xFF);
        data.extend(&self.frames);
        data.resize(data.len().next_multiple_of(CHUNK), 0xFF);
        data.as_chunks().0.to_vec()
    }
}

/// Where all pictures are kept, inside the backup folder. `dir` is the app data folder.
pub fn folder(dir: &Path) -> PathBuf {
    dir.join(BACKUPS).join("pictures")
}

fn file(dir: &Path, slot: u8, extension: &str) -> PathBuf {
    dir.join(format!("screen-{slot}.{extension}"))
}

/// Saves a picture before it is sent. `raw` is as for `Picture::parse`.
pub fn keep(dir: &Path, raw: &[u8]) -> io::Result<()> {
    write(&file(dir, raw[0], "part"), raw)
}

/// Writes a whole file or leaves the old one.
fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("a file in a folder"))?;
    let partial = path.with_extension("tmp");
    fs::write(&partial, data)?;
    fs::rename(&partial, path)
}

/// Notes that the picture saved last is whole on the keyboard.
pub fn sent(dir: &Path, slot: u8) -> io::Result<()> {
    fs::rename(file(dir, slot, "part"), file(dir, slot, "bin"))
}

/// Forgets a saved picture that never reached the keyboard.
pub fn forget(dir: &Path, slot: u8) {
    let _ = fs::remove_file(file(dir, slot, "part"));
}

/// Whether the keyboard may hold only part of a picture.
pub fn incomplete(dir: &Path, slot: u8) -> bool {
    file(dir, slot, "part").exists()
}

/// The picture last sent from this PC, and whether all of it arrived.
pub fn kept(dir: &Path, slot: u8) -> Option<(Vec<u8>, bool)> {
    [("part", false), ("bin", true)].into_iter().find_map(|(extension, whole)| {
        let raw = fs::read(file(dir, slot, extension)).ok()?;
        (Picture::parse(&raw)?.slot == slot).then_some((raw, whole))
    })
}

/// Adds a picture file to the library and returns its name there. The same file is not saved twice.
pub fn save(dir: &Path, name: &str, data: &[u8]) -> io::Result<String> {
    let extension = match data {
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, ..] => "jpg",
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    if stem.is_empty() || stem.contains(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c)) || data.len() > MOST_BYTES {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // The originals have their own names.
    let mut number = if ORIGINALS.iter().any(|o| o.eq_ignore_ascii_case(&format!("{stem}.{extension}"))) { 2 } else { 1 };
    loop {
        let name = if number == 1 { format!("{stem}.{extension}") } else { format!("{stem} ({number}).{extension}") };
        let path = dir.join(&name);
        match fs::read(&path) {
            Ok(there) if there == data => return Ok(name),
            Ok(_) => number += 1,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return write(&path, data).map(|()| name),
            Err(e) => return Err(e),
        }
    }
}

/// The picture files in the library, newest first, without the originals.
pub fn saved(dir: &Path) -> Vec<String> {
    let mut all: Vec<(SystemTime, String)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let (_, extension) = name.rsplit_once('.')?;
            let data = entry.metadata().ok()?;
            let picture = data.is_file() && ["gif", "png", "jpg", "jpeg"].contains(&extension.to_ascii_lowercase().as_str())
                && !ORIGINALS.contains(&name.as_str());
            picture.then_some((data.modified().ok()?, name))
        })
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().map(|(_, name)| name).collect()
}

/// Reads a file that `saved` offers. Any other name, such as a path, is not found.
pub fn open(dir: &Path, name: &str) -> io::Result<Vec<u8>> {
    if saved(dir).iter().any(|n| n == name) { fs::read(dir.join(name)) } else { Err(io::ErrorKind::NotFound.into()) }
}

/// One of the two pictures the keyboard comes with. They are not ours to share, so they are copied
/// into the library from QK Config, if that is installed.
pub fn original(dir: &Path, number: u8) -> Option<PathBuf> {
    copied(dir, number, vendor(number))
}

fn copied(dir: &Path, number: u8, source: Option<PathBuf>) -> Option<PathBuf> {
    let copy = dir.join(ORIGINALS.get(usize::from(number))?);
    if !copy.is_file() {
        write(&copy, &fs::read(source?).ok()?).ok()?;
    }
    Some(copy)
}

/// Where QK Config has one of the two.
fn vendor(number: u8) -> Option<PathBuf> {
    let key = wide(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{B6558795-902E-4277-8FC7-420BDABAF5D8}_is1");
    let name = wide("InstallLocation");
    let mut text = [0u16; 512];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the strings are NUL-terminated, and `size` is the length of `text` in bytes.
    let result = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut size)
    };
    let end = text.iter().position(|&c| c == 0)?;
    let path = Path::new(&String::from_utf16(&text[..end]).ok()?).join(format!(r"led\qk100\{number}.gif"));
    (result == 0 && path.is_file()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(slot: u8, frames: usize) -> Vec<u8> {
        let mut raw = vec![slot, frames as u8];
        raw.extend(vec![20; frames]);
        raw.extend(vec![7; frames * FRAME]);
        raw
    }

    #[test]
    fn only_pictures_that_fit_their_slot_are_accepted() {
        for (slot, frames, fits) in
            [(0, 1, true), (0, 40, true), (0, 41, false), (1, 128, true), (1, 129, false), (2, 128, true), (3, 128, true), (3, 129, false), (4, 1, false), (0, 0, false)]
        {
            assert_eq!(Picture::parse(&picture(slot, frames)).is_some(), fits, "{slot} {frames}");
        }
        let whole = picture(1, 2);
        assert!(Picture::parse(&whole[..whole.len() - 1]).is_none());
        assert!(Picture::parse(&[]).is_none());
        for (slot, fits) in [(0, false), (1, false), (2, true), (3, true), (4, false)] {
            assert_eq!(Picture::parse(&[slot, 0]).is_some(), fits, "{slot} cleared");
        }
        assert_eq!(Picture::parse(&[2, 0]).unwrap().chunks(), [[0xFF; CHUNK]]);
        assert!(Picture::parse(&[1, 9]).is_none());
        for (delay, valid) in [(15, false), (16, true), (250, true), (251, false)] {
            let mut raw = picture(1, 1);
            raw[2] = delay;
            assert_eq!(Picture::parse(&raw).is_some(), valid, "{delay}");
        }
    }

    #[test]
    fn a_kept_picture_counts_as_whole_only_once_sent() {
        let dir = std::env::temp_dir().join(format!("qk100-screen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (old, new) = (picture(1, 1), picture(1, 2));
        assert_eq!(kept(&dir, 1), None);
        keep(&dir, &old).unwrap();
        assert_eq!(kept(&dir, 1), Some((old.clone(), false)));
        sent(&dir, 1).unwrap();
        assert_eq!(kept(&dir, 1), Some((old.clone(), true)));
        assert_eq!(kept(&dir, 0), None);
        // An interrupted picture goes before the older whole one.
        keep(&dir, &new).unwrap();
        assert_eq!(kept(&dir, 1), Some((new, false)));
        forget(&dir, 1);
        assert_eq!(kept(&dir, 1), Some((old, true)));
        std::fs::write(dir.join("screen-1.bin"), "damaged").unwrap();
        assert_eq!(kept(&dir, 1), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn files_are_saved_once_and_listed_newest_first() {
        let dir = std::env::temp_dir().join(format!("qk100-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(saved(&dir).is_empty());
        save(&dir, "sun.gif", b"GIF89a one").unwrap();
        save(&dir, "sun.gif", b"GIF89a one").unwrap();
        assert_eq!(saved(&dir), ["sun.gif"]);
        // Another picture with the same name does not replace the first.
        save(&dir, "sun.gif", b"GIF89a two").unwrap();
        assert_eq!(save(&dir, "sun.gif", b"GIF89a two").unwrap(), "sun (2).gif");
        // Not taken for the picture the keyboard came with.
        let own = save(&dir, "original 1.gif", b"GIF89a own").unwrap();
        assert_eq!(own, "original 1 (2).gif");
        fs::remove_file(dir.join(own)).unwrap();
        let mut names = saved(&dir);
        names.sort();
        assert_eq!(names, ["sun (2).gif", "sun.gif"]);
        assert_eq!(open(&dir, "sun (2).gif").unwrap(), b"GIF89a two");
        // The type comes from the content.
        save(&dir, "holiday.jfif", &[0xFF, 0xD8, 1]).unwrap();
        assert!(saved(&dir).contains(&"holiday.jpg".into()));
        let old = std::fs::File::options().write(true).open(dir.join("holiday.jpg")).unwrap();
        old.set_modified(std::time::UNIX_EPOCH).unwrap();
        assert_eq!(saved(&dir)[2], "holiday.jpg");
        // The app's own copies and other files are not offered.
        keep(&dir, &picture(1, 1)).unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert_eq!(saved(&dir).len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_original_is_copied_once_and_outlives_qk_config() {
        let dir = std::env::temp_dir().join(format!("qk100-original-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(copied(&dir, 0, None), None);
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.bin");
        std::fs::write(&source, b"GIF89a").unwrap();
        let copy = copied(&dir, 0, Some(source.clone())).unwrap();
        assert_eq!(copy, dir.join("Original 1.gif"));
        std::fs::remove_file(source).unwrap();
        assert_eq!(std::fs::read(copied(&dir, 0, None).unwrap()).unwrap(), b"GIF89a");
        // It has its own place in the library.
        assert!(saved(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_pictures_with_plain_names_are_saved_or_opened() {
        let dir = std::env::temp_dir().join(format!("qk100-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for name in [r"..\sun.gif", "../sun.gif", r"C:\sun.gif", "C:sun.gif", "sun.gif:x.gif", "", ".gif", "a\0.gif"] {
            assert!(save(&dir, name, b"GIF89a").is_err(), "{name:?}");
            assert!(open(&dir, name).is_err(), "{name:?}");
        }
        assert!(save(&dir, "sun.gif", b"text").is_err());
        assert!(saved(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap_or_default();
    }

    #[test]
    fn a_copy_that_could_not_be_written_whole_leaves_the_state_alone() {
        let dir = std::env::temp_dir().join(format!("qk100-partial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        keep(&dir, &picture(1, 1)).unwrap();
        sent(&dir, 1).unwrap();
        // As a full disk or a closed app leaves it.
        std::fs::create_dir(dir.join("screen-1.tmp")).unwrap();
        assert!(keep(&dir, &picture(1, 2)).is_err());
        assert!(!incomplete(&dir, 1));
        assert_eq!(kept(&dir, 1), Some((picture(1, 1), true)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_header_comes_first_and_the_end_is_padded() {
        let chunks = Picture::parse(&picture(1, 2)).unwrap().chunks();
        assert_eq!(chunks.len(), 32);
        assert_eq!(chunks[0][..4], [2, 20, 20, 0xFF]);
        assert_eq!((chunks[0][255], chunks[0][256]), (0xFF, 7));
        assert_eq!((chunks[31][2879], chunks[31][2880]), (7, 0xFF));
        assert_eq!(Picture::parse(&picture(0, 40)).unwrap().chunks().len(), 633);
        assert_eq!(Picture::parse(&picture(1, 128)).unwrap().chunks().len(), 2026);
    }
}
