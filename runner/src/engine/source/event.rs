//! What a CI run says about its target. The rules are those of `commands/verify/event.rs`.

use std::io::Read as _;

use serde_json::Value;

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
        if !matches!(name.as_str(), "pull_request" | "pull_request_review") {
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
        // A pipe would never end.
        if !std::fs::metadata(&path).ok()?.is_file() {
            return None;
        }
        let mut reader = std::fs::File::open(path).ok()?.take(EVENT_BYTES);
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).ok()?;
        serde_json::from_slice(&bytes).ok()
    };
    read().unwrap_or(Value::Null)
}

fn value(event: &Value, place: &str) -> Option<String> {
    let found = event.pointer(place)?.as_str()?;
    (!found.is_empty()).then(|| found.to_owned())
}
