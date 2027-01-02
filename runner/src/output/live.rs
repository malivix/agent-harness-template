//! Run notices are driven by completed steps and existing child polls.
//! A single lock keeps messages from concurrent checks on separate lines.

use std::io::{IsTerminal, Write};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use crate::message::{Block, RunText, plain};

#[derive(Default)]
struct Live {
    total: usize,
    finished: usize,
    active: Vec<(String, Instant, u64)>,
    printed: Vec<String>,
    sent: Vec<(String, String)>,
    visible: bool,
}

static LIVE: OnceLock<Mutex<Live>> = OnceLock::new();

pub(crate) fn enable() {
    if super::console::CONSOLE.get().is_some() {
        let _installed = LIVE.set(Mutex::default());
    }
}

pub(crate) fn begin(total: usize) {
    if let Some(state) = LIVE.get() {
        let mut live = state.lock().unwrap_or_else(PoisonError::into_inner);
        live.total = total;
        live.finished = 0;
    }
}

pub(crate) fn started(name: &str) {
    let Some(state) = LIVE.get() else { return };
    let mut live = state.lock().unwrap_or_else(PoisonError::into_inner);
    live.active.push((plain(name), Instant::now(), 0));
    live.refresh();
}

pub(crate) fn ended(name: &str) {
    let Some(state) = LIVE.get() else { return };
    let mut live = state.lock().unwrap_or_else(PoisonError::into_inner);
    let notices = live.finish(name, Instant::now());
    Live::say(&notices);
    live.refresh();
}

/// A result from a concurrent check only counts once its inputs are confirmed.
pub(crate) fn accepted(name: &str, wall_ms: u128) {
    let Some(state) = LIVE.get() else { return };
    let mut live = state.lock().unwrap_or_else(PoisonError::into_inner);
    live.finished += 1;
    if wall_ms >= 60_000 {
        Live::say(&[format!("Checking {} ({} s)", plain(name), wall_ms / 1000)]);
    }
    live.refresh();
}

/// A child already has a polling loop. A progress update must not hold up a poll.
pub(crate) fn tick() {
    if let Some(state) = LIVE.get()
        && let Ok(mut live) = state.try_lock()
        && live
            .active
            .iter()
            .any(|(_, start, last)| start.elapsed().as_secs() > *last)
    {
        live.refresh();
    }
}

impl Live {
    fn finish(&mut self, name: &str, now: Instant) -> Vec<String> {
        let notices = self.notices(now);
        if let Some(at) = self.active.iter().position(|(id, _, _)| id == &plain(name)) {
            drop(self.active.drain(at..=at));
            self.finished += 1;
        }
        notices
    }

    fn clear(&mut self) {
        if self.visible {
            let _cleared = write!(super::stderr(), "\r\x1b[2K");
            self.visible = false;
        }
    }

    fn notices(&mut self, now: Instant) -> Vec<String> {
        let mut lines = Vec::new();
        for (name, start, last) in &mut self.active {
            let elapsed = now.saturating_duration_since(*start).as_secs();
            if *last < 60 && elapsed >= 60 {
                lines.push(format!("Checking {name} ({elapsed} s)"));
            }
            *last = elapsed;
        }
        lines
    }

    fn say(notices: &[String]) {
        if !super::stderr().is_terminal() {
            for line in notices {
                let _said = super::error_line(line);
            }
        }
    }

    fn refresh(&mut self) {
        let notices = self.notices(Instant::now());
        Self::say(&notices);
        if !super::stderr().is_terminal() {
            return;
        }
        self.clear();
        if self.active.is_empty() {
            return;
        }
        let names = self
            .active
            .iter()
            .map(|(name, _, seconds)| format!("{name} ({seconds} s)"))
            .collect::<Vec<_>>()
            .join(", ");
        let current = self.finished + self.active.len();
        let text = format!("Checking {current} of {}: {names}", self.total);
        let short: String = text.chars().take(78).collect();
        self.visible = write!(super::stderr(), "\r{short}").is_ok();
    }
}

/// Show only confirmed failures. Keep a share of the display budget for later checks.
pub(crate) fn failed(block: &Block) {
    let Some(state) = LIVE.get() else { return };
    let Some(first) = block.problems.first() else {
        return;
    };
    let Some(id) = &first.check else { return };
    let mut live = state.lock().unwrap_or_else(PoisonError::into_inner);
    let remaining = live.total.saturating_sub(live.finished);
    let Some(lines) = block.early(&live.printed, remaining) else {
        return;
    };
    live.clear();
    for line in &lines {
        if super::result_line(line).is_err() {
            return;
        }
    }
    live.printed.extend(lines);
    live.sent.push((id.clone(), first.fact.clone()));
    live.refresh();
}

/// Keep the original result intact for the summary, but do not print it twice.
pub(crate) fn final_lines(text: &RunText) -> (Vec<String>, usize) {
    let Some(state) = LIVE.get() else {
        return (text.lines(), 0);
    };
    let mut live = state.lock().unwrap_or_else(PoisonError::into_inner);
    live.clear();
    if live.sent.is_empty() {
        return (text.lines(), 0);
    }
    let mut rest = text.clone();
    rest.blocks.retain(|block| {
        let Some(first) = block.problems.first() else {
            return true;
        };
        let same = live
            .sent
            .iter()
            .position(|(id, fact)| first.check.as_ref() == Some(id) && &first.fact == fact);
        if let Some(index) = same {
            drop(live.sent.drain(index..=index));
            return false;
        }
        true
    });
    let prefix = std::mem::take(&mut live.printed);
    live.sent.clear();
    (rest.with_prefix(&prefix), prefix.len())
}

pub(crate) fn enabled() -> bool {
    LIVE.get().is_some()
}

/// Repositories run in order, so each heading precedes that repository's first failure.
pub(crate) fn heading(name: &str) {
    if enabled() {
        let _shown = super::result_line(&format!("== repo {} ==", plain(name)));
    }
}

pub(crate) fn section(text: &RunText) {
    if enabled() {
        let (lines, sent) = final_lines(text);
        for line in lines.iter().skip(sent) {
            if super::result_line(line).is_err() {
                return;
            }
        }
        let _line = super::result_line("");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_long_check_without_a_child_poll_still_gets_a_notice() {
        let mut live = Live::default();
        let start = Instant::now();
        live.active.push(("scan".to_owned(), start, 0));
        let end = start + Duration::from_secs(65);
        assert_eq!(live.finish("scan", end), ["Checking scan (65 s)"]);
        assert_eq!(live.notices(end), Vec::<String>::new());
        assert_eq!(live.finished, 1);
        assert_eq!(live.active, Vec::new());
    }

    #[test]
    fn each_slow_check_gets_one_notice_on_a_pipe() {
        let now = Instant::now();
        let mut live = Live::default();
        live.active.push(("test".to_owned(), now, 0));
        live.active
            .push(("docs".to_owned(), now + Duration::from_secs(10), 0));
        assert_eq!(
            live.notices(now + Duration::from_secs(59)),
            Vec::<String>::new()
        );
        assert_eq!(
            live.notices(now + Duration::from_secs(60)),
            ["Checking test (60 s)"]
        );
        assert_eq!(
            live.notices(now + Duration::from_secs(72)),
            ["Checking docs (62 s)"]
        );
        assert_eq!(
            live.notices(now + Duration::from_secs(180)),
            Vec::<String>::new()
        );
    }
}
