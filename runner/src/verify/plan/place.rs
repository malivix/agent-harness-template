//! The `Place` type of the `plan` module, in its own file (CODE-13).

/// Where the run happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A local run, without `--ci`.
    Local,
    /// A CI run, `--ci`, on an event other than a pull request.
    Ci,
    /// A CI run, `--ci`, with `GITHUB_EVENT_NAME` set to `pull_request` or
    /// `pull_request_review`.
    CiPullRequest,
    /// A CI run, `--ci`, on another event, whose `HEAD` is a root commit at the default
    /// branch tip: a push to the default branch or a schedule run. It has no merge base, so
    /// it covers every crate, and each step that reads the merge base prints a skip. A tip
    /// with a merge base stays [`Place::Ci`] with `History::DefaultTip`. A run behind the tip
    /// is [`Place::Ci`] and is refused.
    CiDefaultTip,
}
