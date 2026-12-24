//! The `DoctorFacts` type of the `doctor` module, in its own file (CODE-13).

use super::ToolFact;

/// Everything `doctor` reports on, gathered once.
#[derive(Debug)]
pub struct DoctorFacts {
    /// The first line of each `[doctor] probes` argv (`rustc --version` by default). `None`
    /// without probes.
    pub toolchain: Option<String>,
    /// One fact per pinned tool.
    pub tools: Vec<ToolFact>,
    /// The scope and the value of `core.hooksPath`, when it names a tracked hooks folder.
    pub tracked_hooks: Option<(String, String)>,
    /// The settings of the project file that nothing reads any more.
    pub unused_settings: Vec<&'static str>,
    /// The notice when the project installs the runner and pins another version.
    pub runner_pin: Option<String>,
    /// The warning when the current folder is a plain Git worktree of a jj repository.
    pub plain_worktree: Option<String>,
}
