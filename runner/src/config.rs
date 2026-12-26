//! Readers for the harness config files that `xtask` owns.

pub mod architecture;
pub mod declared;
pub mod gates;
pub mod measures;
pub mod project;
pub mod quality;
pub mod tools;

use std::io;
use std::path::Path;

use crate::exit::HarnessError;

/// The 1-based line of the byte offset `at` in `text`.
pub(crate) fn line_at(text: &str, at: usize) -> Option<u32> {
    let before = text.get(..at)?;
    u32::try_from(before.matches('\n').count() + 1).ok()
}

/// The 1-based line number of the 0-based line `index`.
pub(crate) fn line_number(index: usize) -> Option<u32> {
    u32::try_from(index.saturating_add(1)).ok()
}

/// Reads the harness file at `path`. A missing or unreadable file is a config error.
pub(crate) fn read(path: &Path) -> Result<String, HarnessError> {
    std::fs::read_to_string(path).map_err(|error| HarnessError::Config {
        path: path.to_path_buf(),
        line: None,
        message: format!("cannot read the file: {error}"),
    })
}

/// What `read` found at `path`, or `None` when nothing of that kind is there. Every other fault is
/// an error: a file taken as absent hides the work it asks for.
pub(crate) fn present<T>(path: &Path, read: io::Result<T>) -> Result<Option<T>, HarnessError> {
    use io::ErrorKind::{IsADirectory, NotADirectory, NotFound};
    match read {
        Ok(found) => Ok(Some(found)),
        Err(error) if matches!(error.kind(), NotFound | NotADirectory | IsADirectory) => Ok(None),
        Err(error) => Err(HarnessError::Environment {
            what: format!("cannot read {}: {error}", path.display()),
            install: "check the path, its permissions and that a text file is UTF-8".to_owned(),
        }),
    }
}

/// The entries of the folder `path`, none when there is no such folder.
pub(crate) fn entries(path: &Path) -> Result<Vec<std::fs::DirEntry>, HarnessError> {
    let read = std::fs::read_dir(path).and_then(Iterator::collect);
    Ok(present(path, read)?.unwrap_or_default())
}

/// Parses TOML into `T`. A parse fault is a config error with the line of its span.
pub(crate) fn parse_toml<T: serde::de::DeserializeOwned>(
    text: &str,
    path: &Path,
) -> Result<T, HarnessError> {
    toml::from_str(text).map_err(|error| HarnessError::Config {
        path: path.to_path_buf(),
        line: error.span().and_then(|span| line_at(text, span.start)),
        message: error.message().to_owned(),
    })
}

/// A retired key of a file a project owns: it loads, so an older file still parses, and its
/// value is not kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Retired;

impl<'de> serde::Deserialize<'de> for Retired {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        serde::de::IgnoredAny::deserialize(deserializer).map(|_| Self)
    }
}
