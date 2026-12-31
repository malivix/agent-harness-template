//! The `RunInput` type of the `verify` module, in its own file (CODE-13).

use crate::checks::{CheckContext, CheckEntry, ParserFn};
use crate::config::quality::QualityFile;
use crate::mutants::Tries;
use crate::verify::plan::{Place, PlannedStep};
use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};

use super::Expansion;
use super::pins::Unpinned;

/// What [`run_steps`](super::run_steps) reads.
#[derive(Clone, Copy, Debug)]
pub struct RunInput<'a> {
    /// The checkout root. Steps run here.
    pub root: &'a Path,
    /// The main checkout of `root`, whose `.harness/tools/bin` goes first on each step's
    /// `PATH`.
    pub tools_root: &'a Path,
    /// The run folder, which holds one log per step.
    pub run_dir: &'a Path,
    /// The plan.
    pub planned: &'a [PlannedStep],
    /// What each in-process check reads.
    pub context: &'a CheckContext<'a>,
    /// The QM rows, for the stage of each finding.
    pub quality: &'a QualityFile,
    /// The in-process checks.
    pub registry: &'a [CheckEntry],
    /// The program-step parsers.
    pub parsers: &'a [(&'a str, ParserFn)],
    /// The variables of the xtask process. Only the allowlist passes.
    pub parent_env: &'a [(OsString, OsString)],
    /// Where the run happens.
    pub place: Place,
    /// The placeholder values.
    pub expansion: &'a Expansion,
    /// The deadline of the whole tier, or `None`.
    pub deadline: Option<Duration>,
    /// When the run started. The deadline counts from here.
    pub started: Instant,
    /// The reason on each `GATE-DIFF` row.
    pub gate_diff_reason: &'a str,
    /// The note of each step that runs a tool other than the pinned copy, by step ID.
    pub unpinned: &'a Unpinned,
    /// True for a `--report-only` run: its step records go to `target/quality-report/`, so
    /// they never replace the records of a gate run.
    pub report_only: bool,
    /// The step IDs whose records go to `target/quality-report/` in a gate run: the core
    /// steps the merge-base run already recorded in `target/quality/`.
    pub report_steps: &'a [String],
    /// The passes a local run may reuse, `None` when every step runs.
    pub reuse: Option<&'a super::Reuse<'a>>,
    /// What the checks read that compare uncommitted work with `HEAD`: its commit is the merge
    /// base, and the settings that judge the change are those of that commit. `None` when the
    /// merge base of `context` counts.
    pub at_head: Option<&'a CheckContext<'a>>,
    /// The report files before this run. [`run_steps`](super::run_steps) fills it in.
    pub reports: Option<&'a super::Reports>,
    /// What the check `mutants` tries.
    pub tries: Tries,
}
