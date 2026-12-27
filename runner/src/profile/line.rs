//! The `Line` type, and how few of them reach the screen.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::measures::Level;

/// The most lines at the end of a run, with the title and all notes.
pub(super) const MOST: usize = 8;

/// The most when no row was judged. A project without the step `measures` has had them since 0.4.0.
pub(super) const MOST_ALONE: usize = 10;

/// The most lines of one row.
const MOST_OF_ROW: usize = 3;

/// The most characters of one line.
const WIDTH: usize = 200;

/// One finding for the end of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The level of its row.
    pub level: Level,
    /// The name of its row.
    pub row: String,
    /// What got worse, and where.
    pub text: String,
    /// The source file that the text is about, when a row has to read it to know the same.
    pub source: Option<PathBuf>,
    /// What to do or why it counts. It stays when the text is cut.
    pub hint: String,
}

impl Line {
    fn show(&self, width: usize) -> String {
        let level = match self.level {
            Level::Strong => "strong",
            Level::Medium => "medium",
            Level::Weak | Level::Off => "weak",
        };
        let text = format!("  {level:<6} {}", clean(&self.text));
        let hint = clean(&self.hint);
        let width = width.saturating_sub(hint.chars().count());
        text.chars().take(width).chain(hint.chars()).collect()
    }
}

/// A line break in a file name could start a line that a CI worker runs as a command.
pub(crate) fn clean(text: &str) -> String {
    text.replace(char::is_control, "?")
}

/// `2 files not read`: the first word gets the plural.
pub(super) fn plural(count: usize, what: &str) -> String {
    let (first, rest) = what.split_at(what.find(' ').unwrap_or(what.len()));
    let end = if count == 1 { "" } else { "s" };
    format!("{count} {first}{end}{rest}")
}

/// `title` and the first of `lines` in at most `room` lines, few of each row. `more` gets the number of those that found no room and says where they are. Nothing without a line.
pub(super) fn screen(
    title: &str,
    lines: &[Line],
    room: usize,
    more: impl FnOnce(usize) -> String,
) -> Vec<String> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut shown: Vec<&Line> = Vec::with_capacity(room);
    for line in lines {
        let count = seen.entry(&line.row).or_default();
        *count += 1;
        if *count <= MOST_OF_ROW && shown.len() < room {
            shown.push(line);
        }
    }
    if shown.is_empty() {
        return Vec::new();
    }
    let is_cut = shown.len() < lines.len() || shown.len() == room;
    if is_cut {
        // The title and the line about the others take two.
        shown.truncate(room.saturating_sub(2));
    }
    let mut all = vec![title.to_owned()];
    all.extend(shown.iter().map(|line| line.show(WIDTH)));
    if is_cut {
        all.push(format!("  and {}", more(lines.len() - shown.len())));
    }
    all
}

/// Writes every line in full to `log` and says so.
pub(super) fn write_all(lines: &[Line], log: &Path, count: usize) -> String {
    let all: Vec<String> = lines.iter().map(|line| line.show(usize::MAX)).collect();
    match std::fs::write(log, all.join("\n") + "\n") {
        Ok(()) => format!("{count} more: {}", log.display()),
        Err(error) => format!("{count} more, not written: {error}"),
    }
}
