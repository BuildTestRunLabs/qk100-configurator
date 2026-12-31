//! Pictures for the keyboard's screen: checking, packing, and the copies kept on this PC.

use std::path::{Path, PathBuf};
use std::{fs, io};

/// One frame: 135 x 240 pixels of two bytes.
pub const FRAME: usize = 64_800;
/// The keyboard takes and erases this much at a time.
pub const CHUNK: usize = 4096;
const HEADER: usize = 256;
/// Most frames each slot holds. More would run into the next slot.
const LIMITS: [usize; 2] = [40, 128];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub slot: u8,
    /// One per frame, in units of 2 ms.
    pub delays: Vec<u8>,
    pub frames: Vec<u8>,
}

impl Picture {
    /// `raw` is the slot, the number of frames, their delays, then the frames.
    /// None if the slot cannot hold it or a delay is not played as given.
    pub fn parse(raw: &[u8]) -> Option<Picture> {
        let (&[slot, count], rest) = raw.split_first_chunk()?;
        let count = usize::from(count);
        let (delays, frames) = rest.split_at_checked(count)?;
        let valid = (1..=*LIMITS.get(usize::from(slot))?).contains(&count)
            && frames.len() == count * FRAME
            // The keyboard plays anything under 32 ms at 50 ms.
            && delays.iter().all(|d| (16..=250).contains(d));
        valid.then(|| Picture { slot, delays: delays.to_vec(), frames: frames.to_vec() })
    }

    /// The data as the keyboard stores it: header, frames, and `FF` up to a whole chunk.
    pub fn chunks(&self) -> Vec<[u8; CHUNK]> {
        let mut data = vec![self.delays.len() as u8];
        data.extend(&self.delays);
        data.resize(HEADER, 0xFF);
        data.extend(&self.frames);
        data.resize(data.len().next_multiple_of(CHUNK), 0xFF);
        data.as_chunks().0.to_vec()
    }
}

fn file(dir: &Path, slot: u8, extension: &str) -> PathBuf {
    dir.join(format!("screen-{slot}.{extension}"))
}

/// Saves a picture before it is sent. `raw` is as for `Picture::parse`.
pub fn keep(dir: &Path, raw: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(file(dir, raw[0], "part"), raw)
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
            [(0, 1, true), (0, 40, true), (0, 41, false), (1, 128, true), (1, 129, false), (2, 1, false), (0, 0, false)]
        {
            assert_eq!(Picture::parse(&picture(slot, frames)).is_some(), fits, "{slot} {frames}");
        }
        let whole = picture(1, 2);
        assert!(Picture::parse(&whole[..whole.len() - 1]).is_none());
        assert!(Picture::parse(&[]).is_none());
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
