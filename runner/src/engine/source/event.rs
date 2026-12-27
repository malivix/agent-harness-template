//! What a CI run says about its target. The rules are those of `commands/verify/event.rs`, which
//! reads the event file with this module too.

use std::io::Read as _;
use std::path::Path;

use serde_json::Value;

/// The events that are about a pull request.
pub(crate) const PULL_REQUEST_EVENTS: &[&str] = &["pull_request", "pull_request_review"];

/// A larger event file is not read.
const EVENT_BYTES: u64 = 25 * 1024 * 1024;

/// A variable of the process. Tests give their own.
pub(super) type Vars<'a> = &'a dyn Fn(&str) -> Option<String>;

/// What the run is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Event {
    /// No CI run.
    None,
    /// A pull request into this branch. `None` when the run does not name it.
    Request(Option<String>),
    /// A pull request, and the checkout is the merge that GitHub made for it.
    Preview(Preview),
    /// Another run, with the default branch when the run names it.
    Other(Option<String>),
}

/// The merge of a pull request: its commit, its first parent and its second one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Preview {
    pub(super) branch: String,
    pub(super) merge: String,
    pub(super) base: String,
    pub(super) head: String,
}

impl Event {
    pub(super) fn read(vars: Vars<'_>) -> Self {
        let Some(name) = text(vars, "GITHUB_EVENT_NAME") else {
            return Self::None;
        };
        let reference = text(vars, "GITHUB_REF").unwrap_or_default();
        if !PULL_REQUEST_EVENTS.contains(&name.as_str()) {
            let branch = if name == "schedule" {
                reference.strip_prefix("refs/heads/").map(str::to_owned)
            } else {
                value(&file(vars), "/repository/default_branch")
            };
            return Self::Other(branch);
        }
        let branch = text(vars, "GITHUB_BASE_REF");
        if !(reference.starts_with("refs/pull/") && reference.ends_with("/merge")) {
            return Self::Request(branch.or_else(|| value(&file(vars), "/pull_request/base/ref")));
        }
        Self::preview(vars, branch.as_deref()).unwrap_or(Self::Request(None))
    }

    /// `None` when a part is missing or the names do not agree.
    fn preview(vars: Vars<'_>, branch: Option<&str>) -> Option<Self> {
        let event = file(vars);
        let named = value(&event, "/pull_request/base/ref")?;
        let agrees = branch.is_none_or(|branch| branch == named);
        let preview = Preview {
            branch: named,
            merge: text(vars, "GITHUB_SHA")?,
            base: value(&event, "/pull_request/base/sha")?,
            head: value(&event, "/pull_request/head/sha")?,
        };
        agrees.then_some(Self::Preview(preview))
    }
}

fn text(vars: Vars<'_>, name: &str) -> Option<String> {
    vars(name).filter(|value| !value.is_empty())
}

/// The event file. Null when it is missing, too large or not JSON.
fn file(vars: Vars<'_>) -> Value {
    let read = || {
        let path = text(vars, "GITHUB_EVENT_PATH")?;
        serde_json::from_str(&event_file(Path::new(&path)).ok()?).ok()
    };
    read().unwrap_or(Value::Null)
}

/// The text of an event file, or why it is not read. A file that grows is not read further than
/// one byte past the limit.
pub(crate) fn event_file(path: &Path) -> Result<String, String> {
    let said = |error: std::io::Error| error.kind().to_string();
    let too_large = || Err("event exceeds 25 MiB".to_owned());
    let info = path.metadata().map_err(said)?;
    // A pipe would never end.
    if !info.is_file() {
        return Err("expected a regular file".to_owned());
    }
    if info.len() > EVENT_BYTES {
        return too_large();
    }
    let file = std::fs::File::open(path).map_err(said)?;
    let mut text = String::new();
    let mut reader = file.take(EVENT_BYTES + 1);
    reader.read_to_string(&mut text).map_err(said)?;
    if reader.limit() == 0 {
        return too_large();
    }
    Ok(text)
}

fn value(event: &Value, place: &str) -> Option<String> {
    let found = event.pointer(place)?.as_str()?;
    (!found.is_empty()).then(|| found.to_owned())
}
