//! `harness upgrade --packs <a,b>`: adds language packs to a project that has the harness.
//!
//! It adds only what is missing: the pack to `packs` of `harness/project.toml` (or to a
//! `[[unit]]` row, where `harness init` would put it), the keys the pack sets there, and its
//! steps, quality rows and tool pins to the seed files. The rest of `upgrade` then installs
//! the pack's files. Run again, it adds what the project took out, and nothing twice.

use std::collections::BTreeSet;
use std::path::Path;

use super::applications;
use crate::config::project::Project;
use crate::exit::HarnessError;
use crate::pack::merge::{Merged, merge_for};
use crate::pack::render::{ROW_KEYS, STEP_KEYS, inline, lines, string};
use crate::pack::{self, Pack};
use crate::scaffold::detect::{self, Asked};
use crate::scaffold::lock::Lock;
use crate::scaffold::source::Source;
use crate::scaffold::toml_text::{append, set_key};

const PROJECT: &str = "harness/project.toml";
const GATES: &str = "harness/gates.toml";
const QUALITY: &str = "harness/quality.toml";
const TOOLS: &str = "harness/tools.toml";

/// The packs to add: those `asked` for, and those `harness/project.toml` names that the lock
/// does not hold.
pub(super) fn wanted(
    root: &Path,
    asked: &[String],
    lock: &Lock,
    preview: Option<&str>,
) -> Result<Vec<String>, HarnessError> {
    let mut names: Vec<String> = asked.to_vec();
    let project = match preview {
        Some(text) => {
            let project = Project::parse(text, &root.join(PROJECT))?;
            crate::vcs::check_root(root, project.workspace.vcs)?;
            project
        }
        None => Project::load(root)?,
    };
    for name in project.all_packs() {
        if !lock.packs.contains(&name) && !names.contains(&name) {
            names.push(name);
        }
    }
    names.retain(|name| name != "core");
    Ok(names)
}

/// The local files and lock after a successful pack addition.
pub(super) struct Addition {
    files: [(&'static str, String); 4],
    lock: Lock,
    line: String,
}

impl Addition {
    pub(super) fn apply(self, root: &Path, lock: &mut Lock) -> Result<String, HarnessError> {
        for (path, text) in self.files {
            crate::sync::write_file(&root.join(path), &text)?;
        }
        *lock = self.lock;
        Ok(self.line)
    }
}

/// Prepare the files in memory. An invalid placement or conflicting definition must leave
/// the project and any pending migrations unchanged.
pub(super) fn plan(
    root: &Path,
    source: &Source,
    names: &[String],
    lock: &Lock,
    preview: Option<String>,
) -> Result<Addition, HarnessError> {
    let mut next = lock.clone();
    for name in names {
        if !next.packs.contains(name) {
            add_name(&mut next.packs, name);
        }
    }
    let packs: Vec<Pack> = next
        .packs
        .iter()
        .map(|name| pack::load(&source.packs(), name))
        .collect::<Result<_, _>>()?;
    let mut text = match preview {
        Some(text) => text,
        None => crate::config::read(&root.join(PROJECT))?,
    };
    for pack in packs.iter().filter(|pack| names.contains(&pack.meta.name)) {
        text = place(root, pack, text)?;
    }
    let project = Project::parse(&text, &root.join(PROJECT))?;
    let apps = applications(root, &project, &packs);
    let merged_of = |keep: &dyn Fn(&str) -> bool| {
        let some: Vec<_> = apps
            .iter()
            .filter(|app| keep(&app.pack.meta.name))
            .cloned()
            .collect();
        merge_for(&some, project.default_branch(), &project.harness.crate_dir)
    };
    // Check the whole combination, including packs installed at an earlier version.
    let all = merged_of(&|_| true)?;
    let merged = merged_of(&|name| name == "core" || names.iter().any(|added| added == name))?;
    let core = merged_of(&|name| name == "core")?;
    if lock.template_version == source.version {
        let prior = merged_of(&|name| lock.packs.iter().any(|held| held == name))?;
        record_additions(&mut next, &prior, &all);
    }
    let project = seed_project(root, text, &project, &merged)?;
    let (gates, added) = add_steps(root, &merged, &core)?;
    let quality = add_rows(root, &merged, &core)?;
    let tools = add_tools(root, &merged, &core)?;
    let line = format!(
        "upgrade: added pack {}; new steps: {}",
        names.join(", "),
        if added.is_empty() {
            "none".to_owned()
        } else {
            added.join(", ")
        }
    );
    Ok(Addition {
        files: [
            (PROJECT, project),
            (GATES, gates),
            (QUALITY, quality),
            (TOOLS, tools),
        ],
        lock: next,
        line,
    })
}

/// Record only the files that changed because of the addition. An installed pack can change
/// without a version change. Keep its old digest so `seed_changes` offers the new defaults.
fn record_additions(lock: &mut Lock, prior: &Merged, all: &Merged) {
    let before = super::seed_files(prior);
    for ((path, text), (_, old)) in super::seed_files(all).into_iter().zip(before) {
        if lock
            .entry(path)
            .is_some_and(|entry| entry.sha256 == super::digest(old.as_bytes()))
        {
            lock.set(super::seed_entry(path, super::digest(text.as_bytes())));
        }
    }
}

/// Adds the pack `name`, with `core` kept last.
fn add_name(packs: &mut Vec<String>, name: &str) {
    let core = packs.iter().any(|held| held == "core");
    packs.retain(|held| held != "core");
    packs.push(name.to_owned());
    if core {
        packs.push("core".to_owned());
    }
}

fn read(root: &Path, path: &str) -> Result<(String, toml::Table), HarnessError> {
    let full = root.join(path);
    let text = crate::config::read(&full)?;
    let table = crate::config::parse_toml(&text, &full)?;
    Ok((text, table))
}

/// Puts `pack` where `init` would: on the root, or on the units that hold its files. A pack
/// that the project names already stays where it is.
fn place(root: &Path, pack: &Pack, mut text: String) -> Result<String, HarnessError> {
    let name = &pack.meta.name;
    let project = Project::parse(&text, &root.join(PROJECT))?;
    if project.all_packs().contains(name) {
        return Ok(text);
    }
    let choice = detect::choose_with_units(root, &[pack], Asked::Named, &project.units);
    if choice.units.is_empty() {
        let mut packs = project.project.packs;
        add_name(&mut packs, name);
        text = set_key(&text, "project", "packs", &strings(&packs));
        return Ok(text);
    }
    let existing: BTreeSet<_> = project
        .units
        .iter()
        .map(|unit| unit.path.as_str())
        .collect();
    let mut targets = BTreeSet::new();
    let mut extra = Vec::new();
    for unit in &choice.units {
        if existing.contains(unit.path.as_str()) {
            targets.insert(unit.path.as_str());
        } else {
            extra.push(format!(
                "[[unit]]\nname = {}\npath = {}\npacks = {}\n",
                string(&unit.name),
                string(&unit.path),
                strings(std::slice::from_ref(name))
            ));
        }
    }
    if !targets.is_empty() {
        text = add_to_units(&text, &targets, name).ok_or_else(|| HarnessError::Config {
            path: PROJECT.into(),
            line: None,
            message: format!(
                "check the `packs` lists for {targets:?}. Add `{name}` to each list and try again"
            ),
        })?;
    }
    if !extra.is_empty() {
        text = append(&text, &extra.join("\n"));
    }
    if project.workspace.layout == crate::config::project::Layout::Repo {
        text = set_key(&text, "workspace", "layout", "\"monorepo\"");
    }
    Ok(text)
}

/// Copy the project once. Insert a name in each selected array using the
/// original TOML offsets. Keep quoted keys, comments and other units intact.
fn add_to_units(text: &str, paths: &BTreeSet<&str>, pack: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Units {
        unit: Vec<Unit>,
    }
    #[derive(serde::Deserialize)]
    struct Unit {
        path: String,
        packs: Option<toml::Spanned<Vec<toml::Spanned<String>>>>,
    }

    let project: Units = toml::from_str(text).ok()?;
    let value = string(pack);
    let mut out = String::with_capacity(text.len());
    let mut offset = 0;
    let mut updated = 0;
    for unit in project.unit {
        if !paths.contains(unit.path.as_str()) {
            continue;
        }
        let packs = unit.packs?;
        updated += 1;
        let Some(last) = packs.get_ref().last() else {
            let at = packs.span().start + 1;
            out.push_str(text.get(offset..at)?);
            out.push_str(&value);
            offset = at;
            continue;
        };
        let end = last.span().end;
        let close = packs.span().end.checked_sub(1)?;
        let suffix = text.get(end..close)?;
        out.push_str(text.get(offset..end)?);
        if let Some((_, indent)) = suffix.rsplit_once('\n') {
            // Keep a trailing comment on the same line as the original entry.
            if !suffix
                .lines()
                .any(|line| line.trim_start().starts_with(','))
            {
                out.push(',');
            }
            out.push_str(suffix);
            out.push_str("  ");
            out.push_str(&value);
            out.push_str(",\n");
            out.push_str(indent);
            offset = close;
        } else {
            out.push_str(", ");
            out.push_str(&value);
            offset = end;
        }
    }
    out.push_str(text.get(offset..)?);
    (updated == paths.len()).then_some(out)
}

fn strings(items: &[String]) -> String {
    inline(&values(items))
}

fn values(items: &[String]) -> toml::Value {
    toml::Value::Array(items.iter().cloned().map(toml::Value::String).collect())
}

/// Adds the keys the packs set to `harness/project.toml`.
fn seed_project(
    root: &Path,
    mut text: String,
    project: &Project,
    merged: &Merged,
) -> Result<String, HarnessError> {
    let raw: toml::Table = crate::config::parse_toml(&text, &root.join(PROJECT))?;
    let seeds = &merged.seeds;
    let probes = toml::Value::Array(
        seeds
            .doctor_probes
            .iter()
            .map(|argv| values(argv))
            .collect(),
    );
    for (table, key, wanted) in [
        ("commits", "code_globs", values(&seeds.code_globs)),
        ("docs", "path_extensions", values(&seeds.path_extensions)),
        ("scope", "build_inputs", values(&seeds.build_inputs)),
        ("ci", "setup", values(&seeds.ci_setup)),
        ("ci", "rust_components", values(&seeds.ci_components)),
        ("doctor", "probes", probes),
    ] {
        let held = raw.get(table).and_then(|table| table.get(key));
        let mut list = held
            .and_then(toml::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let before = list.len();
        for item in wanted.as_array().into_iter().flatten() {
            if !list.contains(item) {
                list.push(item.clone());
            }
        }
        if list.len() > before {
            text = set_key(&text, table, key, &inline(&toml::Value::Array(list)));
        }
    }
    if !seeds.ci_components.is_empty()
        && raw
            .get("ci")
            .and_then(|ci| ci.get("rust_toolchain"))
            .is_none()
    {
        let pin = crate::config::project::Ci::default().rust_toolchain;
        text = set_key(&text, "ci", "rust_toolchain", &string(&pin));
    }
    // As in init, the root Rust gates need Cargo package names even with other units.
    if project.repo.packages.is_none()
        && !project.units.is_empty()
        && project.project.packs.iter().any(|name| name == "rust")
    {
        text = set_key(&text, "repo", "packages", &string("cargo"));
    }
    let held = &project.test_list;
    for list in seeds.test_lists.iter().filter(|list| !held.contains(list)) {
        let mut table = toml::Table::new();
        table.insert("unit".to_owned(), toml::Value::String(list.unit.clone()));
        table.insert("path".to_owned(), toml::Value::String(list.path.clone()));
        table.insert("argv".to_owned(), values(&list.argv));
        if let Some(pattern) = &list.pattern {
            table.insert("pattern".to_owned(), toml::Value::String(pattern.clone()));
        }
        let body = lines(&table, &["unit", "path", "argv", "pattern"]).join("\n");
        text = append(&text, &format!("[[test_list]]\n{body}\n"));
    }
    Project::parse(&text, &root.join(PROJECT))?;
    Ok(text)
}

fn parse(text: &str) -> toml::Table {
    toml::from_str(text).unwrap_or_default()
}

/// Adds the steps of `merged` that the project lacks, and returns their IDs. What `core` alone
/// gives is left out, here and below: the project has it, or took it out.
fn add_steps(
    root: &Path,
    merged: &Merged,
    core: &Merged,
) -> Result<(String, Vec<String>), HarnessError> {
    let (mut text, project) = read(root, GATES)?;
    let (merged, core) = (parse(&merged.gates), parse(&core.gates));
    let mut added = Vec::new();
    for tier in ["fast", "full", "scheduled"] {
        let held = [rows(&project, tier), rows(&core, tier)].concat();
        for step in rows(&merged, tier) {
            if held.iter().any(|other| other.get("id") == step.get("id")) {
                continue;
            }
            let body = lines(&step, STEP_KEYS).join("\n");
            text = append(&text, &format!("[[{tier}]]\n{body}\n"));
            added.extend(
                step.get("id")
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned),
            );
        }
    }
    Ok((text, added))
}

/// Adds the quality rows of `merged` that the project lacks.
fn add_rows(root: &Path, merged: &Merged, core: &Merged) -> Result<String, HarnessError> {
    let (mut text, project) = read(root, QUALITY)?;
    let held = [rows(&project, "row"), rows(&parse(&core.quality), "row")].concat();
    for row in rows(&parse(&merged.quality), "row") {
        let same = |other: &toml::Table| {
            other.get("qm") == row.get("qm") && other.get("step") == row.get("step")
        };
        if !held.iter().any(same) {
            let body = lines(&row, ROW_KEYS).join("\n");
            text = append(&text, &format!("[[row]]\n{body}\n"));
        }
    }
    Ok(text)
}

/// Adds the tool pins of `merged` that the project lacks.
fn add_tools(root: &Path, merged: &Merged, core: &Merged) -> Result<String, HarnessError> {
    let (mut text, project) = read(root, TOOLS)?;
    let pins = |table: &toml::Table| table.get("tool").and_then(toml::Value::as_table).cloned();
    let held = pins(&project).unwrap_or_default();
    let core = pins(&parse(&core.tools)).unwrap_or_default();
    for (name, tool) in pins(&parse(&merged.tools)).unwrap_or_default() {
        if let Some(tool) = tool.as_table()
            && !held.contains_key(&name)
            && !core.contains_key(&name)
        {
            let body = lines(tool, &["version", "source"]).join("\n");
            text = append(&text, &format!("[tool.{name}]\n{body}\n"));
        }
    }
    Ok(text)
}

/// The `[[key]]` rows of `table`.
fn rows(table: &toml::Table, key: &str) -> Vec<toml::Table> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| row.as_table().cloned())
        .collect()
}
