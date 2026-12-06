//! The `BaseFacts` type of the `base` module, in its own file (CODE-13).

/// The engine of the core steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Engine {
    /// The project has a harness crate, which the merge-base run builds.
    #[default]
    Crate,
    /// The merge base's `harness/project.toml` sets `[harness] crate_dir = ""`: the project
    /// installs the pinned runner binary and has no harness crate to build.
    Installed,
}

/// What the merge-base plan reads. No field comes from the process environment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BaseFacts {
    /// The merge base of the branch and the default branch, `None` when there is none.
    pub merge_base: Option<String>,
    /// What judges the core steps: the merge base's harness crate, or the installed runner.
    pub engine: Engine,
    /// True when the merge base holds `xtask/Cargo.toml`.
    pub base_has_xtask: bool,
    /// True when the merge base holds `xtask/src/verify/base.rs`, so its build knows
    /// `--from-base`.
    pub base_has_base_run: bool,
    /// The core steps of the tier in the merge base's `harness/gates.toml`, narrowed to the
    /// `--step` IDs ([`super::core_steps`]).
    pub core_steps: Vec<String>,
}
