//! The `History` type of the `plan` module, in its own file (CODE-13).

/// What the run found of the history between `HEAD` and the default branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum History {
    /// The merge base is as the planner gets it: a commit, or `None` for no shared history.
    AsFound,
    /// A merge base exists and equals `HEAD`: the run is on the default-branch tip. The
    /// planner gets `None`, so every crate counts as changed, and the history is present, so
    /// a CI run is no config error.
    DefaultTip,
    /// A local run whose merge base equals `HEAD`, with uncommitted changes. The change set
    /// against `HEAD` is the whole change, so the `when_changed` rules read it. Steps that need
    /// a merge base still skip, except the checks that can compare with `HEAD`.
    LocalTip,
    /// The checkout has no version control (design D-4). There is no merge base, but the
    /// changed files of the no-VCS snapshot are a change set: steps that read history skip
    /// with the reason "no VCS", and the other skip rules read the changed files.
    Snapshot,
    /// The previous snapshot was unreadable. A removed input has no path
    /// in the new snapshot, so do not narrow the run by changed paths.
    RecoverSnapshot,
}
