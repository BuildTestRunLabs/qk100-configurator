//! Allowed and starting values for the lighting and settings sections.

use crate::protocol::Section;

/// Whether the app may write this value. The firmware uses some of them as table indexes
/// without checking them.
pub fn allowed(s: Section, position: u8, value: u8) -> bool {
    match (s, position) {
        (Section::Lighting, 0) => (1..=6).contains(&value),
        (Section::Lighting, 1..=3) => true,
        (Section::Lighting, 8) => value <= 1,
        (Section::Lighting, 9 | 10) => (1..=5).contains(&value),
        (Section::Settings, 6) => value <= 3,
        (Section::Settings, 9 | 10) => value <= 1,
        _ => false,
    }
}

/// Whether the section was ever written.
pub fn written(s: Section, raw: &[u8]) -> bool {
    let mark = if s == Section::Lighting { 14 } else { 62 };
    raw[mark..mark + 2] == [0xAA, 0x55]
}

/// The stored bytes, or starting values if the section was never written. A stored value that is
/// not safe is replaced too, so it is never sent back.
pub fn in_effect(s: Section, raw: &[u8]) -> Vec<u8> {
    let mut start = vec![0; 64];
    let mark = if s == Section::Lighting {
        // Bright in white, middle brightness and speed.
        start[..4].copy_from_slice(&[4, 0xFF, 0xFF, 0xFF]);
        start[9..11].copy_from_slice(&[3, 3]);
        14
    } else {
        // The factory reset values, with 7 as QK Config sends it.
        start[6..9].copy_from_slice(&[1, 7, 2]);
        62
    };
    start[mark..mark + 2].copy_from_slice(&[0xAA, 0x55]);
    if !written(s, raw) {
        return start;
    }
    let mut now = raw.to_vec();
    for (i, value) in now.iter_mut().enumerate() {
        // The app knows this position if it may write the starting value there.
        if allowed(s, i as u8, start[i]) && !allowed(s, i as u8, *value) {
            *value = start[i];
        }
    }
    now
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(s: Section, position: u8) -> Vec<u8> {
        (0..=255).filter(|v| allowed(s, position, *v)).collect()
    }

    #[test]
    fn only_safe_values_are_allowed() {
        for position in 0..64 {
            let lighting = match position {
                0 => (1..=6).collect(),
                1..=3 => (0..=255).collect(),
                8 => vec![0, 1],
                9 | 10 => (1..=5).collect(),
                _ => vec![],
            };
            assert_eq!(values(Section::Lighting, position), lighting, "lighting {position}");
            let settings = match position {
                6 => vec![0, 1, 2, 3],
                9 | 10 => vec![0, 1],
                _ => vec![],
            };
            assert_eq!(values(Section::Settings, position), settings, "settings {position}");
        }
    }

    #[test]
    fn blank_sections_get_starting_values() {
        for blank in [[0; 64], [0xFF; 64]] {
            let l = in_effect(Section::Lighting, &blank);
            assert_eq!(l[..16], [4, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 3, 3, 0, 0, 0, 0xAA, 0x55]);
            assert_eq!(l[16..], [0; 48]);
            let s = in_effect(Section::Settings, &blank);
            assert_eq!(s[..11], [0, 0, 0, 0, 0, 0, 1, 7, 2, 0, 0]);
            assert_eq!((&s[11..62], &s[62..]), (&[0; 51][..], &[0xAA, 0x55][..]));
        }
    }

    #[test]
    fn unsafe_stored_values_are_replaced_and_unknown_bytes_kept() {
        let mut l = [0; 64];
        l[..16].copy_from_slice(&[9, 1, 2, 3, 0, 0, 0, 0, 7, 15, 0, 1, 0, 0, 0xAA, 0x55]);
        l[40] = 0x77;
        let now = in_effect(Section::Lighting, &l);
        assert_eq!(now[..16], [4, 1, 2, 3, 0, 0, 0, 0, 0, 3, 3, 1, 0, 0, 0xAA, 0x55]);
        assert_eq!(now[40], 0x77);
    }

    #[test]
    fn stored_sections_are_kept_as_they_are() {
        // As read from a real keyboard.
        let mut l = [0; 64];
        l[..16].copy_from_slice(&[4, 0xFF, 0, 0, 0, 0, 0, 0, 0, 1, 3, 0, 0, 0, 0xAA, 0x55]);
        assert_eq!(in_effect(Section::Lighting, &l), l);
        let mut s = [0; 64];
        s[6..9].copy_from_slice(&[2, 7, 2]);
        s[62..].copy_from_slice(&[0xAA, 0x55]);
        assert_eq!(in_effect(Section::Settings, &s), s);
    }
}
