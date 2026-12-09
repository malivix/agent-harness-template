//! The Codex files: `.codex/config.toml` (a managed block of top-level keys from
//! `[sandbox]`), `.codex/hooks.json` (the project's own hook groups) and `.codex/rules/project.rules`
//! (a managed block of prefix rules). Content outside the managed parts stays.

use serde_json::{Map, Value};

use super::{HASH_END, HASH_START, Inputs, Output, hooks, replace_block, settings::pretty};
use crate::exit::HarnessError;
use crate::policy::codex;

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
    let sandbox = &inputs.policy.sandbox;
    let config_block = format!(
        "{HASH_START}\n# Written by `harness sync` from harness/policy.toml [sandbox]. Codex loads this\n\
         # file and rules/ only in a trusted project.\n\
         approval_policy = \"{}\"\napprovals_reviewer = \"{}\"\nsandbox_mode = \"{}\"\n\
         sandbox_workspace_write = {{ network_access = {} }}\n{HASH_END}\n",
        sandbox.codex_approval_policy,
        sandbox.codex_approvals_reviewer,
        sandbox.mode,
        sandbox.network
    );
    let config = replace_block(
        inputs.current(CONFIG).as_deref(),
        &config_block,
        HASH_START,
        HASH_END,
    );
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

fn output(path: &str, text: String) -> Output {
    Output {
        path: path.to_owned(),
        text,
        executable: false,
        whole: false,
    }
}
