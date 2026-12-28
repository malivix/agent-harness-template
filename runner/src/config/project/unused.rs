//! Settings of older project files that nothing reads any more. A file that holds one still loads,
//! and `harness doctor` names it, so nobody trusts a setting that changes nothing.

use std::path::Path;

/// A whole table, or `table.key`.
const UNUSED: &[&str] = &[
    "accept",
    "next_ci",
    "hooks",
    "quality",
    "git.hooks",
    "project.env_prefix",
    "repo.fast_deadline_s",
    "ci.tool_install",
    "forge.rulesets",
    "paths.harness_dir",
    "paths.worktrees",
    "paths.state",
    "paths.tools",
    "paths.ledger",
    "paths.artifacts",
    "paths.agent_worktrees",
    "paths.keep_runs",
    "docs.standards",
    "docs.plans",
    "docs.decisions",
    "docs.research",
    "docs.runbooks",
    "docs.architecture",
    "docs.owner_queue",
    "docs.plan_stale_days",
    "agents.max_rules_lines",
    "agents.max_how_to_work_steps",
    "commits.branch_types",
];

/// Removes the unused settings from `file` and returns their names.
pub(super) fn take(file: &mut toml::Table) -> Vec<&'static str> {
    let taken = UNUSED.iter().filter(|name| match name.split_once('.') {
        None => file.remove(**name).is_some(),
        Some((table, key)) => file
            .get_mut(table)
            .and_then(toml::Value::as_table_mut)
            .is_some_and(|table| table.remove(key).is_some()),
    });
    taken.copied().collect()
}

/// True when nothing reads the setting `name`, as `table.key`.
pub(super) fn is_unused(name: &str) -> bool {
    let table = name.split('.').next().unwrap_or_default();
    UNUSED.contains(&name) || UNUSED.contains(&table)
}

/// The unused settings of the project file at `root`.
pub(crate) fn of(root: &Path) -> Vec<&'static str> {
    let text = std::fs::read_to_string(root.join(super::FILE)).unwrap_or_default();
    text.parse()
        .map_or_default(|mut file: toml::Table| take(&mut file))
}
