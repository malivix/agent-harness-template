//! The `Approval` type of the `checks` module, in its own file (CODE-13).

use crate::github::{CodeOwners, Review};

/// What a CI run read from GitHub for the owner-approval checks (harness.md).
///
/// `verify --ci` builds it once, on a pull request ref, and the checks read it through
/// [`super::CheckContext::approval`]. Tests build it by hand, so no test calls GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    /// The pull request reviews, oldest first.
    pub reviews: Vec<Review>,
    /// The rules of `.github/CODEOWNERS` at the merge base. Each finding's path has its own
    /// owners.
    pub owners: CodeOwners,
    /// The head commit of the pull request: the commit an approval must name. An error, the
    /// reason, when the checkout does not match the pull request event or the event file
    /// cannot be read. Then nothing is approved, and each finding names the reason.
    pub head: Result<String, String>,
    /// Why GitHub did not give the reviews. Then nothing is approved, and each finding names it.
    pub unread: Option<String>,
    /// The title of the pull request, which the squash commit takes.
    pub title: Option<String>,
}
