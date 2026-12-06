//! The `RatchetFile` type of the `ratchet` module, in its own file (CODE-13).

use crate::config::{parse_toml, read};
use crate::exit::HarnessError;
use std::collections::BTreeMap;
use std::path::PathBuf;

use super::{Raw, relabel};

/// A parsed ratchet file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RatchetFile {
    /// Each entry key with its number, sorted by key.
    pub entries: BTreeMap<String, u64>,
}

impl RatchetFile {
    /// Reads `harness/ratchets/<name>.toml` under `root`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when `name` is not a plain file stem, when the file is
    /// missing or unreadable, does not parse, or has a `version` other than 1.
    pub fn load(root: &std::path::Path, name: &str) -> Result<Self, HarnessError> {
        let path: PathBuf = root
            .join("harness")
            .join("ratchets")
            .join(format!("{name}.toml"));
        let shown = PathBuf::from("harness")
            .join("ratchets")
            .join(format!("{name}.toml"));
        let plain = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !plain {
            return Err(HarnessError::Config {
                path: shown,
                line: None,
                message: format!("`{name}` is not a ratchet file name"),
            });
        }
        let text = read(&path).map_err(|error| relabel(error, &shown))?;
        Self::parse(&text, &shown)
    }

    /// Parses ratchet text. `shown` is the path an error names.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when the text does not parse or has a `version` other
    /// than 1.
    pub fn parse(text: &str, shown: &std::path::Path) -> Result<Self, HarnessError> {
        let raw: Raw = parse_toml(text, shown)?;
        if raw.version != 1 {
            return Err(HarnessError::Config {
                path: shown.to_path_buf(),
                line: None,
                message: format!("version {} is not supported; use 1", raw.version),
            });
        }
        Ok(Self {
            entries: raw.entries,
        })
    }
}
