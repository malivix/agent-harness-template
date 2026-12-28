//! `harness init` in a project that has its own agent files: the map and the Claude file keep their
//! text, and the project's own permission rules move to the project file. `harness sync` then puts
//! the managed block into the map.

use std::path::Path;

use super::lock::checked_path;
use super::toml_text::set_key;
use crate::config::project::{FILE, Project};
use crate::exit::HarnessError;
use crate::policy::{Policy, claude};
use crate::sync::settings;

/// Lists the project's own deny and ask rules of `.claude/settings.json` in `[agents] own_deny`
/// and `own_ask` of the project file, so `sync` keeps them. Where `harness/policy.toml` is there
/// already, a rule it gives is no rule of the project's: an earlier `init` wrote it.
///
/// # Errors
///
/// Returns the error of the project file, the policy or a write.
pub fn own_rules(root: &Path) -> Result<Vec<String>, HarnessError> {
    let settings = std::fs::read_to_string(root.join(settings::PATH)).unwrap_or_default();
    let path = root.join(FILE);
    let mut file = crate::config::read(&path)?;
    let project = Project::parse(&file, &path)?;
    let given = if root.join(crate::policy::FILE).is_file() {
        let branch = project.workspace.default_branch.as_deref();
        let policy = Policy::load(root)?;
        claude::permissions(&policy, &project.all_packs(), branch.unwrap_or("main"))
    } else {
        claude::Permissions::default()
    };
    let mut lines = Vec::new();
    for (list, key, mut own, from_policy) in [
        ("deny", "own_deny", project.agents.own_deny, given.deny),
        ("ask", "own_ask", project.agents.own_ask, given.ask),
    ] {
        let listed = own.len();
        for rule in settings::rules(&settings, list) {
            if !own.contains(&rule) && !from_policy.contains(&rule) {
                own.push(rule);
            }
        }
        let Some(new) = own.get(listed..).filter(|new| !new.is_empty()) else {
            continue;
        };
        lines.push(format!(
            "init: {}: kept the project's {list} rules, now in [agents] {key} of {FILE}: {}",
            settings::PATH,
            new.join(", ")
        ));
        let rows: Vec<String> = own.into_iter().map(toml_string).collect();
        let rows = format!("[\n  {},\n]", rows.join(",\n  "));
        file = set_key(&file, "agents", key, &rows);
    }
    if !lines.is_empty() {
        crate::sync::write_inside(root, FILE, &file)?;
    }
    Ok(lines)
}

/// `text` as a TOML string on one line, any control character escaped.
fn toml_string(text: String) -> String {
    toml::Value::String(text).to_string()
}

/// Parts a map and a Claude file that are one file, one of the two a link to the other: the
/// map keeps the text, and the Claude file imports it.
///
/// # Errors
///
/// Returns the error of the project file, a path that leaves the root or a write.
pub fn part_files(root: &Path) -> Result<Vec<String>, HarnessError> {
    let config = Project::load(root)?.agents;
    let map = &checked_path(root, &config.root_map)?;
    let claude_file = &checked_path(root, &config.claude_file)?;
    let is_link = |path: &Path| {
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
    };
    let one = match (map.canonicalize(), claude_file.canonicalize()) {
        (Ok(ours), Ok(theirs)) => ours == theirs,
        _ => false,
    };
    if !one || is_link(map) == is_link(claude_file) {
        return Ok(Vec::new());
    }
    // A rename replaces the link at `map`, never the file it names.
    let parted = if is_link(map) {
        std::fs::rename(claude_file, map)
    } else {
        std::fs::remove_file(claude_file)
    };
    parted.map_err(|error| super::io_error(claude_file, &error))?;
    crate::sync::write_file(claude_file, &format!("{}\n", config.claude_import))?;
    Ok(vec![format!(
        "init: {map} and {claude} were one file: {map} keeps the text, and {claude} imports it",
        map = config.root_map,
        claude = config.claude_file
    )])
}
