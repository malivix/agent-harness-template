//! Agent hooks and git hooks.
//!
//! The harness ships no agent hook (ruling R-92): a hook in the agent's turn blocked or slowed
//! it and showed no benefit. `sync` takes out the harness hooks an earlier version wrote
//! and leaves the project's own.

use serde_json::{Map, Value};

use super::{Inputs, Output};

/// True when `hook` runs a harness hook, so `sync` owns it.
fn is_harness_hook(hook: &Value, runner: &str) -> bool {
    hook.get("command")
        .and_then(Value::as_str)
        .is_some_and(|command| {
            command.contains(&format!("{runner} hook ")) || command.contains("cargo xtask hook ")
        })
}

/// `group` with every harness hook dropped. `None` when that leaves it empty.
fn own_part(group: &Value, runner: &str) -> Option<Value> {
    let mut group = group.clone();
    if let Some(Value::Array(hooks)) = group.get_mut("hooks") {
        let before = hooks.len();
        hooks.retain(|hook| !is_harness_hook(hook, runner));
        if hooks.is_empty() && before > 0 {
            return None;
        }
    }
    Some(group)
}

/// `current` hooks with every harness hook dropped: the project's own hooks stay.
#[must_use]
pub fn without_harness(current: Option<&Value>, runner: &str) -> Map<String, Value> {
    let mut out: Map<String, Value> = Map::new();
    if let Some(Value::Object(events)) = current {
        for (event, groups) in events {
            let kept: Vec<Value> = groups.as_array().map_or_else(Vec::new, |list| {
                list.iter()
                    .filter_map(|group| own_part(group, runner))
                    .collect()
            });
            if !kept.is_empty() {
                out.insert(event.clone(), Value::Array(kept));
            }
        }
    }
    out
}

/// `.githooks/pre-commit` and `commit-msg`, each three lines that call the runner.
#[must_use]
pub fn git_hooks(inputs: &Inputs<'_>) -> Vec<Output> {
    let runner = &inputs.project.project.runner;
    let folder = &inputs.project.git.hooks_path;
    let body = |name: &str| match name {
        "pre-commit" => Some(format!("exec {runner} verify fast --staged --pre-commit")),
        "commit-msg" => Some(format!("exec {runner} commit-msg \"$1\"")),
        _ => None,
    };
    inputs
        .project
        .git
        .hooks
        .iter()
        .filter_map(|name| {
            body(name).map(|line| Output {
                path: format!("{folder}/{name}"),
                text: format!("#!/bin/sh\nset -eu\n{line}\n"),
                executable: true,
                whole: true,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// An upgrade takes out what an earlier version wrote and keeps the project's own hooks.
    #[test]
    fn only_the_projects_own_hooks_stay() {
        let own = json!({"hooks": [{"type": "command", "command": "./notify.sh"}]});
        let harness = |command: &str| json!({"matcher": "Bash", "hooks": [{"type": "command", "command": command}]});
        let mixed = json!({"matcher": "Edit", "hooks": [
            {"type": "command", "command": "harness hook format"},
            {"type": "command", "command": "./mine.sh"},
        ]});
        let mine =
            json!({"matcher": "Edit", "hooks": [{"type": "command", "command": "./mine.sh"}]});
        let current = json!({
            "PreToolUse": [harness("cd \"$(git rev-parse)/..\" && harness hook policy")],
            "PostToolUse": [harness("cargo xtask hook lint"), mixed, own],
        });
        assert_eq!(
            Value::Object(without_harness(Some(&current), "harness")),
            json!({"PostToolUse": [mine, own]})
        );
        assert!(without_harness(None, "harness").is_empty());
    }
}
