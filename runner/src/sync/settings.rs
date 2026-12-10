//! `.claude/settings.json`. `sync` owns `permissions.allow`, `permissions.ask`,
//! `permissions.deny` and takes out the hook groups that run a harness hook; every other key
//! and hook group stays as the project wrote it. A project's own deny rules go in `[agents]
//! own_deny` of `harness/project.toml`, where `init` puts those it finds; its other rules go in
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
    let mut root = object(PATH, inputs.current(PATH).as_deref().unwrap_or_default())?;
    let mut permissions =
        claude::permissions(inputs.policy, &inputs.packs(), inputs.default_branch());
    for rule in &inputs.project.agents.own_deny {
        if !permissions.deny.contains(rule) {
            permissions.deny.push(rule.clone());
        }
    }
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

/// The `permissions.<key>` rules of the settings file `text`.
#[must_use]
pub fn rules(text: &str, key: &str) -> Vec<String> {
    let parsed = object(PATH, text).unwrap_or_default();
    let list = parsed.get("permissions").and_then(|block| block.get(key));
    let list = list.and_then(Value::as_array).into_iter().flatten();
    list.filter_map(Value::as_str).map(str::to_owned).collect()
}

/// What `rendered` changes in the permissions of `current`, the file on disk: the tools agents
/// may now use without asking, the count of added rules and each removed one.
#[must_use]
pub fn notes(current: Option<&str>, rendered: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut added = Vec::new();
    let mut removed = Vec::new();
    for key in ["allow", "ask", "deny"] {
        let before = rules(current.unwrap_or_default(), key);
        let after = rules(rendered, key);
        let new: Vec<&str> = after
            .iter()
            .filter(|rule| !before.contains(rule))
            .map(String::as_str)
            .collect();
        let tools: Vec<&str> = new
            .iter()
            .copied()
            .filter(|rule| key == "allow" && !rule.contains('('))
            .collect();
        if !tools.is_empty() {
            out.push(format!(
                "{PATH}: agents may now use {} without asking, except what the deny rules name",
                tools.join(", ")
            ));
        }
        if !new.is_empty() {
            added.push(format!("{} {key}", new.len()));
        }
        let gone: Vec<&str> = before
            .iter()
            .filter(|rule| !after.contains(rule))
            .map(String::as_str)
            .collect();
        if !gone.is_empty() {
            removed.push(format!("{key} {}", gone.join(", ")));
        }
    }
    if !added.is_empty() {
        out.push(format!("{PATH}: added rules: {}", added.join(", ")));
    }
    if !removed.is_empty() {
        out.push(format!(
            "{PATH}: removed rules that harness/policy.toml does not give: {}. Put a deny rule to \
             keep in [agents] own_deny of harness/project.toml, any other in \
             .claude/settings.local.json",
            removed.join("; ")
        ));
    }
    out
}

/// `value` as two-space JSON with a final line break.
#[must_use]
pub fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

/// The JSON object `text` of the file `path`. A byte order mark is skipped, and a blank file
/// is an empty object.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when `text` is not a JSON object.
pub fn object(path: &str, text: &str) -> Result<Map<String, Value>, HarnessError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    serde_json::from_str(text).map_err(|error| HarnessError::Config {
        path: path.into(),
        line: u32::try_from(error.line()).ok(),
        message: "not a JSON object, which holds no comments; fix or remove it".to_owned(),
    })
}
