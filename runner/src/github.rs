//! GitHub reads for the owner-approval checks ([harness.md section 15.2]).
//!
//! [`reviews`] runs `gh api` as a program with an argument list, with a GET request only. The pull request comes from
//! [`PullRequest::from_ref`], which reads the `GITHUB_REF` and `GITHUB_REPOSITORY` values the
//! caller passes in. [`code_owners()`] reads `.github/CODEOWNERS`
//! at a given commit into [`CodeOwners`]. No test calls GitHub: the parser reads recorded
//! responses.
//!
//! [harness.md section 15.2]: ../../docs/standards/harness.md

use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::exit::HarnessError;
use crate::git;

mod pull_request;
pub use pull_request::PullRequest;

mod code_owners;
pub use code_owners::CodeOwners;

mod review;
pub use review::Review;

/// The GitHub CLI.
const GH: &str = "gh";
/// The code owners file, relative to the root.
pub const CODEOWNERS: &str = ".github/CODEOWNERS";
#[derive(Deserialize)]
struct RawReview {
    user: Option<RawUser>,
    state: String,
    commit_id: Option<String>,
    submitted_at: Option<String>,
}

#[derive(Deserialize)]
struct RawUser {
    login: String,
}

/// The reviews of `pull`, oldest first, read with `gh api --paginate`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `gh` cannot start, when it fails, or when its
/// output is not the JSON of a review list.
pub fn reviews(root: &Path, pull: &PullRequest) -> Result<Vec<Review>, HarnessError> {
    fetch(GH, root, pull)
}

/// [`reviews`] with the program named, so a test can name one that does not exist.
fn fetch(program: &str, root: &Path, pull: &PullRequest) -> Result<Vec<Review>, HarnessError> {
    let endpoint = format!(
        "repos/{}/pulls/{}/reviews?per_page=100",
        pull.repository, pull.number
    );
    parse_reviews(&get(program, root, &endpoint)?)
}

/// The standard output of `gh api --paginate --method GET <endpoint>`.
fn get(program: &str, root: &Path, endpoint: &str) -> Result<String, HarnessError> {
    let args = ["api", "--paginate", "--method", "GET", endpoint];
    let output = Command::new(program)
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|error| HarnessError::Environment {
            what: format!("`{program}` did not run: {error}"),
            install: "install the GitHub CLI `gh` in the CI job and set GH_TOKEN".to_owned(),
        })?;
    if !output.status.success() {
        return Err(HarnessError::Environment {
            what: format!(
                "`{program} api {endpoint}` failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            install: "set GH_TOKEN to a token that can read the pull request".to_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The reviews in `text`, oldest first by `submitted_at`. `text` holds one JSON array, or the
/// several arrays that `gh api --paginate` prints one after another. A review with no user, a
/// deleted account, is left out.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `text` is not a list of reviews.
pub fn parse_reviews(text: &str) -> Result<Vec<Review>, HarnessError> {
    let mut raw = Vec::new();
    for page in serde_json::Deserializer::from_str(text).into_iter::<Vec<RawReview>>() {
        raw.extend(page.map_err(|error| HarnessError::Environment {
            what: format!("the GitHub review list is not JSON this harness reads: {error}"),
            install: "check that `gh api` returns the pull request reviews".to_owned(),
        })?);
    }
    // A review with no time, a pending one, sorts last. The sort keeps API order on a tie.
    raw.sort_by(|a, b| match (&a.submitted_at, &b.submitted_at) {
        (Some(a), Some(b)) => a.cmp(b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    Ok(raw
        .into_iter()
        .filter_map(|review| {
            Some(Review {
                author: review.user?.login,
                state: review.state,
                commit_sha: review.commit_id.unwrap_or_default(),
            })
        })
        .collect())
}

/// The rules of `.github/CODEOWNERS` at `rev`. With no file there, no path has an owner, so
/// no review approves anything.
///
/// # Errors
///
/// Returns the error of [`git::show`].
pub fn code_owners(root: &Path, rev: &str) -> Result<CodeOwners, HarnessError> {
    Ok(git::show(root, rev, CODEOWNERS)?
        .as_deref()
        .map_or_else(CodeOwners::default, CodeOwners::parse))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    const BOT_COMMENT: &str = include_str!("../tests/data/github/reviews-bot-comment.json");
    const APP_APPROVAL: &str = include_str!("../tests/data/github/reviews-app-approval.json");
    const OWNER_APPROVAL: &str = include_str!("../tests/data/github/reviews-owner-approval.json");
    const SHIPPED_OWNERS: &str = include_str!("../tests/data/roundtrip/.github/CODEOWNERS");
    const SHIPPED_RULES: &str = include_str!("../tests/data/roundtrip/harness/protected.toml");

    fn review(author: &str, state: &str, commit_sha: &str) -> Review {
        Review {
            author: author.to_owned(),
            state: state.to_owned(),
            commit_sha: commit_sha.to_owned(),
        }
    }

    #[test]
    fn parses_recorded_reviews() {
        assert_eq!(
            parse_reviews(BOT_COMMENT).unwrap(),
            [review(
                "copilot-pull-request-reviewer[bot]",
                "COMMENTED",
                "cccccccccccccccccccccccccccccccccccccccc"
            )]
        );
        let app = parse_reviews(APP_APPROVAL).unwrap();
        assert_eq!(app.len(), 2);
        assert_eq!(app[0].author, "example-agent[bot]");
        assert_eq!(app[0].state, "APPROVED");
        assert_eq!(app[1].state, "COMMENTED");
        assert_eq!(
            parse_reviews(OWNER_APPROVAL).unwrap(),
            [review(
                "malivix",
                "APPROVED",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
            )]
        );
    }

    #[test]
    fn parses_paginated_pages() {
        let pages = format!("{OWNER_APPROVAL}{BOT_COMMENT}");
        let parsed = parse_reviews(&pages).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].author, "malivix");
    }

    #[test]
    fn sorts_reviews_by_time() {
        let text = r#"[
            {"user": {"login": "b"}, "state": "APPROVED", "commit_id": "c2", "submitted_at": "2026-11-29T02:00:00Z"},
            {"user": null, "state": "APPROVED", "commit_id": "c1", "submitted_at": "2026-11-29T00:30:00Z"},
            {"user": {"login": "a"}, "state": "COMMENTED", "commit_id": null, "submitted_at": "2026-11-29T01:00:00Z"}
        ]"#;
        assert_eq!(
            parse_reviews(text).unwrap(),
            [review("a", "COMMENTED", ""), review("b", "APPROVED", "c2")]
        );
    }

    #[test]
    fn rejects_text_that_is_not_a_review_list() {
        let error = parse_reviews("{\"message\": \"Not Found\"}").unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
    }

    #[test]
    fn missing_gh_is_environment_error() {
        let pull = PullRequest {
            repository: "example-org/sample".to_owned(),
            number: 18,
        };
        let error = fetch("xtask-no-such-gh", Path::new("."), &pull).unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
        assert!(
            error.to_string().contains("install the GitHub CLI"),
            "{error}"
        );
    }

    fn pull() -> PullRequest {
        PullRequest {
            repository: "example-org/sample".to_owned(),
            number: 18,
        }
    }

    /// The `what` text of an environment error, or a panic on any other variant.
    fn environment_what(error: &HarnessError) -> &str {
        let HarnessError::Environment { what, .. } = error else {
            panic!("not an environment error: {error}");
        };
        what
    }

    /// A `gh` that starts but exits non-zero, as on a 403 or a 404, fails the read closed.
    /// `rustc` stands in for it: it refuses the `api` arguments and exits 1 on every platform.
    #[test]
    fn failing_gh_fails_the_read() {
        let fixture = crate::fixture::Fixture::new("failing_gh_fails_the_read");
        let error = fetch("rustc", fixture.root(), &pull()).unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
        let what = environment_what(&error);
        assert!(
            what.starts_with("`rustc api repos/example-org/sample/"),
            "{error}"
        );
        assert!(what.contains("` failed: "), "{error}");
        assert!(
            error.to_string().contains("set GH_TOKEN to a token"),
            "{error}"
        );
    }

    /// A path that a protected glob matches: each `*` run becomes one plain name.
    fn sample_of(glob: &str) -> String {
        glob.replace("**", "sample").replace('*', "sample")
    }

    #[test]
    fn shipped_code_owners_name_the_owner_of_every_protected_path() {
        let rules: toml::Table = SHIPPED_RULES.parse().unwrap();
        let globs = rules["protected"]["paths"].as_array().unwrap();
        assert_ne!(globs.as_slice(), []);
        let owners = CodeOwners::parse(SHIPPED_OWNERS);
        for glob in globs {
            let path = sample_of(glob.as_str().unwrap());
            assert_eq!(owners.owners_of(Path::new(&path)), ["malivix"], "{path}");
        }
    }

    /// Each core path of harness.md section 15.1 needs an owner, or `QM-108.core` on it could
    /// never be approved and every change to it would fail CI.
    #[test]
    fn shipped_code_owners_name_the_owner_of_every_core_path() {
        let owners = CodeOwners::parse(SHIPPED_OWNERS);
        assert_ne!(crate::checks::protected_diff::CORE_PATHS, [""; 0]);
        for glob in crate::checks::protected_diff::CORE_PATHS {
            let path = sample_of(glob);
            assert_eq!(owners.owners_of(Path::new(&path)), ["malivix"], "{path}");
        }
    }

    #[test]
    fn shipped_code_owners_cover_the_section_nine_extra_paths() {
        let owners = CodeOwners::parse(SHIPPED_OWNERS);
        for path in [
            "crates/a/tests/it.rs",
            "tests/it.rs",
            "crates/a/proptest-regressions/it.txt",
            "fuzz/corpus/target/seed",
            "crates/a/tests/snapshots/it.snap",
            "src/it.snap",
            "crates/a/tests/cmd/it.trycmd",
            "crates/a/tests/cmd/it.toml",
            "docs/decisions/0001-x.md",
        ] {
            assert_eq!(owners.owners_of(Path::new(path)), ["malivix"], "{path}");
        }
        assert_eq!(
            owners.owners_of(Path::new("crates/a/src/lib.rs")),
            Vec::<String>::new()
        );
    }

    #[test]
    fn code_owners_at_the_merge_base_return_the_owner() {
        let fixture = Fixture::new("code_owners_at_the_merge_base_return_the_owner");
        fixture.write(".github/CODEOWNERS", SHIPPED_OWNERS);
        fixture.git_init();
        let base = fixture.commit("base");
        let owners = code_owners(fixture.root(), &base).unwrap();
        assert_eq!(
            owners.owners_of(Path::new("harness/protected.toml")),
            ["malivix"]
        );
    }
}
