//! Counts typed messages and output tokens in the session files of Claude Code.
//!
//! It opens only `~/.claude/projects/<this checkout>/*.jsonl` and the `subagents` folders beside
//! them. It keeps counts, IDs and times, never a text or a name.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use regex::bytes::Regex;
use serde_json::Value;

use super::Periods;

/// Only these lines are parsed: most of a session file is the output of tools.
const COUNTED: &str = r#""output_tokens":|"kind":"human""#;

/// Who can start the session of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Starter {
    Person,
    Agent,
}

/// What the session files hold.
#[derive(Debug, Default)]
pub(super) struct Sessions {
    /// The period of each typed message. A copy of a session repeats the IDs.
    typed: BTreeMap<String, usize>,
    /// The period and the output tokens of each answer. An answer has a line for each part.
    answers: BTreeMap<String, (usize, u64)>,
    /// The files hold everything from this time on.
    pub(super) oldest: Option<String>,
    /// The lines that are cut or no JSON.
    pub(super) broken: usize,
}

impl Sessions {
    /// Reads the files of `checkout` below `home`.
    pub(super) fn read(home: &Path, checkout: &Path, periods: &Periods) -> Self {
        let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
        let name: String = checkout.to_string_lossy().chars().map(plain).collect();
        let mut files = Vec::new();
        list(
            &home.join(".claude/projects").join(name),
            Starter::Person,
            &mut files,
        );
        // The largest first, so no thread starts with it when the others are done.
        files.sort_unstable_by_key(|(_, _, size)| std::cmp::Reverse(*size));
        let next = AtomicUsize::new(0);
        let work = || {
            let mut found = Self::default();
            while let Some((path, starter, _)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                found.scan(path, *starter, periods);
            }
            found
        };
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads.min(files.len()))
                .map(|_| scope.spawn(work))
                .collect();
            let parts = workers.into_iter().filter_map(|worker| worker.join().ok());
            parts.fold(Self::default(), Self::with)
        })
    }

    /// The typed messages and the output tokens of `period`.
    pub(super) fn counts(&self, period: usize) -> [u64; 2] {
        let typed = self.typed.values().filter(|at| **at == period).count();
        let answers = self.answers.values().filter(|(at, _)| *at == period);
        [typed as u64, answers.map(|(_, tokens)| tokens).sum()]
    }

    fn with(mut self, other: Self) -> Self {
        self.typed.extend(other.typed);
        for (id, answer) in other.answers {
            self.answer(id, answer);
        }
        self.oldest = self.oldest.into_iter().chain(other.oldest).min();
        self.broken += other.broken;
        self
    }

    fn answer(&mut self, id: String, answer: (usize, u64)) {
        let known = self.answers.entry(id).or_insert(answer);
        known.1 = known.1.max(answer.1);
    }

    fn scan(&mut self, path: &Path, starter: Starter, periods: &Periods) {
        let (Ok(file), Ok(counted)) = (File::open(path), Regex::new(COUNTED)) else {
            return;
        };
        let changed = file.metadata().and_then(|data| data.modified()).ok();
        let changed = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        if let Some(time) = changed.map(|time| crate::clock::utc_time(time.as_secs())) {
            self.seen(&time);
            if time < periods.starts[1] {
                return;
            }
        }
        let mut reader = BufReader::with_capacity(1 << 20, file);
        let mut line = Vec::new();
        while reader
            .read_until(b'\n', &mut line)
            .is_ok_and(|read| read > 0)
        {
            let text = line.trim_ascii();
            if !text.starts_with(b"{") || !text.ends_with(b"}") {
                self.broken += usize::from(!text.is_empty());
            } else if counted.is_match(text) {
                match serde_json::from_slice(text) {
                    Ok(value) => self.count(&value, starter, periods),
                    Err(_) => self.broken += 1,
                }
            }
            line.clear();
        }
    }

    fn seen(&mut self, time: &str) {
        if self.oldest.as_deref().is_none_or(|oldest| time < oldest) {
            self.oldest = Some(time.to_owned());
        }
    }

    fn count(&mut self, line: &Value, starter: Starter, periods: &Periods) {
        let text = |at: &str| line.pointer(at).and_then(Value::as_str);
        let Some(time) = text("/timestamp") else {
            return;
        };
        // A long session has old lines also when the other files of that time are deleted.
        self.seen(time.max(&periods.kept));
        let (Some(period), Some(id)) = (periods.of(time), text("/uuid")) else {
            return;
        };
        let is = |at: &str| line.pointer(at).and_then(Value::as_bool) == Some(true);
        // A message that a person types while the agent works comes as an attachment.
        let origin = match text("/type") {
            Some("user") => "/origin/kind",
            Some("attachment") => "/attachment/origin/kind",
            Some("assistant") => {
                let tokens = line.pointer("/message/usage/output_tokens");
                let tokens = tokens.and_then(Value::as_u64).unwrap_or_default();
                let id = text("/message/id").unwrap_or(id);
                self.answer(id.to_owned(), (period, tokens));
                return;
            }
            _ => return,
        };
        let is_typed = starter == Starter::Person && text(origin) == Some("human");
        if is_typed && !is("/isSidechain") && !is("/isMeta") {
            self.typed.insert(id.to_owned(), period);
        }
    }
}

/// Adds the session files in `folder` with their sizes. Those of agents are in `subagents`.
fn list(folder: &Path, starter: Starter, files: &mut Vec<(PathBuf, Starter, u64)>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
            continue;
        };
        if kind.is_dir() {
            let inner = match starter {
                Starter::Person => path.join("subagents"),
                Starter::Agent => path,
            };
            list(&inner, Starter::Agent, files);
        } else if kind.is_file() && path.extension() == Some("jsonl".as_ref()) {
            let size = entry.metadata().map_or(0, |data| data.len());
            files.push((path, starter, size));
        }
    }
}
