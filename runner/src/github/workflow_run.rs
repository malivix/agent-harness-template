//! The `WorkflowRun` type of the `github` module, in its own file (CODE-13).

/// The facts of one GitHub Actions workflow run that decide whether its status may approve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowRun {
    /// The workflow file, such as `.github/workflows/owner-approval.yml`, without the `@ref`
    /// suffix GitHub may add.
    pub path: String,
    /// The event that started it, such as `issue_comment`.
    pub event: String,
    /// The branch the run took its workflow file from, as the API reports it.
    pub head_branch: String,
    /// The `owner/name` of the repository the run belongs to.
    pub repository: String,
}
