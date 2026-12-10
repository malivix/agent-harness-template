//! What `harness init` and `harness upgrade` share (design D-3): the template source, the owner
//! class of each file, the lock, the desired files of a template and its packs, the fragment
//! merges, text edits of a TOML file that keep its comments, and migrations.

use std::path::{Path, PathBuf};

use crate::exit::HarnessError;

pub mod adopt;
pub mod detect;
pub mod files;
pub mod fragments;
pub mod install;
pub mod lock;
pub mod manifest;
pub mod migrations;
pub mod project_file;
pub mod source;
pub mod toml_text;
pub mod unfinished;
pub mod upgrade;

/// A config error about `path`.
pub(crate) fn config(path: impl Into<PathBuf>, message: String) -> HarnessError {
    HarnessError::Config {
        path: path.into(),
        line: None,
        message,
    }
}

/// An environment error for a file that cannot be read or written.
pub(crate) fn io_error(path: &Path, error: &std::io::Error) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot use {}: {error}", path.display()),
        install: "check the path and its permissions".to_owned(),
    }
}

/// `path` relative to `root`, with `/` separators.
#[must_use]
pub fn relative(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
