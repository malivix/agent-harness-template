//! The Codex files: `.codex/config.toml` (a managed block of top-level keys from
//! `[sandbox]`), `.codex/hooks.json` (the project's own hook groups) and `.codex/rules/project.rules`
//! (a managed block of prefix rules). Content outside the managed parts stays.

use serde_json::{Map, Value};

use super::{HASH_END, HASH_START, Inputs, Output, hooks, replace_block, settings::pretty};
use crate::exit::HarnessError;
use crate::policy::{Policy, codex};

/// The config path.
pub const CONFIG: &str = ".codex/config.toml";
/// The hooks path.
pub const HOOKS: &str = ".codex/hooks.json";
/// The rules path.
pub const RULES: &str = ".codex/rules/project.rules";

/// The three Codex files.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when the current hooks file is not a JSON object.
pub fn render(inputs: &Inputs<'_>) -> Result<Vec<Output>, HarnessError> {
    let current = inputs.current(CONFIG);
    let own = own_keys(current.as_deref().unwrap_or_default());
    let keys: String = config_keys(inputs.policy)
        .into_iter()
        .map(|(key, value)| {
            // TOML allows a key once, so the project's own value stands.
            if own.contains_key(key) {
                format!("# {key}: the project sets its own, outside this block.\n")
            } else {
                format!("{key} = {value}\n")
            }
        })
        .collect();
    let config_block = format!(
        "{HASH_START}\n# Written by `harness sync` from harness/policy.toml [sandbox]. Codex loads this\n\
         # file and rules/ only in a trusted project.\n{keys}{HASH_END}\n"
    );
    let config = replace_block(current.as_deref(), &config_block, HASH_START, HASH_END);
    let mut root = match inputs.current(HOOKS) {
        Some(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => map,
            Ok(_) | Err(_) => {
                return Err(HarnessError::Config {
                    path: HOOKS.into(),
                    line: None,
                    message: "not a JSON object; fix or remove it, then run sync again".to_owned(),
                });
            }
        },
        None => Map::new(),
    };
    // Written even when empty, so an upgrade clears the hooks an earlier version wrote.
    let kept = hooks::without_harness(root.get("hooks"), &inputs.project.project.runner);
    root.insert("hooks".to_owned(), Value::Object(kept));
    let rules = codex::prefix_rules(inputs.policy, &inputs.packs(), inputs.default_branch());
    let rules_block = format!(
        "{HASH_START}\n# Written by `harness sync` from the deny rules of harness/policy.toml. Each\n\
         # rule is a literal command prefix.\n\n{}{HASH_END}\n",
        codex::render(&rules)
    );
    let rules_text = replace_block(
        inputs.current(RULES).as_deref(),
        &rules_block,
        HASH_START,
        HASH_END,
    );
    Ok(vec![
        output(CONFIG, config),
        output(HOOKS, pretty(&Value::Object(root))),
        output(RULES, rules_text),
    ])
}

/// The keys of the managed block of [`CONFIG`], each with its TOML value.
fn config_keys(policy: &Policy) -> [(&'static str, String); 4] {
    let sandbox = &policy.sandbox;
    [
        (
            "approval_policy",
            format!("\"{}\"", sandbox.codex_approval_policy),
        ),
        (
            "approvals_reviewer",
            format!("\"{}\"", sandbox.codex_approvals_reviewer),
        ),
        ("sandbox_mode", format!("\"{}\"", sandbox.mode)),
        (
            "sandbox_workspace_write",
            format!("{{ network_access = {} }}", sandbox.network),
        ),
    ]
}

/// The top-level keys of the config `current` outside the managed block; none when that text
/// is no TOML.
fn own_keys(current: &str) -> toml::Table {
    replace_block(Some(current), "", HASH_START, HASH_END)
        .parse()
        .unwrap_or_default()
}

/// True when `ours` gives what the policy's `given` does; a table may hold more.
fn agrees(ours: &toml::Value, given: &toml::Value) -> bool {
    match (ours, given) {
        (toml::Value::Table(ours), toml::Value::Table(given)) => given
            .iter()
            .all(|(key, value)| ours.get(key) == Some(value)),
        _ => ours == given,
    }
}

/// One note per key of [`CONFIG`] where the project's own value is not the policy's.
#[must_use]
pub fn notes(current: &str, policy: &Policy) -> Vec<String> {
    let own = own_keys(current);
    config_keys(policy)
        .into_iter()
        .filter(|(key, value)| {
            let given: Option<toml::Table> = format!("{key} = {value}").parse().ok();
            let given = given.as_ref().and_then(|table| table.get(*key));
            own.get(*key)
                .is_some_and(|ours| !given.is_some_and(|given| agrees(ours, given)))
        })
        .map(|(key, value)| format!("{CONFIG}: kept the project's `{key}`; the policy has {value}"))
        .collect()
}

fn output(path: &str, text: String) -> Output {
    Output {
        path: path.to_owned(),
        text,
        executable: false,
        whole: false,
    }
}
