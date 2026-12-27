//! The text of the task that a change is for.

mod given;

pub use given::Task;

use std::io::ErrorKind;
use std::path::Path;

use serde_json::Value;

use crate::engine::{PULL_REQUEST_EVENTS, event_file};
use crate::exit::HarnessError;

/// Where an agent or a person writes the task. It is no part of the change.
const FILE: &str = ".harness/task.md";

/// The task of the change at `root`, or `None` when nobody gave one: the file `.harness/task.md`,
/// else the title and text of the pull request in CI.
///
/// # Errors
///
/// When it is there and cannot be read.
pub fn task(root: &Path) -> Result<Option<Task>, HarnessError> {
    task_with(root, &|name| std::env::var(name).ok())
}

/// [`task`] with the variables of a CI run.
fn task_with(
    root: &Path,
    vars: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<Task>, HarnessError> {
    let own = match event_file(&root.join(FILE)) {
        Ok(text) => Some(text),
        Err(_) if is_absent(&root.join(FILE))? => None,
        Err(why) => return Err(unreadable(FILE, &why)),
    };
    if let Some(text) = own.filter(|text| !text.trim().is_empty()) {
        return Ok(Some(Task {
            text,
            source: FILE.to_owned(),
        }));
    }
    let name = vars("GITHUB_EVENT_NAME").unwrap_or_default();
    let path = vars("GITHUB_EVENT_PATH").filter(|path| !path.is_empty());
    let Some(path) = path.filter(|_| PULL_REQUEST_EVENTS.contains(&name.as_str())) else {
        return Ok(None);
    };
    let json = event_file(Path::new(&path)).map_err(|why| unreadable("the event file", &why))?;
    let event: Value = serde_json::from_str(&json)
        .map_err(|error| unreadable("the event file", &error.to_string()))?;
    let part = |place: &str| event.pointer(place).and_then(Value::as_str);
    let parts = ["/pull_request/title", "/pull_request/body"].map(part);
    let parts: Vec<&str> = parts.into_iter().flatten().map(str::trim).collect();
    let text = parts.join("\n\n").trim().to_owned();
    Ok((!text.is_empty()).then(|| Task {
        text,
        source: "the pull request".to_owned(),
    }))
}

fn is_absent(path: &Path) -> Result<bool, HarnessError> {
    match path.symlink_metadata() {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(true),
        Err(error) => Err(unreadable(FILE, &error.to_string())),
    }
}

fn unreadable(what: &str, why: &str) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot read the task from {what}: {why}"),
        install: "repair or remove the file".to_owned(),
    }
}

#[cfg(test)]
mod tests;
