//! Key layers, the factory keymap and the physical layout.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unprogrammed_layer_shows_factory_keys() {
        let blank = Layer([0; 192]);
        assert!(!blank.is_programmed());
        assert_eq!(blank.effective(0).0[1], 0x29); // Esc
        assert_eq!(blank.effective(1).0[38], 0xF4); // Fn+Q = BT1
    }

    #[test]
    fn with_key_changes_one_position_and_marks_the_layer() {
        let f = factory(1);
        let l = Layer([0; 192]).with_key(1, 13, 0x04);
        assert_eq!((l.0[13], l.0[191]), (0x04, 0xA5));
        for p in (0..191).filter(|p| *p != 13) {
            assert_eq!(l.0[p], if f.0[p] == 0 { 0x03 } else { f.0[p] }, "position {p}");
        }
    }

    #[test]
    fn from_bytes_needs_a_whole_layer() {
        assert!(Layer::from_bytes(&[0; 191]).is_none());
        assert!(Layer::from_bytes(&[0; 192]).is_some());
    }

    #[test]
    fn every_drawn_key_has_one_position_and_a_factory_code() {
        let keys = layout();
        let unique: std::collections::HashSet<_> = keys.iter().map(|k| k.position).collect();
        assert_eq!((keys.len(), unique.len()), (99, 99));
        assert!(keys.iter().all(|k| factory(0).0[k.position as usize] != 0));
    }
}
