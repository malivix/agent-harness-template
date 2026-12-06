//! The owner-approval facts of a CI pull request run, read once before the steps run.

use std::ffi::OsString;
use std::path::Path;

use super::event_file::EventHeads;
use crate::checks::Approval;
use crate::exit::HarnessError;
use crate::git;
use crate::github::{self, CodeOwners, PullRequest, Status, WorkflowRun};

/// What the checkout must agree with: the `GITHUB_SHA` value and the text of the event file at
/// `GITHUB_EVENT_PATH`, `None` when it cannot be read.
pub(super) struct Checkout<'a> {
    pub(super) github_sha: Option<&'a str>,
    pub(super) event: Option<&'a str>,
}

/// The [`Approval`] of a `--ci` run on a pull request ref, else `None`.
///
/// The pull request comes from `GITHUB_REF` and `GITHUB_REPOSITORY` in `vars`. The code
/// owners come from `.github/CODEOWNERS` at the merge base, so a branch cannot add its own
/// approver. The head comes from [`head_of`]. With no merge base no path has an owner, and
/// nothing is approved. The statuses are those of the head commit, and none when the head is
/// unknown; the `owner-approval` workflow's status among them approves (ruling R-87) once
/// [`verify_runs`] has checked the run it names against `repository.default_branch` of the
/// event file.
///
/// # Errors
///
/// Returns the error of [`github::reviews`], [`github::commit_statuses`],
/// [`github::workflow_run`] or of git. So a failed read fails the run closed.
pub(super) fn read(
    root: &Path,
    vars: &[(OsString, OsString)],
    merge_base: Option<&str>,
    event: Option<&str>,
) -> Result<Option<Approval>, HarnessError> {
    let var = |wanted: &str| super::env_var(vars, wanted);
    let (Some(github_ref), Some(repository)) = (var("GITHUB_REF"), var("GITHUB_REPOSITORY")) else {
        return Ok(None);
    };
    let Some(pull) = PullRequest::from_ref(github_ref, repository) else {
        return Ok(None);
    };
    let reviews = github::reviews(root, &pull)?;
    let owners = match merge_base {
        Some(base) => github::code_owners(root, base)?,
        None => CodeOwners::default(),
    };
    let checkout = Checkout {
        github_sha: var("GITHUB_SHA"),
        event,
    };
    let head = head_of(root, &checkout)?;
    let mut statuses = match &head {
        Ok(sha) => github::commit_statuses(root, &pull, sha)?,
        Err(_) => Vec::new(),
    };
    let default_branch = super::event::default_branch(vars);
    verify_runs(
        &mut statuses,
        &pull.repository,
        default_branch.as_deref(),
        &mut |id| github::workflow_run(root, &pull, id),
    )?;
    Ok(Some(Approval {
        reviews,
        statuses,
        owners,
        head,
    }))
}

/// The [`Approval`] of a `--ci` run on a pull request ref when only `commits` reads it, else
/// `None`. The head comes from [`head_of`], from git and the event file. Nothing is read from
/// GitHub, so the reviews, the statuses and the code owners are empty.
/// So nothing is approved, and a GitHub outage cannot fail the run.
///
/// # Errors
///
/// Returns the error of git.
pub(super) fn read_head(
    root: &Path,
    vars: &[(OsString, OsString)],
    event: Option<&str>,
) -> Result<Option<Approval>, HarnessError> {
    let var = |wanted: &str| super::env_var(vars, wanted);
    let (Some(github_ref), Some(repository)) = (var("GITHUB_REF"), var("GITHUB_REPOSITORY")) else {
        return Ok(None);
    };
    if PullRequest::from_ref(github_ref, repository).is_none() {
        return Ok(None);
    }
    let checkout = Checkout {
        github_sha: var("GITHUB_SHA"),
        event,
    };
    Ok(Some(Approval {
        reviews: Vec::new(),
        statuses: Vec::new(),
        owners: CodeOwners::default(),
        head: head_of(root, &checkout)?,
    }))
}

/// Sets `run_verified` on each owner-approval status of [`github::ACTIONS_BOT`] whose
/// `target_url` names a workflow run ([`github::run_id`]) that `fetch` reads as a genuine run of
/// the owner-approval workflow in `repository` on `default_branch` ([`github::genuine_run`]).
/// A status with no such link, or a run with no default branch to compare, stays unverified,
/// so it approves nothing. Each run is read once.
///
/// # Errors
///
/// Returns the error of `fetch`, so a failed read fails the run closed.
pub(super) fn verify_runs(
    statuses: &mut [Status],
    repository: &str,
    default_branch: Option<&str>,
    fetch: &mut dyn FnMut(u64) -> Result<WorkflowRun, HarnessError>,
) -> Result<(), HarnessError> {
    let Some(default_branch) = default_branch else {
        return Ok(());
    };
    let mut seen: Vec<(u64, bool)> = Vec::new();
    for status in statuses.iter_mut().filter(|status| {
        status.context == github::OWNER_APPROVAL_CONTEXT
            && status.creator.eq_ignore_ascii_case(github::ACTIONS_BOT)
    }) {
        let Some(id) = github::run_id(&status.target_url) else {
            continue;
        };
        let known = seen
            .iter()
            .find(|(known, _)| *known == id)
            .map(|(_, genuine)| *genuine);
        let genuine = if let Some(genuine) = known {
            genuine
        } else {
            let genuine = github::genuine_run(&fetch(id)?, repository, default_branch);
            seen.push((id, genuine));
            genuine
        };
        status.run_verified = genuine;
    }
    Ok(())
}

/// The pull request head an approval must name, or why it is unknown.
///
/// The head is `pull_request.head.sha` of the event file. The checkout must be that run's:
/// `HEAD` equals `GITHUB_SHA`. When `HEAD` is a merge, GitHub's test merge, its second parent
/// must be the event head. Otherwise `HEAD` itself must be the event head. Any mismatch, or an
/// event file that is missing or not JSON of that shape, gives the reason, and nothing is
/// approved. So a merge the branch made of an approved commit does not pass.
///
/// # Errors
///
/// Returns the error of git.
pub(super) fn head_of(root: &Path, checkout: &Checkout<'_>) -> Result<Head, HarnessError> {
    let Some(text) = checkout.event else {
        return Ok(Err(
            "the event file at GITHUB_EVENT_PATH cannot be read".to_owned()
        ));
    };
    let Some(event_head) = EventHeads::parse(text).and_then(|heads| heads.sha) else {
        return Ok(Err(
            "the event file names no pull_request.head.sha".to_owned()
        ));
    };
    let head = git::commit_of(root, "HEAD")?;
    if head.is_none() || head.as_deref() != checkout.github_sha {
        return Ok(Err("the checked-out HEAD is not GITHUB_SHA".to_owned()));
    }
    Ok(match git::commit_of(root, "HEAD^2")? {
        Some(second) if second == event_head => Ok(event_head),
        Some(_) => {
            Err("the second parent of the merge HEAD is not the pull request head".to_owned())
        }
        None if head.as_deref() == Some(event_head.as_str()) => Ok(event_head),
        None => Err("the checked-out HEAD is not the pull request head".to_owned()),
    })
}

/// The head an approval must name, or why it is unknown.
pub(super) type Head = Result<String, String>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn vars(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
            .collect()
    }

    fn event(sha: &str) -> String {
        format!("{{\"pull_request\": {{\"number\": 7, \"head\": {{\"sha\": \"{sha}\"}}}}}}")
    }

    fn rev(fixture: &Fixture, name: &str) -> String {
        fixture.git(&["rev-parse", name]).trim().to_owned()
    }

    /// `main` with one commit and `feat/x` one commit ahead, then `into` checked out with a
    /// merge of `from`. Returns the fixture.
    fn merged(test: &str, into: &str, from: &str) -> Fixture {
        let fixture = Fixture::new(test);
        fixture.write("a.txt", "a\n");
        fixture.git_init();
        fixture.commit("base");
        fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
        fixture.write("b.txt", "b\n");
        fixture.commit("feat: b");
        fixture.git(&["switch", "--quiet", "main"]);
        fixture.write("c.txt", "c\n");
        fixture.commit("feat: c");
        fixture.git(&["switch", "--quiet", into]);
        fixture.git(&[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "merge",
            "--quiet",
            "--no-ff",
            "--no-edit",
            from,
        ]);
        fixture
    }

    /// The bot's owner-approval status linking run `id`.
    fn bot_status(target_url: &str) -> Status {
        Status {
            context: github::OWNER_APPROVAL_CONTEXT.to_owned(),
            state: "success".to_owned(),
            creator: github::ACTIONS_BOT.to_owned(),
            created_at: "2026-12-06T10:00:00Z".to_owned(),
            commit_sha: "abc".to_owned(),
            target_url: target_url.to_owned(),
            run_verified: false,
        }
    }

    fn genuine_run() -> WorkflowRun {
        WorkflowRun {
            path: github::OWNER_APPROVAL_WORKFLOW.to_owned(),
            event: "issue_comment".to_owned(),
            head_branch: "main".to_owned(),
            repository: "o/r".to_owned(),
        }
    }

    /// Whether the bot status linking `target_url` is verified when the API returns `run`.
    fn verified(target_url: &str, run: &WorkflowRun) -> bool {
        let mut statuses = [bot_status(target_url)];
        verify_runs(&mut statuses, "o/r", Some("main"), &mut |_| Ok(run.clone())).unwrap();
        statuses[0].run_verified
    }

    const RUN_URL: &str = "https://github.com/o/r/actions/runs/42";

    #[test]
    fn planted_genuine_run_verifies_the_status() {
        assert!(verified(RUN_URL, &genuine_run()));
    }

    #[test]
    fn planted_forged_runs_do_not_verify() {
        for run in [
            WorkflowRun {
                event: "push".to_owned(),
                ..genuine_run()
            },
            WorkflowRun {
                event: "pull_request_target".to_owned(),
                ..genuine_run()
            },
            WorkflowRun {
                path: ".github/workflows/x.yml".to_owned(),
                ..genuine_run()
            },
            WorkflowRun {
                head_branch: "feat/x".to_owned(),
                ..genuine_run()
            },
            WorkflowRun {
                repository: "other/r".to_owned(),
                ..genuine_run()
            },
        ] {
            assert!(!verified(RUN_URL, &run), "{run:?}");
        }
    }

    #[test]
    fn planted_missing_or_garbled_link_does_not_verify() {
        for url in [
            "",
            "https://github.com/o/r/pull/7",
            "https://github.com/o/r/actions/runs/x",
        ] {
            let mut statuses = [bot_status(url)];
            verify_runs(&mut statuses, "o/r", Some("main"), &mut |_| {
                panic!("no run to read for {url:?}")
            })
            .unwrap();
            assert!(!statuses[0].run_verified, "{url}");
        }
    }

    /// With no default branch to compare nothing is verified; another context or creator is
    /// never read; a failed read fails the run closed.
    #[test]
    fn no_branch_other_statuses_and_failed_reads() {
        let mut statuses = [bot_status(RUN_URL)];
        verify_runs(&mut statuses, "o/r", None, &mut |_| Ok(genuine_run())).unwrap();
        assert!(!statuses[0].run_verified);
        let mut others = [
            Status {
                creator: "owner".to_owned(),
                ..bot_status(RUN_URL)
            },
            Status {
                context: "ci/x".to_owned(),
                ..bot_status(RUN_URL)
            },
        ];
        verify_runs(&mut others, "o/r", Some("main"), &mut |_| panic!("read")).unwrap();
        assert!(others.iter().all(|status| !status.run_verified));
        let mut failing = [bot_status(RUN_URL)];
        let error = verify_runs(&mut failing, "o/r", Some("main"), &mut |_| {
            Err(HarnessError::Environment {
                what: "gh failed".to_owned(),
                install: "x".to_owned(),
            })
        })
        .unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
    }

    #[test]
    fn push_run_reads_no_approval() {
        let root = Path::new(".");
        assert_eq!(read(root, &vars(&[]), None, None).unwrap(), None);
        let push = vars(&[
            ("GITHUB_REF", "refs/heads/main"),
            ("GITHUB_REPOSITORY", "ghaaf-labs/nexo"),
        ]);
        assert_eq!(read(root, &push, None, None).unwrap(), None);
    }

    #[test]
    fn test_merge_head_is_event_head() {
        let fixture = merged("test_merge_head_is_event_head", "main", "feat/x");
        let tip = rev(&fixture, "feat/x");
        let merge = rev(&fixture, "HEAD");
        let text = event(&tip);
        let checkout = Checkout {
            github_sha: Some(&merge),
            event: Some(&text),
        };
        assert_eq!(head_of(fixture.root(), &checkout).unwrap(), Ok(tip.clone()));
        let wrong_sha = Checkout {
            github_sha: Some(&tip),
            event: Some(&text),
        };
        assert_eq!(
            head_of(fixture.root(), &wrong_sha).unwrap(),
            Err("the checked-out HEAD is not GITHUB_SHA".to_owned())
        );
    }

    #[test]
    fn branch_merge_of_approved_commit_gives_no_head() {
        let fixture = merged(
            "branch_merge_of_approved_commit_gives_no_head",
            "feat/x",
            "main",
        );
        let approved_earlier = rev(&fixture, "main");
        let head = rev(&fixture, "HEAD");
        let text = event(&head);
        let checkout = Checkout {
            github_sha: Some(&head),
            event: Some(&text),
        };
        assert_ne!(rev(&fixture, "HEAD^2"), head);
        assert_eq!(rev(&fixture, "HEAD^2"), approved_earlier);
        assert_eq!(
            head_of(fixture.root(), &checkout).unwrap(),
            Err("the second parent of the merge HEAD is not the pull request head".to_owned())
        );
    }

    #[test]
    fn event_with_other_head_gives_no_head() {
        let fixture = merged("event_with_other_head_gives_no_head", "main", "feat/x");
        let merge = rev(&fixture, "HEAD");
        let text = event("0000000000000000000000000000000000000000");
        let checkout = Checkout {
            github_sha: Some(&merge),
            event: Some(&text),
        };
        assert_eq!(
            head_of(fixture.root(), &checkout).unwrap(),
            Err("the second parent of the merge HEAD is not the pull request head".to_owned())
        );
    }

    #[test]
    fn missing_event_file_gives_no_head() {
        let fixture = merged("missing_event_file_gives_no_head", "main", "feat/x");
        let merge = rev(&fixture, "HEAD");
        let checkout = Checkout {
            github_sha: Some(&merge),
            event: None,
        };
        assert_eq!(
            head_of(fixture.root(), &checkout).unwrap(),
            Err("the event file at GITHUB_EVENT_PATH cannot be read".to_owned())
        );
        let not_json = Checkout {
            github_sha: Some(&merge),
            event: Some("not json"),
        };
        assert_eq!(
            head_of(fixture.root(), &not_json).unwrap(),
            Err("the event file names no pull_request.head.sha".to_owned())
        );
    }

    /// A pull request run of the merged fixture, with a repository that `gh` cannot read.
    fn pull_vars(sha: &str) -> Vec<(OsString, OsString)> {
        vars(&[
            ("GITHUB_REF", "refs/pull/7/merge"),
            ("GITHUB_REPOSITORY", "example-owner.invalid/no-such-repo"),
            ("GITHUB_SHA", sha),
        ])
    }

    #[test]
    fn head_only_read_gives_verified_head_without_github() {
        let fixture = merged("head_only_read_gives_verified_head", "main", "feat/x");
        let tip = rev(&fixture, "feat/x");
        let merge = rev(&fixture, "HEAD");
        let text = event(&tip);
        let expected = Approval {
            reviews: Vec::new(),
            statuses: Vec::new(),
            owners: CodeOwners::default(),
            head: Ok(tip),
        };
        assert_eq!(
            read_head(fixture.root(), &pull_vars(&merge), Some(&text)).unwrap(),
            Some(expected)
        );
    }

    #[test]
    fn head_only_read_of_branch_merge_gives_no_head() {
        let fixture = merged("head_only_read_of_branch_merge", "feat/x", "main");
        let head = rev(&fixture, "HEAD");
        let text = event(&head);
        let approval = read_head(fixture.root(), &pull_vars(&head), Some(&text))
            .unwrap()
            .expect("a pull request run reads the head");
        assert_eq!(
            approval.head,
            Err("the second parent of the merge HEAD is not the pull request head".to_owned())
        );
        assert_eq!(approval.reviews, Vec::new());
    }

    #[test]
    fn head_only_read_of_push_run_gives_none() {
        let push = vars(&[
            ("GITHUB_REF", "refs/heads/main"),
            ("GITHUB_REPOSITORY", "ghaaf-labs/nexo"),
        ]);
        assert_eq!(read_head(Path::new("."), &push, None).unwrap(), None);
        assert_eq!(read_head(Path::new("."), &vars(&[]), None).unwrap(), None);
    }
}
