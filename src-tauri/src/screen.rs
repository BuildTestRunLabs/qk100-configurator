//! Pictures for the keyboard's screen: checking and packing them.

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
