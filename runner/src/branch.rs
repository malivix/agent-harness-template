//! Branch names of the form `<type>/<name>` (harness.md section 4.2).
//!
//! A name matches `^(feat|fix|chore|docs|refactor|test|perf|ci|build)/[a-z0-9][a-z0-9._-]*$`.
//! `xtask` has no regex crate, so [`BranchName::parse`] checks the pattern by hand.

use crate::exit::HarnessError;

/// The branch types of GIT-01, in the order of the pattern.
pub const KINDS: &[&str] = &[
    "feat", "fix", "chore", "docs", "refactor", "test", "perf", "ci", "build",
];

/// A checked branch name, split at its one `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchName {
    /// The type, one of [`KINDS`].
    pub kind: String,
    /// The part after the `/`.
    pub name: String,
}

impl BranchName {
    /// Checks `text` against the branch name pattern.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Usage`] when `text` does not match. The message names the text
    /// and the pattern.
    pub fn parse(text: &str) -> Result<Self, HarnessError> {
        let Some((kind, name)) = text.split_once('/') else {
            return Err(refusal(text));
        };
        if !KINDS.contains(&kind) || !is_name(name) {
            return Err(refusal(text));
        }
        Ok(Self {
            kind: kind.to_owned(),
            name: name.to_owned(),
        })
    }

    /// The folder name under `.worktrees/`: `<kind>-<name>`.
    #[must_use]
    pub fn slug(&self) -> String {
        format!("{}-{}", self.kind, self.name)
    }

    /// The branch name: `<kind>/<name>`.
    #[must_use]
    pub fn full(&self) -> String {
        format!("{}/{}", self.kind, self.name)
    }
}

/// True when `name` matches `[a-z0-9][a-z0-9._-]*`.
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_lower_alnum(first) && chars.all(|c| is_lower_alnum(c) || matches!(c, '.' | '_' | '-'))
}

fn is_lower_alnum(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

fn refusal(text: &str) -> HarnessError {
    HarnessError::Usage(format!(
        "`{text}` is not a branch name; use <type>/<name>, where the type is one of {} and \
         the name matches [a-z0-9][a-z0-9._-]*",
        KINDS.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The message of a `Usage` error, or a panic for any other answer.
    fn usage_message(text: &str) -> String {
        match BranchName::parse(text) {
            Err(HarnessError::Usage(message)) => message,
            other => panic!("expected a usage error for `{text}`, got {other:?}"),
        }
    }

    #[test]
    fn accepts_each_listed_type() {
        let names = [
            "feat/a",
            "fix/a",
            "chore/a",
            "docs/a",
            "refactor/a",
            "test/a",
            "perf/a",
            "ci/a",
            "build/a",
        ];
        let parsed: Vec<BranchName> = names
            .iter()
            .map(|text| BranchName::parse(text).unwrap())
            .collect();
        assert_eq!(parsed.len(), 9);
        let full: Vec<String> = parsed.iter().map(BranchName::full).collect();
        assert_eq!(full, names);
        assert_eq!(parsed[0].kind, "feat");
        assert_eq!(parsed[0].name, "a");
    }

    #[test]
    fn accepts_dots_with_hyphens() {
        let branch = BranchName::parse("feat/gha-12.new_x").unwrap();
        assert_eq!(branch.slug(), "feat-gha-12.new_x");
        assert_eq!(branch.full(), "feat/gha-12.new_x");
    }

    #[test]
    fn rejects_upper_case() {
        let message = usage_message("Feature/GHA-12 new");
        assert!(message.contains("`Feature/GHA-12 new` is not a branch name"));
    }

    #[test]
    fn rejects_unlisted_type() {
        let message = usage_message("feature/gha-12-new");
        assert!(message.contains("`feature/gha-12-new` is not a branch name"));
        assert!(message.contains("feat, fix, chore"));
    }

    #[test]
    fn rejects_leading_hyphen_in_name() {
        let message = usage_message("feat/-x");
        assert!(message.contains("`feat/-x` is not a branch name"));
    }

    #[test]
    fn rejects_second_slash() {
        let message = usage_message("feat/a/b");
        assert!(message.contains("`feat/a/b` is not a branch name"));
    }

    #[test]
    fn rejects_dot_dot() {
        assert!(usage_message("feat/..").contains("`feat/..` is not a branch name"));
        assert!(usage_message("feat/.").contains("`feat/.` is not a branch name"));
    }

    #[test]
    fn rejects_empty_name() {
        let message = usage_message("feat/");
        assert!(message.contains("`feat/` is not a branch name"));
        assert!(usage_message("").contains("`` is not a branch name"));
    }
}
