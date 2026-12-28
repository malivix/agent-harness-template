//! The `Shop` type: runs the tools and tests of a project in the sandbox of its room.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use super::Room;
use super::sandbox::Sandbox;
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
}

impl Shop<'_> {
    /// A command whose home and temporary folder are in the room, and which asks no server. The
    /// packages that the user has stay where they are.
    pub(super) fn tool(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        let home = std::env::home_dir().unwrap_or_default();
        let kept = |name: &str, below: &str| {
            std::env::var_os(name).unwrap_or_else(|| home.join(below).into_os_string())
        };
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
            .env("GOMODCACHE", kept("GOMODCACHE", "go/pkg/mod"))
            .env("GOCACHE", self.room.build().join("go"))
            .env("GOPROXY", "off")
            .env("GOTOOLCHAIN", "local")
            .env("UV_OFFLINE", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1");
        command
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
        let held = self.sandbox.hold(command, &open);
        guarded::run(&held, &self.room.log(), until)
    }

    /// The command in the sandbox of tests, and a folder `name` for its log. For a program that runs
    /// beside others.
    pub(super) fn held(&self, command: &Command, name: &str) -> Option<(Command, PathBuf)> {
        let log = self.room.log().join(name);
        std::fs::create_dir_all(&log).ok()?;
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
        let held = self.sandbox.hold(command, &open);
        match guarded::watch(&held, &self.room.log(), until, is_enough) {
            Ok(ended) => (ended.text, Ok(ended.status)),
            Err(reason) => {
                let text = std::fs::read(self.room.log().join("output")).unwrap_or_default();
                (String::from_utf8_lossy(&text).into_owned(), Err(reason))
            }
        }
    }
}
