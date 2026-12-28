//! The `Step` type of the `gates` module, in its own file (CODE-13).

use std::collections::BTreeMap;

use super::{Action, PackageFilter, ParseSpec, PreCommit, Scope};

/// The `reuse` key of a program step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassReuse {
    /// The step reads only its inputs.
    Allowed,
    /// `reuse = false`: the step reads more, such as the Git history or a tool it starts.
    Never,
}

/// The `parallel` key of a program step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlap {
    /// `parallel = true`: the step writes nothing that another step reads, so it can run beside
    /// the steps next to it that say so too.
    Allowed,
    /// It waits for every step before it and runs alone.
    Never,
}

/// One gate step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The step ID, unique within its tier and in kebab case.
    pub id: String,
    /// What the step runs.
    pub action: Action,
    /// A key in `harness/tools.toml`.
    pub tool: Option<String>,
    /// Fixed values added to the cleared environment.
    pub env: BTreeMap<String, String>,
    /// Fixed values applied after `env` only for `verify --ci`.
    pub ci_env: BTreeMap<String, String>,
    /// Arguments added to a program step in one shard of `verify --shard <k>/<n>`, with
    /// `{shard}` as `k` and `{shards}` as `n`; empty runs the whole step in every shard.
    pub shard_args: Vec<String>,
    /// Extra parent variables to pass to this program by exact name.
    pub env_passthrough: Vec<String>,
    /// Which crates the step covers.
    pub scope: Scope,
    /// Which of those crates `{packages}` names.
    pub packages: PackageFilter,
    /// Globs. The step is skipped unless a changed path matches one.
    pub when_changed: Vec<String>,
    /// The kill limit in seconds. Required for a program step.
    pub timeout_s: Option<u32>,
    /// True when the step runs only with `--ci`.
    pub defer_to_ci: bool,
    /// True when the step's findings never fail the run.
    pub report_only: bool,
    /// Whether `verify --pre-commit` runs the program step (R-336). In-process checks always
    /// run there.
    pub pre_commit: PreCommit,
    /// Whether a local run can take the program step's last pass on the same inputs.
    pub reuse: PassReuse,
    /// Whether the program step can run beside its neighbours.
    pub overlap: Overlap,
    /// How a program step's output is read.
    pub parse: ParseSpec,
    /// The folder a program step runs in, relative to the root; `None` runs it at the root.
    pub dir: Option<String>,
    /// What the project must have for the step to run ([`crate::verify::uses`]); empty for
    /// always.
    pub uses: Vec<String>,
}

impl Step {
    /// A step that only reports what the built-in check `id` finds.
    pub(crate) fn report_of(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            action: Action::Check(id.to_owned()),
            tool: None,
            env: BTreeMap::new(),
            ci_env: BTreeMap::new(),
            shard_args: Vec::new(),
            env_passthrough: Vec::new(),
            scope: Scope::default(),
            packages: PackageFilter::default(),
            when_changed: Vec::new(),
            timeout_s: None,
            defer_to_ci: false,
            report_only: true,
            pre_commit: PreCommit::default(),
            reuse: PassReuse::Never,
            overlap: Overlap::Never,
            parse: ParseSpec::default(),
            dir: None,
            uses: Vec::new(),
        }
    }
}
