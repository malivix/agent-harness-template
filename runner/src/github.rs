//! GitHub reads for the owner-approval checks ([harness.md section 15.2]).
//!
//! [`reviews`] and [`commit_statuses`] run `gh api` as a program with an argument list, with a
//! GET request only. The pull request comes from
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

mod status;
pub use status::Status;

mod workflow_run;
pub use workflow_run::WorkflowRun;

/// The GitHub CLI.
const GH: &str = "gh";
/// The code owners file, relative to the root.
pub const CODEOWNERS: &str = ".github/CODEOWNERS";
/// The context of the commit status that the `owner-approval` workflow sets when the owner
/// approves a pull request head (ruling R-87).
pub const OWNER_APPROVAL_CONTEXT: &str = "harness/owner-approval";
/// The login GitHub gives a status set with a workflow's `GITHUB_TOKEN`. Only a status by this
/// creator approves; one set with a personal token never does (ruling R-87).
pub const ACTIONS_BOT: &str = "github-actions[bot]";
/// The workflow file whose run alone may set the owner-approval status (ruling R-87).
pub const OWNER_APPROVAL_WORKFLOW: &str = ".github/workflows/owner-approval.yml";
/// The events of a genuine owner-approval run. `issue_comment` takes the workflow file from the
/// default branch and reports it as the run's branch; the label route on `pull_request_target`
/// was dropped (ruling R-87).
pub const OWNER_APPROVAL_EVENTS: &[&str] = &["issue_comment"];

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

/// The statuses of commit `sha` of the pull request's repository, oldest first, read with
/// `gh api --paginate` from `repos/{owner}/{repo}/commits/{sha}/statuses`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `gh` cannot start, when it fails, or when its
/// output is not the JSON of a status list.
pub fn commit_statuses(
    root: &Path,
    pull: &PullRequest,
    sha: &str,
) -> Result<Vec<Status>, HarnessError> {
    fetch_statuses(GH, root, pull, sha)
}

/// [`commit_statuses`] with the program named, so a test can name one that does not exist.
fn fetch_statuses(
    program: &str,
    root: &Path,
    pull: &PullRequest,
    sha: &str,
) -> Result<Vec<Status>, HarnessError> {
    let endpoint = format!(
        "repos/{}/commits/{sha}/statuses?per_page=100",
        pull.repository
    );
    parse_statuses(&get(program, root, &endpoint)?, sha)
}

/// The workflow run `id` of the pull request's repository, read from
/// `repos/{owner}/{repo}/actions/runs/{id}`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `gh` cannot start, when it fails, or when its
/// output is not the JSON of a workflow run.
pub fn workflow_run(root: &Path, pull: &PullRequest, id: u64) -> Result<WorkflowRun, HarnessError> {
    fetch_run(GH, root, pull, id)
}

/// [`workflow_run`] with the program named, so a test can name one that does not exist.
fn fetch_run(
    program: &str,
    root: &Path,
    pull: &PullRequest,
    id: u64,
) -> Result<WorkflowRun, HarnessError> {
    let endpoint = format!("repos/{}/actions/runs/{id}", pull.repository);
    parse_run(&get(program, root, &endpoint)?)
}

/// The run ID that a status `target_url` names: the digits after `/actions/runs/`, followed
/// by nothing, `/`, `?` or `#`. Any other link names no run.
#[must_use]
pub fn run_id(target_url: &str) -> Option<u64> {
    let (_, rest) = target_url.split_once("/actions/runs/")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let digits = &rest[..end];
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// True when `run` is a run of the owner-approval workflow file that GitHub took from the
/// default branch of `repository` (ruling R-87): its path is [`OWNER_APPROVAL_WORKFLOW`], its
/// event one of [`OWNER_APPROVAL_EVENTS`], its branch `default_branch` and its repository
/// `repository`. A workflow that a pushed branch adds runs on another event or branch, so its
/// status never approves.
#[must_use]
pub fn genuine_run(run: &WorkflowRun, repository: &str, default_branch: &str) -> bool {
    !default_branch.is_empty()
        && run.path == OWNER_APPROVAL_WORKFLOW
        && OWNER_APPROVAL_EVENTS.contains(&run.event.as_str())
        && run.head_branch == default_branch
        && run.repository.eq_ignore_ascii_case(repository)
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

#[derive(Deserialize)]
struct RawStatus {
    context: String,
    state: String,
    creator: Option<RawUser>,
    created_at: String,
    target_url: Option<String>,
}

#[derive(Deserialize)]
struct RawRun {
    path: String,
    event: String,
    head_branch: Option<String>,
    repository: RawRepository,
}

#[derive(Deserialize)]
struct RawRepository {
    full_name: String,
}

/// The workflow run in `text`, with the `@ref` suffix of its path taken off.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `text` is not a workflow run.
pub fn parse_run(text: &str) -> Result<WorkflowRun, HarnessError> {
    let run: RawRun = serde_json::from_str(text).map_err(|error| HarnessError::Environment {
        what: format!("the GitHub workflow run is not JSON this harness reads: {error}"),
        install: "check that `gh api` returns the workflow run of the approval status".to_owned(),
    })?;
    let path = run
        .path
        .split_once('@')
        .map_or(run.path.as_str(), |(path, _)| path);
    Ok(WorkflowRun {
        path: path.to_owned(),
        event: run.event,
        head_branch: run.head_branch.unwrap_or_default(),
        repository: run.repository.full_name,
    })
}

/// The statuses in `text`, the statuses of commit `sha`, oldest first by `created_at`. `text`
/// holds one JSON array, or the several arrays that `gh api --paginate` prints one after
/// another. The API lists newest first, so on a tie of times the one it lists first sorts last.
/// A status with no creator, a deleted account, keeps an empty creator.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `text` is not a list of commit statuses.
pub fn parse_statuses(text: &str, sha: &str) -> Result<Vec<Status>, HarnessError> {
    let mut raw = Vec::new();
    for page in serde_json::Deserializer::from_str(text).into_iter::<Vec<RawStatus>>() {
        raw.extend(page.map_err(|error| HarnessError::Environment {
            what: format!("the GitHub commit status list is not JSON this harness reads: {error}"),
            install: "check that `gh api` returns the head commit statuses".to_owned(),
        })?);
    }
    raw.reverse();
    raw.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(raw
        .into_iter()
        .map(|status| Status {
            context: status.context,
            state: status.state,
            creator: status.creator.map_or_default(|user| user.login),
            created_at: status.created_at,
            commit_sha: sha.to_owned(),
            target_url: status.target_url.unwrap_or_default(),
            run_verified: false,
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

    /// A recorded-shape commit status list, newest first as the API gives it: the
    /// owner-approval workflow's success, a status the owner's token set, and one of a deleted
    /// account.
    const STATUSES: &str = r#"[
        {"url": "https://api.github.com/repos/ghaaf-labs/nexo/statuses/4975e8098dd66033f7ce91b8c3d2222aacdc4da0", "id": 3, "state": "success", "description": "Approved by malivix via a /approve comment", "target_url": "https://github.com/ghaaf-labs/nexo/actions/runs/9", "context": "harness/owner-approval", "created_at": "2026-11-29T03:00:00Z", "updated_at": "2026-11-29T03:00:00Z", "creator": {"login": "github-actions[bot]", "type": "Bot"}},
        {"url": "https://api.github.com/repos/ghaaf-labs/nexo/statuses/4975e8098dd66033f7ce91b8c3d2222aacdc4da0", "id": 2, "state": "success", "description": "set by hand", "target_url": null, "context": "harness/owner-approval", "created_at": "2026-11-29T02:00:00Z", "updated_at": "2026-11-29T02:00:00Z", "creator": {"login": "malivix", "type": "User"}},
        {"url": "https://api.github.com/repos/ghaaf-labs/nexo/statuses/4975e8098dd66033f7ce91b8c3d2222aacdc4da0", "id": 1, "state": "pending", "description": null, "target_url": null, "context": "ci/other", "created_at": "2026-11-29T01:00:00Z", "updated_at": "2026-11-29T01:00:00Z", "creator": null}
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
    fn parses_recorded_statuses_oldest_first() {
        let sha = "4975e8098dd66033f7ce91b8c3d2222aacdc4da0";
        let status = |context: &str, state: &str, creator: &str, at: &str| Status {
            context: context.to_owned(),
            state: state.to_owned(),
            creator: creator.to_owned(),
            created_at: at.to_owned(),
            commit_sha: sha.to_owned(),
            target_url: String::new(),
            run_verified: false,
        };
        let mut bot = status(
            OWNER_APPROVAL_CONTEXT,
            "success",
            ACTIONS_BOT,
            "2026-11-29T03:00:00Z",
        );
        bot.target_url = "https://github.com/ghaaf-labs/nexo/actions/runs/9".to_owned();
        assert_eq!(
            parse_statuses(STATUSES, sha).unwrap(),
            [
                status("ci/other", "pending", "", "2026-11-29T01:00:00Z"),
                status(
                    OWNER_APPROVAL_CONTEXT,
                    "success",
                    "malivix",
                    "2026-11-29T02:00:00Z"
                ),
                bot,
            ]
        );
        let pages = format!("{STATUSES}[]");
        assert_eq!(parse_statuses(&pages, sha).unwrap().len(), 3);
    }

    /// A recorded-shape workflow run of the owner-approval workflow on an `issue_comment`.
    const RUN: &str = r#"{"id": 9, "name": "owner-approval", "path": ".github/workflows/owner-approval.yml@refs/heads/main", "event": "issue_comment", "head_branch": "main", "head_sha": "622ffd7d77a5562464d142b5c3e7e2a6dc47465d", "status": "completed", "repository": {"full_name": "ghaaf-labs/nexo"}}"#;

    fn genuine() -> WorkflowRun {
        WorkflowRun {
            path: OWNER_APPROVAL_WORKFLOW.to_owned(),
            event: "issue_comment".to_owned(),
            head_branch: "main".to_owned(),
            repository: "ghaaf-labs/nexo".to_owned(),
        }
    }

    #[test]
    fn parses_a_recorded_run_without_the_ref_suffix() {
        assert_eq!(parse_run(RUN).unwrap(), genuine());
        let error = parse_run("{\"message\": \"Not Found\"}").unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
        assert!(
            environment_what(&error).starts_with("the GitHub workflow run is not JSON"),
            "{error}"
        );
    }

    #[test]
    fn run_id_reads_only_an_actions_run_link() {
        assert_eq!(
            run_id("https://github.com/ghaaf-labs/nexo/actions/runs/123"),
            Some(123)
        );
        assert_eq!(
            run_id("https://github.com/o/r/actions/runs/7/attempts/2"),
            Some(7)
        );
        assert_eq!(
            run_id("https://github.com/o/r/actions/runs/7?check=1"),
            Some(7)
        );
        for garbled in [
            "",
            "https://github.com/o/r/pull/7",
            "https://github.com/o/r/actions/runs/",
            "https://github.com/o/r/actions/runs/abc",
            "https://github.com/o/r/actions/runs/7x",
            "https://github.com/o/r/actions/runs/-7",
            "https://github.com/o/r/actions/runs/99999999999999999999999",
        ] {
            assert_eq!(run_id(garbled), None, "{garbled}");
        }
    }

    #[test]
    fn planted_genuine_run_passes() {
        assert!(genuine_run(&genuine(), "ghaaf-labs/nexo", "main"));
        assert!(genuine_run(&genuine(), "GHAAF-labs/nexo", "main"));
    }

    /// The label route is gone (ruling R-87): a `pull_request_target` run, even one on the
    /// default branch, never approves.
    #[test]
    fn planted_pull_request_target_run_fails() {
        let label = WorkflowRun {
            event: "pull_request_target".to_owned(),
            ..genuine()
        };
        assert!(!genuine_run(&label, "ghaaf-labs/nexo", "main"));
    }

    /// A workflow that a pushed branch adds runs on its own event, path or branch, or in
    /// another repository: its status never approves.
    #[test]
    fn planted_forged_runs_fail() {
        let forged = [
            WorkflowRun {
                event: "push".to_owned(),
                ..genuine()
            },
            WorkflowRun {
                event: "pull_request".to_owned(),
                ..genuine()
            },
            WorkflowRun {
                event: "workflow_dispatch".to_owned(),
                ..genuine()
            },
            WorkflowRun {
                path: ".github/workflows/forge.yml".to_owned(),
                ..genuine()
            },
            WorkflowRun {
                head_branch: "feat/forge".to_owned(),
                ..genuine()
            },
            WorkflowRun {
                head_branch: String::new(),
                ..genuine()
            },
            WorkflowRun {
                repository: "someone/fork".to_owned(),
                ..genuine()
            },
        ];
        for run in &forged {
            assert!(!genuine_run(run, "ghaaf-labs/nexo", "main"), "{run:?}");
        }
        assert!(!genuine_run(&genuine(), "ghaaf-labs/nexo", ""));
    }

    /// Two statuses with the same time keep the API's newest-first meaning: the one listed
    /// first sorts last.
    #[test]
    fn a_tie_of_times_keeps_the_api_order_newest_last() {
        let text = r#"[
            {"context": "c", "state": "failure", "creator": {"login": "a"}, "created_at": "2026-11-29T01:00:00Z"},
            {"context": "c", "state": "success", "creator": {"login": "a"}, "created_at": "2026-11-29T01:00:00Z"}
        ]"#;
        let states: Vec<String> = parse_statuses(text, "abc")
            .unwrap()
            .into_iter()
            .map(|status| status.state)
            .collect();
        assert_eq!(states, ["success", "failure"]);
    }

    #[test]
    fn rejects_text_that_is_not_a_status_list() {
        let error = parse_statuses("{\"message\": \"Not Found\"}", "abc").unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
        assert!(
            environment_what(&error).starts_with("the GitHub commit status list is not JSON"),
            "{error}"
        );
    }

    #[test]
    fn missing_gh_fails_status_reads() {
        let error = fetch_statuses("xtask-no-such-gh", Path::new("."), &pull(), "abc").unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
        assert!(
            environment_what(&error).starts_with("`xtask-no-such-gh` did not run"),
            "{error}"
        );
    }

    /// A `gh` that starts but exits non-zero, as on a 403 or a 404, fails each read closed.
    /// `rustc` stands in for it: it refuses the `api` arguments and exits 1 on every platform.
    #[test]
    fn failing_gh_fails_every_read() {
        let fixture = crate::fixture::Fixture::new("failing_gh_fails_every_read");
        let root = fixture.root();
        let errors = [
            fetch("rustc", root, &pull()).unwrap_err(),
            fetch_statuses("rustc", root, &pull(), "abc").unwrap_err(),
            fetch_run("rustc", root, &pull(), 9).unwrap_err(),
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
