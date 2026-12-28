//! The `Shop` type: runs the tools and tests of a project in the sandbox of its room.

use std::cell::Cell;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use super::sandbox::{Localhost, Sandbox};
use super::{Refusal, Room};
use crate::adapters::overlay::guarded::{self, Ended};
use crate::engine::answer::Reason;

/// What all languages need.
#[derive(Debug)]
pub(super) struct Shop<'a> {
    pub(super) room: &'a Room,
    pub(super) sandbox: &'a Sandbox,
    /// The checkout. It is only read.
    pub(super) checkout: &'a Path,
    /// Where the tools of the project are installed, such as its `.venv`.
    pub(super) tools: &'a Path,
    /// How many tests run side by side.
    pub(super) threads: usize,
    /// A tool or test has met a disk without room.
    pub(super) is_full: Cell<bool>,
}

/// What the system says when nothing more fits on a disk.
const NO_SPACE: &str = "No space left on device";

impl Shop<'_> {
    /// A command whose home and temporary folder are in the room, and which asks no server. The
    /// packages that the user has stay where they are.
    pub(super) fn tool(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        let home = std::env::home_dir().unwrap_or_default();
        let kept = |name: &str, below: &str| {
            std::env::var_os(name).unwrap_or_else(|| home.join(below).into_os_string())
        };
        let [cache, path] = ["GOMODCACHE", "GOPATH"].map(std::env::var_os);
        let modules = modules_of_go(cache, path, &home);
        command
            .env("HOME", self.room.home())
            .env("XDG_CONFIG_HOME", self.room.home().join("config"))
            .env("XDG_CACHE_HOME", self.room.home().join("cache"))
            .env("GIT_CONFIG_GLOBAL", self.room.home().join("gitconfig"))
            .env("GIT_CEILING_DIRECTORIES", self.room.folder())
            .env("TMPDIR", self.room.tmp())
            .env("CARGO_HOME", kept("CARGO_HOME", ".cargo"))
            .env("RUSTUP_HOME", kept("RUSTUP_HOME", ".rustup"))
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TERM_COLOR", "never")
            .env("CARGO_TARGET_DIR", self.room.build())
            .env("CARGO_BUILD_BUILD_DIR", self.room.build())
            .env("RUSTC_WRAPPER", "")
            .env("GOMODCACHE", modules)
            .env("GOCACHE", self.room.build().join("go"))
            .env("GOPROXY", "off")
            .env("GOTOOLCHAIN", "local")
            .env("UV_OFFLINE", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1");
        command
    }

    /// The file that tells a program without its variables which mutant is on.
    pub(super) fn switch(&self) -> PathBuf {
        self.room.run().join("switch")
    }

    /// The path of [`Shop::switch`] as a text in the code of Rust and Go.
    pub(super) fn switch_text(&self) -> String {
        serde_json::Value::from(self.switch().to_string_lossy()).to_string()
    }

    /// Empties what the last tests wrote and turns `mutant` on for the next ones, or none for 0. They
    /// note what they reach in the file `reach`.
    pub(super) fn ready(&self, mutant: u32, reach: Option<&Path>) -> Result<(), Refusal> {
        self.room.clean()?;
        let reach = reach.map(Path::display).map(|own| own.to_string());
        let text = format!("{mutant}\n{}\n", reach.unwrap_or_default());
        let done = self.room.put(&self.switch(), text.as_bytes());
        done.map_err(|error| Refusal::new(error.to_string(), ""))
    }

    /// False when a program has deleted the folder in which tests note what they reach. Then nobody knows
    /// what is missing in it.
    pub(super) fn has_notes(&self) -> bool {
        self.switch().is_file()
    }

    /// Runs a tool that builds: it writes in `build` and in the folders `more`.
    pub(super) fn build(
        &self,
        command: &Command,
        more: &[PathBuf],
        until: Instant,
    ) -> Result<Ended, Reason> {
        let mut open = vec![self.room.build(), self.room.run()];
        open.extend([self.room.home(), self.room.tmp()]);
        open.extend(more.iter().cloned());
        self.make(&open).map_err(|_error| self.failed())?;
        let held = self.sandbox.hold(command, &open);
        let ended = guarded::run(&held, &self.room.log(), until);
        match &ended {
            Ok(own) if own.status != 0 && own.text.contains(NO_SPACE) => self.is_full.set(true),
            Err(Reason::ToolFailed) => return Err(self.failed()),
            _ => {}
        }
        ended
    }

    /// Makes the folders in which a program may write. One that is a link would open another folder.
    fn make(&self, open: &[PathBuf]) -> std::io::Result<()> {
        open.iter()
            .try_for_each(|folder| self.room.folder_at(folder))
    }

    /// The reason for a program that did not start. A full disk is the usual one.
    fn failed(&self) -> Reason {
        self.is_full.set(self.is_full.get() || self.room.is_full());
        Reason::ToolFailed
    }

    /// See [`Suite::set_localhost`](super::suite::Suite::set_localhost).
    pub(super) fn set_localhost(&self, to: Localhost) -> bool {
        self.sandbox.set_localhost(to)
    }

    /// The command in the sandbox of tests, and a folder `name` for its log. For a program that runs
    /// beside others.
    pub(super) fn held(&self, command: &Command, name: &str) -> Option<(Command, PathBuf)> {
        let log = self.room.log().join(name);
        self.room.folder_at(&log).ok()?;
        self.make(&self.open()).ok()?;
        Some((self.sandbox.hold(command, &self.open()), log))
    }

    fn open(&self) -> Vec<PathBuf> {
        vec![
            self.room.run(),
            self.room.home(),
            self.room.tmp(),
            self.room.build().join("tmp"),
        ]
    }

    /// Runs tests. They write only where nothing is kept, and in the folders `more`. When the time
    /// is over, what they said so far is there.
    pub(super) fn test(
        &self,
        command: &Command,
        more: &[PathBuf],
        until: Instant,
        is_enough: impl FnMut(&Path) -> bool,
    ) -> (String, Result<i32, Reason>) {
        let mut open = self.open();
        open.extend(more.iter().cloned());
        if self.make(&open).is_err() {
            return (String::new(), Err(self.failed()));
        }
        let held = self.sandbox.hold(command, &open);
        let (text, status) = match guarded::watch(&held, &self.room.log(), until, is_enough) {
            Ok(ended) => (ended.text, Ok(ended.status)),
            Err(reason) => {
                let text = std::fs::read(self.room.log().join("output")).unwrap_or_default();
                (String::from_utf8_lossy(&text).into_owned(), Err(reason))
            }
        };
        // A test can write these words for a reason of its own.
        if text.contains(NO_SPACE) && self.room.is_full() {
            self.is_full.set(true);
        }
        (text, status)
    }
}

/// Where Go keeps the modules that it has: `cache` is `GOMODCACHE` and `path` is `GOPATH`.
fn modules_of_go(cache: Option<OsString>, path: Option<OsString>, home: &Path) -> PathBuf {
    let is_set = |own: &OsString| !own.is_empty();
    if let Some(cache) = cache.filter(is_set) {
        return PathBuf::from(cache);
    }
    let first = path
        .filter(is_set)
        .and_then(|own| std::env::split_paths(&own).next());
    first.unwrap_or_else(|| home.join("go")).join("pkg/mod")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modules_of_go_are_where_go_puts_them() {
        let of = |cache: Option<&str>, path: Option<&str>| {
            modules_of_go(
                cache.map(Into::into),
                path.map(Into::into),
                Path::new("/home"),
            )
        };
        assert_eq!(of(None, None), Path::new("/home/go/pkg/mod"));
        assert_eq!(of(None, Some("/a:/b")), Path::new("/a/pkg/mod"));
        assert_eq!(of(Some("/c"), Some("/a")), Path::new("/c"));
        // Go reads an empty variable as none.
        assert_eq!(of(Some(""), Some("")), Path::new("/home/go/pkg/mod"));
    }
}
