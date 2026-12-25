//! `.claude/settings.json`. `sync` owns `permissions.allow`, `permissions.ask` and
//! `permissions.deny`, takes out the hook groups that run a harness hook, and adds a `sandbox`
//! block and the built-in `Concise` output style where there is none; every other key and hook
//! group stays as the project wrote it. A project's own deny and ask rules go in `[agents]
//! own_deny` and `own_ask` of `harness/project.toml`, where `init` puts those it finds; its other rules go in
//! `.claude/settings.local.json`, which Claude Code merges.

use serde_json::{Map, Value};

use super::{Inputs, Output, hooks};
use crate::exit::HarnessError;
use crate::policy::claude;

/// The path of the file.
pub const PATH: &str = ".claude/settings.json";
/// The settings key of the reply style.
const OUTPUT_STYLE: &str = "outputStyle";

/// The `sandbox` block of a project that has none (ruling R-384). `gh` cannot check TLS
/// certificates in the sandbox on macOS, so it runs outside.
fn sandbox_block() -> Value {
    serde_json::json!({"enabled": true, "excludedCommands": ["gh *"]})
}

/// The rendered settings file.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when the current file is not a JSON object.
pub fn render(inputs: &Inputs<'_>) -> Result<Output, HarnessError> {
    let mut root = object(PATH, inputs.current(PATH)?.as_deref().unwrap_or_default())?;
    let mut permissions =
        claude::permissions(inputs.policy, &inputs.packs(), inputs.default_branch());
    let agents = &inputs.project.agents;
    for (list, own) in [
        (&mut permissions.deny, &agents.own_deny),
        (&mut permissions.ask, &agents.own_ask),
    ] {
        for rule in own {
            if !list.contains(rule) {
                list.push(rule.clone());
            }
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
    if inputs.policy.sandbox.claude == Some(true) {
        root.entry("sandbox").or_insert_with(sandbox_block);
    }
    let kept = hooks::without_harness(root.get("hooks"), &inputs.project.project.runner);
    if kept.is_empty() {
        root.remove("hooks");
    } else {
        root.insert("hooks".to_owned(), Value::Object(kept));
    }
    root.entry(OUTPUT_STYLE)
        .or_insert_with(|| Value::from("Concise"));
    Ok(Output {
        path: PATH.to_owned(),
        text: pretty(&Value::Object(root)),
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
/// may now use without asking, the count of added rules and each removed one; and a sandbox
/// that it turns on.
#[must_use]
pub fn notes(current: Option<&str>, rendered: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let asked = rules(rendered, "ask");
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
            .filter(|tool| !asked.iter().any(|rule| rule == tool))
            .collect();
        if !tools.is_empty() {
            out.push(format!(
                "{PATH}: agents may now use {} without asking, except what the ask and deny rules name",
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
    let sandboxed = |text| object(PATH, text).is_ok_and(|root| root.contains_key("sandbox"));
    if sandboxed(rendered) && !sandboxed(current.unwrap_or_default()) {
        out.push(format!(
            "{PATH}: shell commands now run in Claude Code's sandbox; to turn it off, set \
             sandbox.enabled to false there"
        ));
    }
    if !added.is_empty() {
        out.push(format!("{PATH}: added rules: {}", added.join(", ")));
    }
    if !removed.is_empty() {
        out.push(format!(
            "{PATH}: removed rules that harness/policy.toml does not give: {}. Put a deny or \
             ask rule to keep in [agents] own_deny or own_ask of harness/project.toml, any other \
             in .claude/settings.local.json",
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::config::project::Project;
    use crate::fixture::Fixture;
    use crate::policy::Policy;

    const TEMPLATE: &str = include_str!("../../../template/harness/policy.toml");

    /// The text `harness sync` writes for a project at `fixture` with the policy `text`.
    fn rendered(fixture: &Fixture, text: &str) -> String {
        let policy = Policy::parse(text, Path::new("policy.toml")).unwrap();
        let inputs = Inputs {
            root: fixture.root(),
            project: &Project::default(),
            raw: &toml::Table::new(),
            policy: &policy,
            git: true,
        };
        render(&inputs).unwrap().text
    }

    fn sandbox(text: &str) -> Option<Value> {
        object(PATH, text).unwrap().remove("sandbox")
    }

    /// Without the sandbox, one `pkill -f cat` closed every app of the person (R-384).
    #[test]
    fn the_template_turns_on_the_sandbox_of_claude_code() {
        let fixture = Fixture::new("settings_sandbox_on");
        let first = rendered(&fixture, TEMPLATE);
        assert_eq!(
            sandbox(&first),
            Some(serde_json::json!({"enabled": true, "excludedCommands": ["gh *"]}))
        );
        let said = notes(None, &first).join("\n");
        assert!(said.contains("in Claude Code's sandbox"), "{said}");
        fixture.write(PATH, &first);
        assert_eq!(rendered(&fixture, TEMPLATE), first);
        let again = notes(Some(&first), &first).join("\n");
        assert!(!again.contains("sandbox"), "{again}");
    }

    #[test]
    fn a_project_s_own_sandbox_settings_stay() {
        let fixture = Fixture::new("settings_sandbox_own");
        let own = serde_json::json!({"enabled": false, "network": {"allowLocalBinding": true}});
        let current = serde_json::json!({ "sandbox": own }).to_string();
        fixture.write(PATH, &current);
        let text = rendered(&fixture, TEMPLATE);
        assert_eq!(sandbox(&text), Some(own));
        let said = notes(Some(&current), &text).join("\n");
        assert!(!said.contains("sandbox"), "{said}");
    }

    /// An upgrade keeps the project's policy, so an older one changes nothing by itself.
    #[test]
    fn a_policy_without_the_key_writes_no_sandbox() {
        let older = TEMPLATE.replace("\nclaude = true\n", "\n");
        assert_ne!(older, TEMPLATE);
        let fixture = Fixture::new("settings_sandbox_older");
        assert_eq!(sandbox(&rendered(&fixture, &older)), None);
    }
}
