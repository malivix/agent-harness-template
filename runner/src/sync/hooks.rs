//! The agent hooks both agents get (harness.md section 5), and the git hooks.
//!
//! | Hook | Claude Code | Codex |
//! | --- | --- | --- |
//! | `policy` | `PreToolUse` `Bash` and `Edit\|Write\|MultiEdit\|NotebookEdit` | `PreToolUse` `^Bash$` and `^(apply_patch\|Edit\|Write)$` |
//! | `format` | `PostToolUse` `Edit\|Write\|MultiEdit\|NotebookEdit` | `PostToolUse` `^(apply_patch\|Edit\|Write)$` |
//! | `lint` | `PostToolUse` `Edit\|Write\|MultiEdit`, 120 s | `PostToolUse` `^(apply_patch\|Edit\|Write)$`, 120 s |
//! | `test-runs` | `PostToolUse` and `PostToolUseFailure` `Bash`, one `if` per test command | `PostToolUse` `^Bash$`; the hook filters the command |
//! | `doctor` | `SessionStart` `startup` | `SessionStart` `startup` |
//! | `pinned` | `SessionStart` `compact` | `PostCompact` |
//!
//! The source harness gave Codex no `test-runs` hook and Claude no `pinned` hook, and neither
//! had a policy hook; each agent now gets all six.

use serde_json::{Map, Value, json};

use super::{Inputs, Output, hook_command};

/// One hook command under an event and a matcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The event name.
    pub event: &'static str,
    /// The matcher, when the event takes one.
    pub matcher: Option<&'static str>,
    /// The hook name of `harness hook <name>`.
    pub name: &'static str,
    /// Claude Code's `if` filter.
    pub filter: Option<String>,
    /// The time limit in seconds.
    pub timeout: Option<u64>,
}

const fn entry(event: &'static str, matcher: Option<&'static str>, name: &'static str) -> Entry {
    Entry {
        event,
        matcher,
        name,
        filter: None,
        timeout: None,
    }
}

/// The hook entries of Claude Code.
#[must_use]
pub fn claude(inputs: &Inputs<'_>) -> Vec<Entry> {
    let mut out = vec![
        entry("PreToolUse", Some("Bash"), "policy"),
        entry(
            "PreToolUse",
            Some("Edit|Write|MultiEdit|NotebookEdit"),
            "policy",
        ),
    ];
    out.push(entry(
        "PostToolUse",
        Some("Edit|Write|MultiEdit|NotebookEdit"),
        "format",
    ));
    out.push(Entry {
        timeout: Some(120),
        ..entry("PostToolUse", Some("Edit|Write|MultiEdit"), "lint")
    });
    for event in ["PostToolUse", "PostToolUseFailure"] {
        for command in &inputs.project.hooks.test_commands {
            out.push(Entry {
                filter: Some(format!("Bash({command} *)")),
                ..entry(event, Some("Bash"), "test-runs")
            });
        }
    }
    out.push(entry("SessionStart", Some("startup"), "doctor"));
    out.push(entry("SessionStart", Some("compact"), "pinned"));
    out
}

/// The hook entries of Codex.
#[must_use]
pub fn codex(inputs: &Inputs<'_>) -> Vec<Entry> {
    let edits = Some("^(apply_patch|Edit|Write)$");
    let mut out = vec![
        entry("PreToolUse", Some("^Bash$"), "policy"),
        entry("PreToolUse", edits, "policy"),
    ];
    out.push(entry("PostToolUse", edits, "format"));
    out.push(Entry {
        timeout: Some(120),
        ..entry("PostToolUse", edits, "lint")
    });
    if !inputs.project.hooks.test_commands.is_empty() {
        out.push(entry("PostToolUse", Some("^Bash$"), "test-runs"));
    }
    out.push(entry("PostCompact", None, "pinned"));
    out.push(entry("SessionStart", Some("startup"), "doctor"));
    out
}

/// The `hooks` object of `entries`: per event, one group per matcher in first-seen order.
#[must_use]
pub fn to_json(inputs: &Inputs<'_>, entries: &[Entry]) -> Map<String, Value> {
    let mut events: Map<String, Value> = Map::new();
    for item in entries {
        let mut hook = Map::new();
        hook.insert("type".to_owned(), json!("command"));
        if let Some(filter) = &item.filter {
            hook.insert("if".to_owned(), json!(filter));
        }
        hook.insert("command".to_owned(), json!(hook_command(inputs, item.name)));
        if let Some(timeout) = item.timeout {
            hook.insert("timeout".to_owned(), json!(timeout));
        }
        let groups = events
            .entry(item.event.to_owned())
            .or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(groups) = groups else {
            continue;
        };
        let matcher = item.matcher.map(Value::from);
        let same = groups.iter_mut().find(|group| {
            group.get("matcher") == matcher.as_ref() && group.get("matcher").is_some()
        });
        let hook = Value::Object(hook);
        match same
            .and_then(|group| group.get_mut("hooks"))
            .and_then(Value::as_array_mut)
        {
            Some(list) if item.name == "test-runs" => list.push(hook),
            _ => {
                let mut group = Map::new();
                if let Some(matcher) = matcher {
                    group.insert("matcher".to_owned(), matcher);
                }
                group.insert("hooks".to_owned(), Value::Array(vec![hook]));
                groups.push(Value::Object(group));
            }
        }
    }
    events
}

/// True when a hook group runs a harness hook, so `sync` owns it.
fn is_harness_group(group: &Value, runner: &str) -> bool {
    let marker = format!("{runner} hook ");
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hooks| {
            hooks.iter().any(|hook| {
                hook.get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|command| {
                        command.contains(&marker) || command.contains("cargo xtask hook ")
                    })
            })
        })
}

/// `current` hooks with every harness group dropped and the `generated` groups added: the
/// project's own hook groups stay, before the harness's.
#[must_use]
pub fn merge(current: Option<&Value>, generated: Map<String, Value>, runner: &str) -> Value {
    let mut out: Map<String, Value> = Map::new();
    if let Some(Value::Object(events)) = current {
        for (event, groups) in events {
            let kept: Vec<Value> = groups.as_array().map_or_else(Vec::new, |list| {
                list.iter()
                    .filter(|group| !is_harness_group(group, runner))
                    .cloned()
                    .collect()
            });
            if !kept.is_empty() {
                out.insert(event.clone(), Value::Array(kept));
            }
        }
    }
    for (event, groups) in generated {
        let Value::Array(groups) = groups else {
            continue;
        };
        let slot = out.entry(event).or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(list) = slot {
            list.extend(groups);
        }
    }
    Value::Object(out)
}

/// `.githooks/pre-commit` and `commit-msg`, each three lines that call the runner.
#[must_use]
pub fn git_hooks(inputs: &Inputs<'_>) -> Vec<Output> {
    let runner = &inputs.project.project.runner;
    let folder = &inputs.project.git.hooks_path;
    let body = |name: &str| match name {
        "pre-commit" => Some(format!("exec {runner} verify fast --staged")),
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
    use super::*;
    use crate::config::project::Project;
    use crate::fixture::Fixture;
    use crate::policy::Policy;

    const POLICY: &str = include_str!("../../../template/harness/policy.toml");

    /// Whether Claude and Codex send edits to the policy hook under `policy`.
    fn edit_policy_matchers(root: &std::path::Path, policy: &str) -> (bool, bool) {
        let project = Project::default();
        let policy = Policy::parse(policy, std::path::Path::new(crate::policy::FILE)).unwrap();
        let raw = toml::Table::new();
        let inputs = Inputs {
            root,
            project: &project,
            raw: &raw,
            policy: &policy,
            git: false,
        };
        let edit_policy = |entries: Vec<Entry>, matcher: &str| {
            entries.iter().any(|item| {
                item.event == "PreToolUse" && item.name == "policy" && item.matcher == Some(matcher)
            })
        };
        (
            edit_policy(claude(&inputs), "Edit|Write|MultiEdit|NotebookEdit"),
            edit_policy(codex(&inputs), "^(apply_patch|Edit|Write)$"),
        )
    }

    /// Every project sends edits to the policy hook, whatever its policy says: the runner's
    /// protected-file floor applies in every layout, inside a workspace and in a lone clone.
    #[test]
    fn edits_always_go_to_the_policy_hook() {
        let root = Fixture::new("sync_hooks_multi_repo");
        root.write(crate::workspace::FILE, "[[repo]]\npath = \"repo-a\"\n");
        root.write("repo-a/harness/project.toml", "version = 1\n");
        let alone = Fixture::new("sync_hooks_single_repo");
        for folder in [root.root(), &root.root().join("repo-a"), alone.root()] {
            assert_eq!(edit_policy_matchers(folder, POLICY), (true, true));
        }
        // The template without its path rules still sends edits to the hook.
        let start = POLICY.find("[[path_rule]]").unwrap();
        let end = POLICY.find("[[protected]]").unwrap();
        let unhooked = format!("{}{}", &POLICY[..start], &POLICY[end..]);
        assert_eq!(edit_policy_matchers(alone.root(), &unhooked), (true, true));
    }
}
