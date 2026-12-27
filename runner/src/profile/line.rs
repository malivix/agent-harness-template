//! The `Line` type, one finding for the end of a run.

use std::path::{Path, PathBuf};

use crate::measures::Level;

/// The most characters of a finding on the screen.
const WIDTH: usize = 200;

/// Stands where a text is cut.
const CUT: &str = " ...";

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
    /// The text and the hint for the screen, in at most 200 characters.
    pub(crate) fn fact(&self) -> String {
        let width = WIDTH.saturating_sub(self.hint.chars().count());
        if self.text.chars().count() <= width {
            return format!("{}{}", self.text, self.hint);
        }
        let start = self.text.chars().take(width.saturating_sub(CUT.len()));
        start.chain(CUT.chars()).chain(self.hint.chars()).collect()
    }

    /// The level, the text and the hint.
    pub(super) fn show(&self) -> String {
        let level = match self.level {
            Level::Strong => "strong",
            Level::Medium => "medium",
            Level::Weak | Level::Off => "weak",
        };
        format!("{level:<6} {}{}", clean(&self.text), clean(&self.hint))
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

/// Writes every line to `log`.
pub(super) fn write_all(lines: &[Line], log: &Path) -> std::io::Result<()> {
    let all: Vec<String> = lines.iter().map(Line::show).collect();
    std::fs::write(log, all.join("\n") + "\n")
}
