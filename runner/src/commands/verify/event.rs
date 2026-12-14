//! The CI event facts that `verify` reads from its variables and the event file.
//!
//! GitHub sets `GITHUB_BASE_REF` on a `pull_request` event only. A `pull_request_review`
//! event carries the same pull request object in the event file at `GITHUB_EVENT_PATH`, so
//! its base branch is `pull_request.base.ref` there.
//!
//! A `push` or `schedule` run has no base branch, and `actions/checkout` sets no
//! `refs/remotes/origin/HEAD`. GitHub writes the default branch name for those runs: a push
//! event file holds `repository.default_branch`, and on a `schedule` event `GITHUB_REF` is
//! the default branch. Both come from GitHub, not from the checked-out tree.

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;

use crate::exit::HarnessError;

const EVENT_BYTES: u64 = 25 * 1024 * 1024;

fn event_error(reason: &str) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot read the GitHub event ({reason})"),
        install: "use a regular GITHUB_EVENT_PATH file of at most 25 MiB".to_owned(),
    }
}

/// Read at most one byte past the limit, including when a file grows.
pub(super) fn read(vars: &[(OsString, OsString)]) -> Result<String, HarnessError> {
    let path = var(vars, "GITHUB_EVENT_PATH").ok_or_else(|| event_error("missing path"))?;
    let read_error = |error: std::io::Error| event_error(&error.kind().to_string());
    let info = Path::new(path).metadata().map_err(read_error)?;
    if !info.is_file() {
        return Err(event_error("expected a regular file"));
    }
    if info.len() > EVENT_BYTES {
        return Err(event_error("event exceeds 25 MiB"));
    }
    let file = std::fs::File::open(path).map_err(read_error)?;
    let mut text = String::new();
    let mut reader = file.take(EVENT_BYTES + 1);
    reader.read_to_string(&mut text).map_err(read_error)?;
    if reader.limit() == 0 {
        return Err(event_error("event exceeds 25 MiB"));
    }
    Ok(text)
}

/// The events that run the pull request path of `verify --ci`.
pub(super) const PULL_REQUEST_EVENTS: &[&str] = &["pull_request", "pull_request_review"];

/// The part of the event file that names the base branch.
#[derive(Deserialize)]
struct Event {
    pull_request: EventPull,
}

#[derive(Deserialize)]
struct EventPull {
    base: EventBase,
}

#[derive(Deserialize)]
struct EventBase {
    #[serde(rename = "ref")]
    name: String,
}

/// The part of a push event file that names the default branch.
#[derive(Deserialize)]
struct RepoEvent {
    repository: EventRepository,
}

#[derive(Deserialize)]
struct EventRepository {
    default_branch: String,
}

/// The value of the variable `name` in `vars`, when it is UTF-8.
pub(super) fn var<'a>(vars: &'a [(OsString, OsString)], name: &str) -> Option<&'a str> {
    vars.iter()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| value.to_str())
}

/// True when `GITHUB_EVENT_NAME` names a pull request event.
pub(super) fn is_pull_request(vars: &[(OsString, OsString)]) -> bool {
    var(vars, "GITHUB_EVENT_NAME").is_some_and(|name| PULL_REQUEST_EVENTS.contains(&name))
}

/// The base branch of a pull request run: `GITHUB_BASE_REF` when it is set, else
/// `pull_request.base.ref` of the event file. `None` when neither gives a name.
pub(super) fn base_ref(vars: &[(OsString, OsString)]) -> Option<String> {
    if let Some(name) = var(vars, "GITHUB_BASE_REF").filter(|name| !name.is_empty()) {
        return Some(name.to_owned());
    }
    let text = read(vars).ok()?;
    base_ref_in(&text)
}

/// `pull_request.base.ref` of the event file text, when it is there and not empty.
fn base_ref_in(text: &str) -> Option<String> {
    let event: Event = serde_json::from_str(text).ok()?;
    let name = event.pull_request.base.name;
    (!name.is_empty()).then_some(name)
}

/// The default branch GitHub names for a CI run that is no pull request: `GITHUB_REF` on a
/// `schedule` event, else `repository.default_branch` of the event file. `None` when neither
/// gives a name.
pub(super) fn default_branch(vars: &[(OsString, OsString)]) -> Option<String> {
    if var(vars, "GITHUB_EVENT_NAME") == Some("schedule") {
        return var(vars, "GITHUB_REF")
            .and_then(|name| name.strip_prefix("refs/heads/"))
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
    }
    let text = read(vars).ok()?;
    default_branch_in(&text)
}

/// `repository.default_branch` of the event file text, when it is there and not empty.
fn default_branch_in(text: &str) -> Option<String> {
    let event: RepoEvent = serde_json::from_str(text).ok()?;
    let name = event.repository.default_branch;
    (!name.is_empty()).then_some(name)
}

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

    const REVIEW: &str = "{\"action\": \"submitted\", \"pull_request\": {\"head\": \
                          {\"sha\": \"abc\", \"ref\": \"feat/x\"}, \"base\": {\"ref\": \"main\"}}}";

    #[test]
    fn base_ref_variable_wins() {
        let fixture = Fixture::new("base_ref_variable_wins");
        fixture.write("event.json", &REVIEW.replace("main", "trunk"));
        let path = fixture.root().join("event.json");
        let both = vars(&[
            ("GITHUB_BASE_REF", "main"),
            ("GITHUB_EVENT_PATH", path.to_str().unwrap()),
        ]);
        assert_eq!(base_ref(&both).as_deref(), Some("main"));
    }

    #[test]
    fn review_event_reads_base_ref_from_the_event_file() {
        let fixture = Fixture::new("review_event_reads_base_ref_from_the_event_file");
        fixture.write("event.json", REVIEW);
        let path = fixture.root().join("event.json");
        let review = vars(&[
            ("GITHUB_EVENT_NAME", "pull_request_review"),
            ("GITHUB_BASE_REF", ""),
            ("GITHUB_EVENT_PATH", path.to_str().unwrap()),
        ]);
        assert!(is_pull_request(&review));
        assert_eq!(base_ref(&review).as_deref(), Some("main"));
    }

    #[test]
    fn missing_base_ref_gives_none() {
        assert_eq!(base_ref(&vars(&[])), None);
        assert_eq!(
            base_ref(&vars(&[("GITHUB_EVENT_PATH", "/nonexistent/event.json")])),
            None
        );
        assert_eq!(base_ref_in("not json"), None);
        assert_eq!(
            base_ref_in("{\"pull_request\": {\"base\": {\"ref\": \"\"}}}"),
            None
        );
        assert!(!is_pull_request(&vars(&[("GITHUB_EVENT_NAME", "push")])));
    }

    #[test]
    fn schedule_names_the_default_branch_in_github_ref() {
        let schedule = vars(&[
            ("GITHUB_EVENT_NAME", "schedule"),
            ("GITHUB_REF", "refs/heads/trunk"),
        ]);
        assert_eq!(default_branch(&schedule).as_deref(), Some("trunk"));
        let tag = vars(&[
            ("GITHUB_EVENT_NAME", "schedule"),
            ("GITHUB_REF", "refs/tags/v1"),
        ]);
        assert_eq!(default_branch(&tag), None);
    }

    #[test]
    fn push_reads_the_default_branch_from_the_event_file() {
        let fixture = Fixture::new("push_reads_the_default_branch_from_the_event_file");
        fixture.write(
            "event.json",
            "{\"ref\": \"refs/heads/feat/x\", \"repository\": {\"default_branch\": \"main\"}}",
        );
        let path = fixture.root().join("event.json");
        let push = vars(&[
            ("GITHUB_EVENT_NAME", "push"),
            ("GITHUB_REF", "refs/heads/feat/x"),
            ("GITHUB_EVENT_PATH", path.to_str().unwrap()),
        ]);
        assert_eq!(default_branch(&push).as_deref(), Some("main"));
        assert_eq!(
            default_branch(&vars(&[("GITHUB_EVENT_NAME", "push")])),
            None
        );
        assert_eq!(default_branch_in("{\"repository\": {}}"), None);
        assert_eq!(
            default_branch_in("{\"repository\": {\"default_branch\": \"\"}}"),
            None
        );
    }
}
