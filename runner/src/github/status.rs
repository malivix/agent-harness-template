//! The `Status` type of the `github` module, in its own file (CODE-13).

/// One commit status, as the GitHub REST API reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// The status context, such as `harness/owner-approval`.
    pub context: String,
    /// `error`, `failure`, `pending` or `success`.
    pub state: String,
    /// The login of the account that set it, such as `github-actions[bot]`. Empty when the
    /// API names no creator, a deleted account.
    pub creator: String,
    /// When it was set, an ISO 8601 time.
    pub created_at: String,
    /// The commit the status was read for.
    pub commit_sha: String,
    /// The link the status names, the `target_url` field; empty when it names none.
    pub target_url: String,
    /// True when the CI run checked that `target_url` names a genuine run of the
    /// `owner-approval` workflow ([`super::genuine_run`]). Parsing sets it false.
    pub run_verified: bool,
}
