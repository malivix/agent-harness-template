//! The `Comment` type of the `github` module, in its own file (CODE-13).

/// One commit comment, as the GitHub REST API reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    /// The commenter's login, such as `octocat` or `some-app[bot]`.
    pub author: String,
    /// The comment text, raw Markdown.
    pub body: String,
    /// The commit the comment sits on, the `commit_id` field.
    pub commit_sha: String,
}
