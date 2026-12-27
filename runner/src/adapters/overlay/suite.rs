//! The tests of a change in one language: which ones there are, how to run them, what they said.

mod go;
mod python;
mod rust;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde::Deserialize;

use super::guarded::{self, Ended};
use crate::engine::answer::Reason;
use crate::engine::facts::SourceLanguage;

/// What one test said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Said {
    Green,
    Red,
    /// It was skipped, or it failed because the code lacks a name. The second is the same as a tree
    /// that does not build.
    Open,
}

/// What the tests said, by their names.
pub(super) type Results = BTreeMap<String, Said>;

/// The languages whose tests can be run.
pub(super) const LANGUAGES: [SourceLanguage; 3] = [
    SourceLanguage::Rust,
    SourceLanguage::Go,
    SourceLanguage::Python,
];

/// True when code of Rust has a test in it.
pub(super) fn has_rust_tests(text: &str) -> bool {
    rust::tests_in(text).next().is_some()
}

/// Where the tests of a tree run.
#[derive(Clone, Debug)]
pub(super) struct Place<'a> {
    /// The copy of the project.
    pub(super) tree: &'a Path,
    /// The files that differ and are no tests.
    pub(super) code: &'a [&'a Path],
    /// The project itself. Only its virtual environment is used.
    pub(super) root: &'a Path,
    /// For all that the tools write.
    pub(super) room: &'a Path,
    pub(super) until: Instant,
}

/// Runs the tests in `files`, which stand in the tree. Those of all languages are in one list.
///
/// A file whose tests did not run is there as [`Said::Open`]: its helpers can serve tests that nobody
/// ran, and a test can be left out by a feature or a build tag.
///
/// # Errors
///
/// [`Reason::ToolFailed`] when the tree does not build, also when only a part of it does not.
pub(super) fn run(place: &Place<'_>, files: &BTreeSet<PathBuf>) -> Result<Results, Reason> {
    let mut all = Results::new();
    for language in LANGUAGES {
        let own = files
            .iter()
            .filter(|file| SourceLanguage::of(file) == Some(language));
        let own: Vec<&Path> = own.map(PathBuf::as_path).collect();
        if own.is_empty() {
            continue;
        }
        all.extend(match language {
            SourceLanguage::Go => go::run(place, &own),
            SourceLanguage::Python => python::run(place, &own),
            SourceLanguage::Rust => rust::run(place, &own),
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                Err(Reason::ToolAbsent)
            }
        }?);
    }
    Ok(all)
}

impl Place<'_> {
    /// The folder nearest to `file` that has `name`, up to the top of the tree.
    fn nearest(&self, file: &Path, is_right: impl Fn(&Path) -> bool) -> Option<PathBuf> {
        let mut above = file.ancestors().skip(1);
        let found = above.find(|folder| is_right(&self.tree.join(folder)));
        found.map(Path::to_path_buf)
    }

    /// A tool of the project. What it writes stays in the room, and it asks no server.
    fn tool(&self, program: impl AsRef<std::ffi::OsStr>) -> Result<Command, Reason> {
        let mut command = Command::new(program);
        let home = std::env::home_dir().unwrap_or_default();
        let kept = |name: &str, below: &str| {
            std::env::var_os(name).unwrap_or_else(|| home.join(below).into_os_string())
        };
        command
            // The caches with the packages stay where they are.
            .env("CARGO_HOME", kept("CARGO_HOME", ".cargo"))
            .env("RUSTUP_HOME", kept("RUSTUP_HOME", ".rustup"))
            .env("GOMODCACHE", kept("GOMODCACHE", "go/pkg/mod"))
            .env("CARGO_NET_OFFLINE", "true")
            .env("GOPROXY", "off")
            .env("GOTOOLCHAIN", "local")
            .env("UV_OFFLINE", "1")
            .env("CARGO_TARGET_DIR", self.room.join("target"))
            // Cargo keeps what it builds on the way in a place of its own, and a variable or a
            // settings file can name one that all projects share. There it takes the crate of one
            // side of the change for that of the other.
            .env("CARGO_BUILD_BUILD_DIR", self.room.join("target"))
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_TERM_COLOR", "never")
            .env("GOCACHE", self.room.join("go"))
            .env("PYTHONDONTWRITEBYTECODE", "1")
            // The copy lies inside of the project. Nothing in it may find the project above.
            .env("GIT_CEILING_DIRECTORIES", self.room)
            .env_remove(super::super::Request::VARIABLE);
        if !self.tree.join("go.work").is_file() {
            command.env("GOWORK", "off");
        }
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "CARGO_BUILD_TARGET_DIR",
        ] {
            command.env_remove(name);
        }
        for (name, below) in [("HOME", "home"), ("TMPDIR", "tmp")] {
            let folder = self.room.join(below);
            std::fs::create_dir_all(&folder).map_err(|_error| Reason::ToolFailed)?;
            command.env(name, folder);
        }
        Ok(command)
    }

    fn run(&self, command: &Command) -> Result<Ended, Reason> {
        let ended = guarded::run(command, self.room, self.until)?;
        // A shell says so when it does not find the program or may not start it.
        if matches!(ended.status, 126 | 127) {
            return Err(Reason::ToolAbsent);
        }
        Ok(ended)
    }
}
