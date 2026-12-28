//! The owner-approval facts of a CI pull request run, read once before the steps run.

use std::ffi::OsString;
use std::path::Path;

use super::event_file::EventHeads;
use crate::checks::Approval;
use crate::exit::HarnessError;
use crate::git;
use crate::github::{self, CodeOwners, PullRequest, Review};

/// What the checkout must agree with: the `GITHUB_SHA` value and the text of the event file at
/// `GITHUB_EVENT_PATH`, `None` when it cannot be read.
pub(super) struct Checkout<'a> {
    pub(super) github_sha: Option<&'a str>,
    pub(super) event: Option<&'a str>,
}

/// The [`Approval`] of a `--ci` run on a pull request ref, else `None`.
///
/// When GitHub does not answer, the run goes on: nothing is approved, and only a finding that needs
/// an approval fails.
///
/// The pull request comes from `GITHUB_REF` and `GITHUB_REPOSITORY` in `vars`. The code
/// owners come from `.github/CODEOWNERS` at the merge base, so a branch cannot add its own
/// approver. The head comes from [`head_of`]. With no merge base no path has an owner, and
/// nothing is approved. CI never reads approval comments or commit statuses.
///
/// # Errors
///
/// Returns the error of git.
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
    let checkout = Checkout {
        github_sha: var("GITHUB_SHA"),
        event,
    };
    with_reviews(root, merge_base, &checkout, github::reviews(root, &pull)).map(Some)
}

/// The approval facts beside the reviews that GitHub gave, or its error.
fn with_reviews(
    root: &Path,
    merge_base: Option<&str>,
    checkout: &Checkout<'_>,
    reviews: Result<Vec<Review>, HarnessError>,
) -> Result<Approval, HarnessError> {
    let (reviews, unread) = match reviews {
        Ok(reviews) => (reviews, None),
        Err(HarnessError::Environment { what, .. }) => {
            (Vec::new(), Some(format!("GitHub gave no reviews: {what}")))
        }
        Err(error) => return Err(error),
    };
    let owners = match merge_base {
        Some(base) => github::code_owners(root, base)?,
        None => CodeOwners::default(),
    };
    Ok(Approval {
        reviews,
        owners,
        head: head_of(root, checkout)?,
        unread,
        title: title_of(checkout.event),
    })
}

/// The [`Approval`] of a `--ci` run on a pull request ref when only `commits` reads it, else
/// `None`. The head comes from [`head_of`], from git and the event file. Nothing is read from
/// GitHub, so the reviews and the code owners are empty.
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
        owners: CodeOwners::default(),
        head: head_of(root, &checkout)?,
        unread: None,
        title: title_of(event),
    }))
}

fn title_of(event: Option<&str>) -> Option<String> {
    EventHeads::parse(event?)?.title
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
    let [head, second] = git::resolve_all(root, ["HEAD", "HEAD^2"])?;
    if head.is_none() || head.as_deref() != checkout.github_sha {
        return Ok(Err("the checked-out HEAD is not GITHUB_SHA".to_owned()));
    }
    Ok(match second {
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
        fixture.branch("feat/x");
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

    #[test]
    fn push_run_reads_no_approval() {
        let root = Path::new(".");
        assert_eq!(read(root, &vars(&[]), None, None).unwrap(), None);
        let push = vars(&[
            ("GITHUB_REF", "refs/heads/main"),
            ("GITHUB_REPOSITORY", "example-org/sample"),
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
            owners: CodeOwners::default(),
            head: Ok(tip),
            unread: None,
            title: None,
        };
        assert_eq!(
            read_head(fixture.root(), &pull_vars(&merge), Some(&text)).unwrap(),
            Some(expected)
        );
    }

    /// All checks ran for nothing when GitHub did not answer one request.
    #[test]
    fn an_outage_of_github_stops_no_run() {
        let fixture = merged("an_outage_of_github_stops_no_run", "main", "feat/x");
        let (tip, merge) = (rev(&fixture, "feat/x"), rev(&fixture, "HEAD"));
        let text = event(&tip);
        let checkout = Checkout {
            github_sha: Some(&merge),
            event: Some(&text),
        };
        let outage = Err(HarnessError::Environment {
            what: "`gh api` failed: HTTP 502".to_owned(),
            install: String::new(),
        });
        let given = with_reviews(fixture.root(), None, &checkout, outage).unwrap();
        assert_eq!(given.head, Ok(tip));
        assert_eq!(given.reviews, []);
        let why = "GitHub gave no reviews: `gh api` failed: HTTP 502";
        assert_eq!(given.unread.as_deref(), Some(why));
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
            ("GITHUB_REPOSITORY", "example-org/sample"),
        ]);
        assert_eq!(read_head(Path::new("."), &push, None).unwrap(), None);
        assert_eq!(read_head(Path::new("."), &vars(&[]), None).unwrap(), None);
    }
}
