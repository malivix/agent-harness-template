//! The `DoctorFacts` type of the `doctor` module, in its own file (CODE-13).

use super::ToolFact;

/// Everything `doctor` reports on, gathered once.
#[derive(Debug)]
pub struct DoctorFacts {
    /// The first line of each `[doctor] probes` argv (`rustc --version` by default), when one
    /// runs.
    pub toolchain: Option<String>,
    /// One fact per pinned tool.
    pub tools: Vec<ToolFact>,
    /// The value of `core.hooksPath`, when set.
    pub hooks_path: Option<String>,
    /// True when the hooks folder holds every hook file, each executable on unix.
    pub hooks_complete: bool,
    /// The folder `core.hooksPath` must name (`[git] hooks_path`).
    pub hooks_folder: String,
    /// True when the checkout uses git; with no VCS the hooks line is no problem.
    pub git: bool,
    /// The notice when the project installs the runner and pins another version.
    pub runner_pin: Option<String>,
}
