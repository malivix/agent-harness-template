//! The `Approval` type of the `checks` module, in its own file (CODE-13).

use crate::github::{CodeOwners, Comment, Review};

/// What a CI run read from GitHub for the owner-approval checks (harness.md section 15.2).
///
/// `verify --ci` builds it once, on a pull request ref, and the checks read it through
/// [`super::CheckContext::approval`]. Tests build it by hand, so no test calls GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    /// The pull request reviews, oldest first.
    pub reviews: Vec<Review>,
    /// The comments on the head commit, oldest first. Empty when the head is unknown.
    pub comments: Vec<Comment>,
    /// The login of the pull request author, the `user.login` of the pull request.
    pub pr_author: String,
    /// The rules of `.github/CODEOWNERS` at the merge base. Each finding's path has its own
    /// owners.
    pub owners: CodeOwners,
    /// The head commit of the pull request: the commit an approval must name. An error, the
    /// reason, when the checkout does not match the pull request event or the event file
    /// cannot be read. Then nothing is approved, and each finding names the reason.
    pub head: Result<String, String>,
}
