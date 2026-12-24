//! The `PullRequest` type of the `github` module, in its own file (CODE-13).

/// The pull request a CI run checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequest {
    /// `owner/name`, from `GITHUB_REPOSITORY`.
    pub repository: String,
    /// The number, from a `GITHUB_REF` of the form `refs/pull/<n>/merge` or `refs/pull/<n>/head`.
    pub number: u64,
}

impl PullRequest {
    /// The pull request of the `GITHUB_REF` and `GITHUB_REPOSITORY` values. `None` when the ref
    /// names no pull request, or the repository is not `owner/name` of safe characters.
    #[must_use]
    pub fn from_ref(github_ref: &str, repository: &str) -> Option<Self> {
        let rest = github_ref.strip_prefix("refs/pull/")?;
        let (number, kind) = rest.split_once('/')?;
        if kind != "merge" && kind != "head" {
            return None;
        }
        if !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let number = number.parse().ok()?;
        let (owner, name) = repository.split_once('/')?;
        [owner, name]
            .iter()
            .all(|part| safe_name(part))
            .then(|| Self {
                repository: repository.to_owned(),
                number,
            })
    }
}

/// A non-empty name of ASCII letters, digits, `.`, `_` and `-` that does not start with `-`.
fn safe_name(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('-')
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_merge_ref() {
        assert_eq!(
            PullRequest::from_ref("refs/pull/18/merge", "example-org/sample"),
            Some(PullRequest {
                repository: "example-org/sample".to_owned(),
                number: 18,
            })
        );
    }

    #[test]
    fn rejects_branch_ref() {
        assert_eq!(
            PullRequest::from_ref("refs/heads/main", "example-org/sample"),
            None
        );
        assert_eq!(
            PullRequest::from_ref("refs/pull/x/merge", "example-org/sample"),
            None
        );
        assert_eq!(
            PullRequest::from_ref("refs/pull/+1/merge", "example-org/sample"),
            None
        );
    }

    #[test]
    fn rejects_unsafe_repository() {
        assert_eq!(PullRequest::from_ref("refs/pull/1/merge", "-x/acme"), None);
        assert_eq!(PullRequest::from_ref("refs/pull/1/merge", "a/b/c"), None);
        assert_eq!(PullRequest::from_ref("refs/pull/1/merge", "acme"), None);
    }
}
