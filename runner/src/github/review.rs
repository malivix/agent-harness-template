//! The `Review` type of the `github` module, in its own file (CODE-13).

/// One pull request review, as the GitHub REST API reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    /// The reviewer's login, such as `octocat` or `some-app[bot]`.
    pub author: String,
    /// `APPROVED`, `CHANGES_REQUESTED`, `COMMENTED`, `DISMISSED` or `PENDING`.
    pub state: String,
    /// The commit the review was given on.
    pub commit_sha: String,
}
