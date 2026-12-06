//! GitHub reads for the owner-approval checks ([harness.md section 15.2]).
//!
//! [`reviews`], [`commit_comments`] and [`pull_request_author`] run `gh api` as a program with
//! an argument list, with a GET request only. The pull request comes from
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

mod comment;
pub use comment::Comment;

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
    parse_reviews(&get(program, root, &endpoint, Pages::All)?)
}

/// The comments on commit `sha` of the pull request's repository, oldest first, read with
/// `gh api --paginate` from `repos/{owner}/{repo}/commits/{sha}/comments`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `gh` cannot start, when it fails, or when its
/// output is not the JSON of a comment list.
pub fn commit_comments(
    root: &Path,
    pull: &PullRequest,
    sha: &str,
) -> Result<Vec<Comment>, HarnessError> {
    fetch_comments(GH, root, pull, sha)
}

/// [`commit_comments`] with the program named, so a test can name one that does not exist.
fn fetch_comments(
    program: &str,
    root: &Path,
    pull: &PullRequest,
    sha: &str,
) -> Result<Vec<Comment>, HarnessError> {
    let endpoint = format!(
        "repos/{}/commits/{sha}/comments?per_page=100",
        pull.repository
    );
    parse_comments(&get(program, root, &endpoint, Pages::All)?)
}

/// The login of the author of `pull`, the `user.login` of `repos/{owner}/{repo}/pulls/{n}`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `gh` cannot start, when it fails, or when its
/// output is not the JSON of a pull request with a user.
pub fn pull_request_author(root: &Path, pull: &PullRequest) -> Result<String, HarnessError> {
    fetch_author(GH, root, pull)
}

/// [`pull_request_author`] with the program named, so a test can name one that does not exist.
fn fetch_author(program: &str, root: &Path, pull: &PullRequest) -> Result<String, HarnessError> {
    let endpoint = format!("repos/{}/pulls/{}", pull.repository, pull.number);
    parse_pull_author(&get(program, root, &endpoint, Pages::One)?)
}

/// Whether a `gh api` read follows the next-page links.
#[derive(Clone, Copy)]
enum Pages {
    One,
    All,
}

/// The standard output of `gh api --method GET <endpoint>`, with `--paginate` for
/// [`Pages::All`].
fn get(program: &str, root: &Path, endpoint: &str, pages: Pages) -> Result<String, HarnessError> {
    let mut args = vec!["api"];
    if matches!(pages, Pages::All) {
        args.push("--paginate");
    }
    args.extend(["--method", "GET", endpoint]);
    let output = Command::new(program)
        .current_dir(root)
        .args(&args)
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

#[derive(Deserialize)]
struct RawComment {
    user: Option<RawUser>,
    body: String,
    commit_id: String,
}

#[derive(Deserialize)]
struct RawPull {
    user: Option<RawUser>,
}

/// The comments in `text`, in API order, which is oldest first. `text` holds one JSON array,
/// or the several arrays that `gh api --paginate` prints one after another. A comment with no
/// user, a deleted account, is left out.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `text` is not a list of commit comments.
pub fn parse_comments(text: &str) -> Result<Vec<Comment>, HarnessError> {
    let mut comments = Vec::new();
    for page in serde_json::Deserializer::from_str(text).into_iter::<Vec<RawComment>>() {
        let page = page.map_err(|error| HarnessError::Environment {
            what: format!("the GitHub commit comment list is not JSON this harness reads: {error}"),
            install: "check that `gh api` returns the head commit comments".to_owned(),
        })?;
        comments.extend(page.into_iter().filter_map(|comment| {
            Some(Comment {
                author: comment.user?.login,
                body: comment.body,
                commit_sha: comment.commit_id,
            })
        }));
    }
    Ok(comments)
}

/// The `user.login` of the pull request in `text`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `text` is not a pull request, or names no user.
pub fn parse_pull_author(text: &str) -> Result<String, HarnessError> {
    let no_author = |why: String| HarnessError::Environment {
        what: format!("the GitHub pull request names no author: {why}"),
        install: "check that `gh api` returns the pull request".to_owned(),
    };
    let pull: RawPull = serde_json::from_str(text).map_err(|error| no_author(error.to_string()))?;
    pull.user
        .map(|user| user.login)
        .ok_or_else(|| no_author("its user is null".to_owned()))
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
    const SHIPPED_OWNERS: &str = include_str!("../tests/data/nexo/.github/CODEOWNERS");
    const SHIPPED_RULES: &str = include_str!("../tests/data/nexo/harness/protected.toml");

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
                "622ffd7d77a5562464d142b5c3e7e2a6dc47465d"
            )]
        );
        let app = parse_reviews(APP_APPROVAL).unwrap();
        assert_eq!(app.len(), 2);
        assert_eq!(app[0].author, "ghaaf-nexo-agent[bot]");
        assert_eq!(app[0].state, "APPROVED");
        assert_eq!(app[1].state, "COMMENTED");
        assert_eq!(
            parse_reviews(OWNER_APPROVAL).unwrap(),
            [review(
                "malivix",
                "APPROVED",
                "4975e8098dd66033f7ce91b8c3d2222aacdc4da0"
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
            repository: "ghaaf-labs/nexo".to_owned(),
            number: 18,
        };
        let error = fetch("xtask-no-such-gh", Path::new("."), &pull).unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
        assert!(
            error.to_string().contains("install the GitHub CLI"),
            "{error}"
        );
    }

    /// A recorded-shape commit comment list: the owner's comment, an App's and a deleted
    /// account's.
    const COMMENTS: &str = r#"[
        {"id": 1, "user": {"login": "malivix", "type": "User"}, "body": "Approved-head: 4975e8098dd66033f7ce91b8c3d2222aacdc4da0\r\n", "commit_id": "4975e8098dd66033f7ce91b8c3d2222aacdc4da0", "path": null, "position": null, "line": null, "author_association": "OWNER", "created_at": "2026-11-29T01:00:00Z"},
        {"id": 2, "user": {"login": "ghaaf-nexo-agent[bot]", "type": "Bot"}, "body": "ok", "commit_id": "4975e8098dd66033f7ce91b8c3d2222aacdc4da0", "path": null, "position": null, "line": null, "author_association": "NONE", "created_at": "2026-11-29T02:00:00Z"},
        {"id": 3, "user": null, "body": "gone", "commit_id": "4975e8098dd66033f7ce91b8c3d2222aacdc4da0", "path": null, "position": null, "line": null, "author_association": "NONE", "created_at": "2026-11-29T03:00:00Z"}
    ]"#;

    fn pull() -> PullRequest {
        PullRequest {
            repository: "ghaaf-labs/nexo".to_owned(),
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

    #[test]
    fn parses_recorded_comments() {
        let sha = "4975e8098dd66033f7ce91b8c3d2222aacdc4da0";
        let comment = |author: &str, body: &str| Comment {
            author: author.to_owned(),
            body: body.to_owned(),
            commit_sha: sha.to_owned(),
        };
        assert_eq!(
            parse_comments(COMMENTS).unwrap(),
            [
                comment("malivix", &format!("Approved-head: {sha}\r\n")),
                comment("ghaaf-nexo-agent[bot]", "ok"),
            ]
        );
        let pages = format!("{COMMENTS}[]");
        assert_eq!(parse_comments(&pages).unwrap().len(), 2);
    }

    #[test]
    fn rejects_text_that_is_not_a_comment_list() {
        let error = parse_comments("{\"message\": \"Not Found\"}").unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
        assert!(
            environment_what(&error).starts_with("the GitHub commit comment list is not JSON"),
            "{error}"
        );
    }

    #[test]
    fn parses_pull_request_author() {
        let text = r#"{"number": 18, "user": {"login": "malivix"}, "head": {"sha": "abc"}}"#;
        assert_eq!(parse_pull_author(text).unwrap(), "malivix");
    }

    #[test]
    fn pull_request_with_no_user_is_environment_error() {
        for text in [
            r#"{"number": 18, "user": null}"#,
            r#"{"message": "Not Found"}"#,
            "not json",
        ] {
            let error = parse_pull_author(text).unwrap_err();
            assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
            assert!(
                environment_what(&error).starts_with("the GitHub pull request names no author"),
                "{text}: {error}"
            );
        }
    }

    #[test]
    fn missing_gh_fails_comment_reads() {
        let comments = fetch_comments("xtask-no-such-gh", Path::new("."), &pull(), "abc");
        let author = fetch_author("xtask-no-such-gh", Path::new("."), &pull());
        for error in [comments.unwrap_err(), author.unwrap_err()] {
            assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
            assert!(
                environment_what(&error).starts_with("`xtask-no-such-gh` did not run"),
                "{error}"
            );
        }
    }

    /// A `gh` that starts but exits non-zero, as on a 403 or a 404, fails each read closed.
    /// `rustc` stands in for it: it refuses the `api` arguments and exits 1 on every platform.
    #[test]
    fn failing_gh_fails_every_read() {
        let fixture = crate::fixture::Fixture::new("failing_gh_fails_every_read");
        let root = fixture.root();
        let errors = [
            fetch("rustc", root, &pull()).unwrap_err(),
            fetch_comments("rustc", root, &pull(), "abc").unwrap_err(),
            fetch_author("rustc", root, &pull()).unwrap_err(),
        ];
        for error in errors {
            assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
            let what = environment_what(&error);
            assert!(
                what.starts_with("`rustc api repos/ghaaf-labs/nexo/"),
                "{error}"
            );
            assert!(what.contains("` failed: "), "{error}");
            assert!(
                error.to_string().contains("set GH_TOKEN to a token"),
                "{error}"
            );
        }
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
