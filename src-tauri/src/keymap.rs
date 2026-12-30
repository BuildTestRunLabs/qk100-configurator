//! Key layers, the factory keymap and the physical layout.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

/// Byte that marks a stored layer as valid. Without it the keyboard uses the factory layer.
const MARKER: (usize, u8) = (191, 0xA5);
/// Key code meaning "use the layer below".
const SAME_AS_BELOW: u8 = 0x03;

/// One key code per position, as stored on the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer(pub [u8; 192]);

impl Layer {
    pub fn from_bytes(bytes: &[u8]) -> Option<Layer> {
        bytes.try_into().ok().map(Layer)
    }

    pub fn is_programmed(&self) -> bool {
        self.0[MARKER.0] == MARKER.1
    }

    /// The layer the keyboard actually uses at this index.
    pub fn effective(&self, index: usize) -> Layer {
        if self.is_programmed() {
            self.clone()
        } else {
            factory(index)
        }
    }

    pub fn with_key(&self, index: usize, position: u8, code: u8) -> Layer {
        let mut codes = self.effective(index).0;
        for c in codes.iter_mut().filter(|c| **c == 0) {
            *c = SAME_AS_BELOW;
        }
        codes[position as usize] = code;
        codes[MARKER.0] = MARKER.1;
        Layer(codes)
    }
}

pub fn factory(index: usize) -> Layer {
    #[derive(Deserialize)]
    struct File {
        layers: Vec<Vec<u8>>,
    }
    static LAYERS: LazyLock<Vec<Layer>> = LazyLock::new(|| {
        let file: File = serde_json::from_str(include_str!("../data/factory-keymap.json"))
            .expect("bundled factory keymap is valid");
        file.layers
            .iter()
            .map(|l| Layer::from_bytes(l).expect("bundled layer has 192 codes"))
            .collect()
    });
    LAYERS[index].clone()
}

/// A key as drawn, in the layout file's units.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyShape {
    pub position: u8,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

pub fn layout() -> Vec<KeyShape> {
    #[derive(Deserialize)]
    struct File {
        keys: Vec<KeyShape>,
    }
    let file: File = serde_json::from_str(include_str!("../data/layout.json"))
        .expect("bundled layout is valid");
    file.keys
}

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
