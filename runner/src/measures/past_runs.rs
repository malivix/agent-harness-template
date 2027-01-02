//! The `PastRuns` type.

use std::collections::BTreeMap;

use super::StepWay;
use crate::adapters::Evidence;
use crate::engine::answer::Reason;
use crate::ledger::Entry;
use crate::mutants::MutantReport;

/// The records of the runs of a project, with what they are compared with.
#[derive(Clone, Debug)]
pub struct PastRuns {
    /// The runs, oldest first. A field that a record does not have is not known for that run.
    pub runs: Vec<Entry>,
    /// Explicit owner decisions, separate from marks on individual findings.
    pub judgments: Result<Vec<crate::ledger::verdicts::CheckJudgment>, Reason>,
    /// Merge-base trees for the clean revision whose commit makes the claims.
    pub claim_bases: Result<Vec<String>, Reason>,
    /// Optional aggregate period and minimized task observations.
    pub work_report: Result<crate::ledger::work::Report, Reason>,
    /// Recorded local reuse samples, separate from ordinary runs.
    pub probes: Result<Vec<crate::ledger::CacheProbe>, Reason>,
    /// Explicit results of individual named tests.
    pub receipts: Result<Vec<crate::ledger::TestReceipt>, Reason>,
    /// Separate scheduled readings, available only for the extended report.
    pub values: Result<Vec<Entry>, Reason>,
    /// Lines of the ledger that do not parse, such as one that a full disk cut.
    pub damaged: usize,
    /// The states of the project that somebody can hand over, `HEAD` first and then the open files
    /// when they differ: the name and the Git tree of each.
    pub states: Vec<(String, String)>,
    /// The Git tree of each state that somebody else reviewed, with the session of the reviewer.
    pub reviews: Vec<(String, Option<String>)>,
    /// How the steps of `harness/gates.toml` run beside each other. The other ones are checks.
    pub steps: BTreeMap<String, StepWay>,
    /// The answers of the adapters of this run.
    pub evidence: Vec<Evidence>,
    /// What tests said to changes of the code.
    pub mutants: Result<MutantReport, Reason>,
    /// The checkout was clean at the same revision when reading decision evidence.
    pub mutants_clean: bool,
}
