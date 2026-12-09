//! `.claude/settings.json`. `sync` owns `permissions.allow`, `permissions.ask`,
//! `permissions.deny` and takes out the hook groups that run a harness hook; every other key
//! and hook group stays as the project wrote it. A project's own permission rules go in
//! `.claude/settings.local.json`, which Claude Code merges.

use serde_json::{Map, Value};

use super::{Inputs, Output, hooks};
use crate::exit::HarnessError;
use crate::policy::claude;

/// The path of the file.
pub const PATH: &str = ".claude/settings.json";

/// The rendered settings file.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when the current file is not a JSON object.
pub fn render(inputs: &Inputs<'_>) -> Result<Output, HarnessError> {
    let mut root = match inputs.current(PATH) {
        Some(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => map,
            Ok(_) | Err(_) => return Err(not_json()),
        },
        None => Map::new(),
    };
    let permissions = claude::permissions(inputs.policy, &inputs.packs(), inputs.default_branch());
    let mut block = match root.remove("permissions") {
        Some(Value::Object(map)) => map,
        Some(_) | None => Map::new(),
    };
    for (key, list) in [
        ("allow", permissions.allow),
        ("ask", permissions.ask),
        ("deny", permissions.deny),
    ] {
        if list.is_empty() {
            block.remove(key);
        } else {
            block.insert(key.to_owned(), Value::from(list));
        }
    }
    root.insert("permissions".to_owned(), Value::Object(block));
    let kept = hooks::without_harness(root.get("hooks"), &inputs.project.project.runner);
    if kept.is_empty() {
        root.remove("hooks");
    } else {
        root.insert("hooks".to_owned(), Value::Object(kept));
    }
    Ok(Output {
        path: PATH.to_owned(),
        text: pretty(&Value::Object(root)),
        executable: false,
        whole: false,
    })
}

/// `value` as two-space JSON with a final line break.
#[must_use]
pub fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

fn not_json() -> HarnessError {
    HarnessError::Config {
        path: PATH.into(),
        line: None,
        message: "not a JSON object; fix or remove it, then run sync again".to_owned(),
    }
}
