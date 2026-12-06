//! The `Baseline` type of the `plan` module, in its own file (CODE-13).

use crate::config::gates::GatesFile;

/// What the default branch holds, as the planner reads it.
#[derive(Clone, Copy, Debug)]
pub enum Baseline<'a> {
    /// The default branch's `harness/gates.toml`, whose `default_branch` matches the name in
    /// use.
    Default(&'a GatesFile),
    /// The default branch's copy names another default branch. Every step is marked.
    Mismatch(&'a GatesFile),
    /// The default branch exists and has no `harness/gates.toml`: the first scaffold. The
    /// branch copy runs, and every step is marked.
    Scaffold,
    /// No default-branch ref exists. A local run uses the branch copy and marks every step.
    NoRef,
}
