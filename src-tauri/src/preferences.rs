//! Choices about the app itself, kept in a file.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

const FILE: &str = "preferences.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub keep_clock: bool,
    pub close_to_tray: bool,
    pub minimise_to_tray: bool,
    /// How many backups to keep, 1 to 999. None: all.
    pub keep_backups: Option<u16>,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences { keep_clock: true, close_to_tray: true, minimise_to_tray: false, keep_backups: None }
    }
}

/// The saved choices, or the defaults for whatever cannot be read.
pub fn load(dir: &Path) -> Preferences {
    std::fs::read(dir.join(FILE)).ok().and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default()
}

pub fn save(dir: &Path, p: &Preferences) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    crate::backup::write_json(&dir.join(FILE), p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_is_kept_unless_turned_off() {
        assert!(Preferences::default().keep_clock);
    }

    #[test]
    fn choices_are_kept_and_gaps_get_the_defaults() {
        let dir = std::env::temp_dir().join(format!("qk100-preferences-{}", std::process::id()));
        assert_eq!(load(&dir), Preferences::default());
        let changed = Preferences { keep_clock: false, close_to_tray: false, minimise_to_tray: true, keep_backups: Some(20) };
        save(&dir, &changed).unwrap();
        assert_eq!(load(&dir), changed);
        std::fs::write(dir.join(FILE), r#"{"keepClock":false}"#).unwrap();
        assert_eq!(load(&dir), Preferences { keep_clock: false, ..Default::default() }, "a saved choice wins");
        std::fs::write(dir.join(FILE), "damaged").unwrap();
        assert_eq!(load(&dir), Preferences::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
