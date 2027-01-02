//! Failure output already sent while other checks run.

use super::{Block, RUN_BYTES, RUN_LINES, named_list, shape::Shape};

/// What the final report must take into account before adding any more lines.
#[derive(Default)]
pub(crate) struct Prefix {
    pub(crate) lines: Vec<String>,
    pub(super) shared_log: bool,
    label_bytes: usize,
}

impl Prefix {
    /// Leave space for the names and totals in the verdict, a log path and
    /// at least one cause and location for each check that can still fail.
    pub(crate) fn send(
        &mut self,
        block: &Block,
        remaining: usize,
        failed: &[(String, String)],
        write: impl FnMut(&str) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let labels = self.label_bytes + named_list(failed).len() + 2;
        let rows = self.lines.len() + 4 + remaining.saturating_mul(3);
        let bytes = self.lines.iter().map(|line| line.len() + 1).sum::<usize>()
            + labels
            + 500
            + remaining.saturating_mul(super::clean::FACT_BYTES + 600);
        for shape in Shape::ALL {
            let mut lines = Vec::new();
            if !self.lines.is_empty() && shape < Shape::NoHelp {
                lines.push(String::new());
            }
            lines.extend(block.lines(shape));
            let text = crate::checks::secrets::hidden(&lines.join("\n"));
            if shape == Shape::SharedLog
                || (rows + lines.len() <= RUN_LINES && bytes + text.len() < RUN_BYTES)
            {
                text.lines().try_for_each(write)?;
                self.lines.extend(text.lines().map(str::to_owned));
                self.label_bytes = labels;
                self.shared_log |= shape == Shape::SharedLog && block.problems.len() > 1;
                return Ok(());
            }
        }
        Ok(())
    }
}
