//! The process that has loaded the tests and forks for each mutant.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::adapters::overlay::guarded;

/// The longest that a server runs. The run around it is over long before.
const LONG: Duration = Duration::from_hours(12);

/// The servers of all projects. `None` for one whose tests start threads while they load.
#[derive(Debug, Default)]
pub(super) struct Servers {
    all: RefCell<BTreeMap<usize, Option<Server>>>,
}

/// A process with loaded tests.
#[derive(Debug)]
pub(super) struct Server {
    is_unwanted: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    number: u32,
    can_fork: bool,
}

impl Servers {
    /// Lets `ask` talk to the server of the project `at`, which `start` starts when there is none.
    /// `ask` gives an answer, and whether the server still lives. `None` when there can be no
    /// server.
    pub(super) fn with<T>(
        &self,
        at: usize,
        start: impl FnOnce() -> Option<Server>,
        ask: impl FnOnce(&mut Server) -> Option<(T, bool)>,
    ) -> Option<T> {
        let mut all = self.all.borrow_mut();
        let own = all.entry(at).or_insert_with(start);
        let server = own.as_mut()?;
        if !server.can_fork {
            *own = None;
            return None;
        }
        let (answer, is_alive) = ask(server)?;
        if !is_alive {
            // The next mutant gets a new one.
            all.remove(&at);
        }
        Some(answer)
    }
}

impl Server {
    /// Starts `command`, which is held in the sandbox and writes its output into `log`. It is ready
    /// when it has written the file `ready`.
    pub(super) fn start(
        command: Command,
        log: PathBuf,
        ready: &Path,
        until: Instant,
    ) -> Option<Self> {
        let is_unwanted = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&is_unwanted);
        let thread = std::thread::Builder::new().spawn(move || {
            let end = Instant::now() + LONG;
            let _ended = guarded::watch(&command, &log, end, |_| flag.load(Ordering::Relaxed));
        });
        let mut server = Self {
            is_unwanted,
            thread: Some(thread.ok()?),
            number: 0,
            can_fork: false,
        };
        let word = server.wait(ready, until)?;
        server.can_fork = word == "alone";
        Some(server)
    }

    /// The number of the next request.
    pub(super) fn next(&mut self) -> u32 {
        self.number += 1;
        self.number
    }

    /// The text of `file` as soon as it is there. `None` when the server ends first or is late.
    pub(super) fn wait(&self, file: &Path, until: Instant) -> Option<String> {
        loop {
            let is_over = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
            if let Ok(text) = std::fs::read_to_string(file) {
                return Some(text);
            }
            if is_over || Instant::now() >= until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.is_unwanted.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ended = thread.join();
        }
    }
}
