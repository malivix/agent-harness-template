//! Keep a step's record folder, raw log and displayed output together.

use super::{
    Action, Ending, QualityFile, Row, RowKind, Step, TAIL_LINES, link_locations, logs, render,
};
use std::path::{Path, PathBuf};

pub(super) struct StepLog<'a> {
    pub(super) folder: &'a Path,
    pub(super) path: PathBuf,
    pub(super) locations: Option<link_locations::Report<'a>>,
}

impl<'a> StepLog<'a> {
    pub(super) fn new(
        run_dir: &Path,
        folder: &'a Path,
        step: &Step,
        scheduled: Option<&'a logs::MeasuredHead>,
    ) -> Self {
        Self {
            folder,
            path: run_dir.join(format!("{}.log", step.id)),
            locations: scheduled
                .filter(|_| link_locations::supports(step))
                .map(link_locations::Report::new),
        }
    }

    /// A crowded failed run can keep just the header. Preserve the verdict,
    /// the log reference and the fix line for the shipped report-stage row.
    pub(super) fn present(&self, row: &mut Row, ending: &Ending, quality: &QualityFile) {
        if let Some(report) = &self.locations
            && let Ending::Exited {
                status: Some(code),
                parsed: Ok(_),
            } = ending
            && *code != 0
            && row.kind == RowKind::Fail
            && render::stage_of(quality, &row.id, "QM-82")
                == Some(crate::config::quality::Stage::Report)
        {
            row.lines = vec![
                format!("exited with {code}. {}", report.line),
                "fix: run harness verify scheduled --step links-online at this commit".to_owned(),
                render::log_line(&self.path),
            ];
        }
    }

    pub(super) fn tail(&self, step: &Step, ending: &Ending) -> Vec<String> {
        if self.locations.is_some() {
            return Vec::new();
        }
        match (&step.action, ending) {
            (Action::Program { .. }, _) | (_, Ending::TimedOut { .. }) => {
                logs::read_tail(&self.path, TAIL_LINES)
            }
            (Action::Check(_), _) => Vec::new(),
        }
    }
}
