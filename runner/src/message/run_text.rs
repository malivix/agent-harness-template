//! The `RunText` type of the `message` module, in its own file (CODE-13).

use super::clean::short;
use super::shape::Shape;
use super::{Block, CHANGE, Level, Prefix, Verdict, count};

/// The whole text of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunText {
    /// The problems, those that block first.
    pub blocks: Vec<Block>,
    /// The checks that did not run, by reason.
    pub not_run: Vec<(String, Vec<String>)>,
    /// The checks that only CI runs.
    pub only_ci: Vec<String>,
    /// Other facts about the run.
    pub notes: Vec<String>,
    /// What does not block and belongs to no check.
    pub warnings: Vec<String>,
    /// Where the findings are that do not block and are not shown.
    pub warned_at: Option<String>,
    /// What to do next.
    pub helps: Vec<String>,
    /// The last line.
    pub verdict: Verdict,
    /// What to do about the last line, when that is the whole message.
    pub after: Vec<String>,
    /// The folder of the run.
    pub folder: Option<String>,
}

impl RunText {
    /// The lines to print. The first of the forms from full to bare that has at most
    /// [`super::RUN_LINES`] lines and [`super::RUN_BYTES`] bytes. When none has, the shortest: no
    /// failed check may disappear.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.with_prefix(&Prefix::default())
    }

    pub(crate) fn with_prefix(&self, prefix: &Prefix) -> Vec<String> {
        let mut last = Vec::new();
        for shape in Shape::ALL {
            last = self.in_shape(shape, prefix);
            if Shape::fits(&last) {
                break;
            }
        }
        // The value of a private key goes over several lines.
        let text = crate::checks::secrets::hidden(&last.join("\n"));
        text.lines().map(str::to_owned).collect()
    }

    fn in_shape(&self, shape: Shape, prefix: &Prefix) -> Vec<String> {
        // After a failure the warnings are one line, so the failure is seen.
        let has_failed = !self.verdict.failed.is_empty();
        let least = if !has_failed && shape < Shape::NoWarnings {
            Level::Warning
        } else {
            Level::Error
        };
        let is_shown = |block: &&Block| block.level == Level::Error || block.level == least;
        let mut lines = prefix.lines.clone();
        for block in self.blocks.iter().filter(is_shown) {
            if !lines.is_empty() && shape < Shape::NoHelp {
                lines.push(String::new());
            }
            lines.extend(block.lines(shape));
        }
        let end = self.end(shape, least, prefix.shared_log);
        if !lines.is_empty() && !end.is_empty() && shape < Shape::NoHelp {
            lines.push(String::new());
        }
        lines.extend(end);
        lines.push(self.verdict.line());
        lines.extend(
            self.after
                .iter()
                .map(|help| format!("help: {}", short(help))),
        );
        lines
    }

    /// The lines between the problems and the last line. `least` is the lowest level that has
    /// its blocks.
    fn end(&self, shape: Shape, least: Level, shared_log: bool) -> Vec<String> {
        let mut lines = Vec::new();
        if shape < Shape::NoNotes {
            lines.extend(self.not_run(shape));
            if !self.only_ci.is_empty() {
                lines.push(format!("note: only CI runs: {}", self.only_ci.join(", ")));
            }
            lines.extend(
                self.notes
                    .iter()
                    .map(|note| format!("note: {}", short(note))),
            );
            let warnings = self.warnings.iter();
            lines.extend(warnings.map(|warning| format!("warning: {}", short(warning))));
            lines.extend(self.warned(least));
        }
        if (shared_log || shape >= Shape::NoWarnings) && shape < Shape::Bare {
            let folder = self.folder.iter();
            lines.extend(folder.map(|at| {
                format!("note: this text is cut; each check has its log: {at}/<check>.log")
            }));
        }
        if shape < Shape::NoHelp {
            lines.extend(
                self.helps
                    .iter()
                    .map(|help| format!("help: {}", short(help))),
            );
        }
        lines
    }

    fn not_run(&self, shape: Shape) -> Vec<String> {
        if let (true, [_, _, ..], Some(folder)) =
            (shape > Shape::Full, &self.not_run[..], &self.folder)
        {
            let number = self.not_run.iter().map(|(_, checks)| checks.len()).sum();
            let number = count(number, "check");
            return vec![format!(
                "note: {number} did not run; {folder}/gate.json has the reasons"
            )];
        }
        let groups = self.not_run.iter();
        let line = |(why, checks): &(String, Vec<String>)| {
            format!("note: did not run: {} ({})", checks.join(", "), short(why))
        };
        groups.map(line).collect()
    }

    /// The line about the findings that do not block and that no block shows.
    fn warned(&self, least: Level) -> Option<String> {
        let is_shown = |check: &str| {
            let warnings = self.blocks.iter().filter(|one| one.level == Level::Warning);
            let mut problems = warnings.flat_map(|block| &block.problems);
            least == Level::Warning
                && problems.any(|one| one.check.as_deref().unwrap_or(CHANGE) == check)
        };
        let warned = &self.verdict.warned;
        let hidden: Vec<_> = warned
            .iter()
            .filter(|(check, _)| !is_shown(check))
            .collect();
        if hidden.is_empty() {
            return None;
        }
        let verdict = Verdict {
            warned: hidden.into_iter().cloned().collect(),
            ..Verdict::default()
        };
        let place = self.warned_at.as_ref().or(self.folder.as_ref());
        let place = place.map_or_else(String::new, |at| format!("; read them: {at}"));
        Some(format!(
            "warning: findings that do not block: {}{place}",
            verdict.warned()
        ))
    }
}
