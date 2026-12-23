//! Merges the chosen packs into the seed files of a project.
//!
//! An application is one pack on one unit. A pack applied to a unit outside the root gets, on each step: the id suffix
//! `-<unit name>`, `dir = "<unit path>"`, and `when_changed` globs under the unit folder
//! (`<unit path>/**` when the step had none). Its quality rows follow the renamed steps.
//!
//! Steps keep the order of the applications, language packs first and `core` last. Two equal
//! steps with one ID in one tier are kept once; two different ones are a config error. A step
//! with `requires = "test_list"` stays only when an application has a test list. A quality row
//! whose step is absent is dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::Pack;
use super::render::{self, ROW_KEYS, STEP_KEYS, Unit};
use crate::config::project::TestList;
use crate::exit::HarnessError;

/// One pack on one unit.
#[derive(Clone, Debug)]
pub struct Application<'a> {
    /// The pack.
    pub pack: &'a Pack,
    /// The unit.
    pub unit: Unit,
    /// True when the unit holds no code of the pack's language yet, so it starts with every
    /// strict step ([`is_new`]).
    pub new: bool,
}

/// True when `folder` holds no file of the pack's `path_extensions`: a new unit.
#[must_use]
pub fn is_new(pack: &Pack, folder: &std::path::Path) -> bool {
    let globs: Vec<String> = pack
        .project
        .path_extensions
        .iter()
        .map(|extension| format!("**/*{extension}"))
        .collect();
    let globs: Vec<&str> = globs.iter().map(String::as_str).collect();
    crate::walk::files(folder, &globs).is_ok_and(|found| found.is_empty())
}

/// The keys the packs set in `harness/project.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seeds {
    /// `[commits] code_globs`.
    pub code_globs: Vec<String>,
    /// `[docs] path_extensions` added by packs.
    pub path_extensions: Vec<String>,
    /// `[doctor] probes`.
    pub doctor_probes: Vec<Vec<String>>,
    /// `[scope] build_inputs`.
    pub build_inputs: Vec<String>,
    /// `[ci] rust_components`, when a pack sets them.
    pub ci_components: Vec<String>,
    /// `[ci] setup`.
    pub ci_setup: Vec<String>,
    /// `[[test_list]]`.
    pub test_lists: Vec<TestList>,
}

/// One step placed in a tier: its ID, its table and its note.
#[derive(Clone, Debug)]
struct Placed {
    id: String,
    step: toml::Table,
    note: Option<String>,
}

/// The `uses` entry of a pack step that says what a unit with no code of the pack's language
/// gets: a step with it loses its `uses` key there, and a step with `!new` is left out.
pub const NEW: &str = "new";

/// A step with its note, from [`applied_step`].
type Noted = (toml::Table, Option<String>);

/// The merged seed files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    /// `harness/gates.toml`.
    pub gates: String,
    /// `harness/quality.toml`.
    pub quality: String,
    /// `harness/tools.toml`.
    pub tools: String,
    /// The `project.toml` keys.
    pub seeds: Seeds,
}

fn config(message: String) -> HarnessError {
    HarnessError::Config {
        path: PathBuf::from("packs"),
        line: None,
        message,
    }
}

fn push_unique<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// Merges `applications` for a project on `default_branch`.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for two different steps or tools with one key, and when
/// the merged files fail their own loaders.
pub fn merge(
    applications: &[Application<'_>],
    default_branch: &str,
) -> Result<Merged, HarnessError> {
    merge_for(applications, default_branch, "")
}

/// [`merge`] for a project whose `[harness] crate_dir` is `crate_dir` (ruling R-18): a step
/// glob `{{crate_dir}}/...` names that folder, or the root when `crate_dir` is empty, so
/// `{{crate_dir}}/src/**` is `src/**` in a project with no harness crate.
///
/// # Errors
///
/// As [`merge`].
pub fn merge_for(
    applications: &[Application<'_>],
    default_branch: &str,
    crate_dir: &str,
) -> Result<Merged, HarnessError> {
    let seeds = seeds(applications);
    let mut tiers: BTreeMap<&str, Vec<Placed>> = BTreeMap::new();
    for app in applications {
        for (tier, steps) in [
            ("fast", &app.pack.gates.fast),
            ("full", &app.pack.gates.full),
            ("scheduled", &app.pack.gates.scheduled),
        ] {
            for raw in steps {
                let Some((step, note)) = applied_step(app, raw, &seeds)? else {
                    continue;
                };
                let step = fill_crate_dir(step, crate_dir);
                let id = step
                    .get("id")
                    .and_then(toml::Value::as_str)
                    .unwrap_or_default();
                let list = tiers.entry(tier).or_default();
                match list.iter().find(|placed| placed.id == id) {
                    Some(placed) if placed.step == step => {}
                    Some(_) => {
                        return Err(config(format!(
                            "two packs define different `{tier}` steps with id `{id}`"
                        )));
                    }
                    None => list.push(Placed {
                        id: id.to_owned(),
                        step,
                        note,
                    }),
                }
            }
        }
    }
    let gates = gates_text(&tiers, default_branch);
    crate::config::gates::GatesFile::from_toml(&gates)?;
    let steps: BTreeSet<String> = tiers
        .values()
        .flatten()
        .map(|placed| placed.id.clone())
        .collect();
    let quality = quality_text(applications, &steps);
    crate::config::quality::QualityFile::from_toml(&quality)?;
    let tools = tools_text(applications)?;
    Ok(Merged {
        gates,
        quality,
        tools,
        seeds,
    })
}

/// The step `raw` of `app`, filled and moved under its unit, with its note; `None` when its
/// `requires` is not met.
fn applied_step(
    app: &Application<'_>,
    raw: &toml::Table,
    seeds: &Seeds,
) -> Result<Option<Noted>, HarnessError> {
    let has_list = !seeds.test_lists.is_empty();
    let mut step = raw.clone();
    let note = step
        .remove("note")
        .and_then(|value| value.as_str().map(str::to_owned));
    if let Some(requires) = step.remove("requires") {
        match requires.as_str() {
            Some("test_list") if has_list => {}
            Some("test_list") => return Ok(None),
            _ => return Err(config(format!("unknown `requires` value {requires}"))),
        }
    }
    if !fill_uses(app, &mut step) {
        return Ok(None);
    }
    let toml::Value::Table(mut step) = app.unit.fill_value(&toml::Value::Table(step)) else {
        return Ok(None);
    };
    if !app.unit.is_root() {
        if !cargo_in_unit(&app.unit, &mut step) {
            return Ok(None);
        }
        let id = step
            .get("id")
            .and_then(toml::Value::as_str)
            .unwrap_or_default();
        let id = format!("{id}-{}", app.unit.name);
        step.insert("id".to_owned(), toml::Value::String(id));
        if step.contains_key("program") {
            step.insert("dir".to_owned(), toml::Value::String(app.unit.path.clone()));
        }
        let globs: Vec<toml::Value> = match step.get("when_changed").and_then(toml::Value::as_array)
        {
            Some(globs) => globs
                .iter()
                .filter_map(toml::Value::as_str)
                .map(|glob| {
                    let (not, glob) = glob
                        .strip_prefix('!')
                        .map_or(("", glob), |glob| ("!", glob));
                    toml::Value::String(format!("{not}{}/{glob}", app.unit.path))
                })
                .collect(),
            None => vec![toml::Value::String(format!("{}/**", app.unit.path))],
        };
        step.insert("when_changed".to_owned(), toml::Value::Array(globs));
    }
    Ok(Some((step, note)))
}

/// The check that reads the root cargo workspace at both ends of a change, so it has nothing to
/// compare for a crate in a unit.
const ROOT_CARGO_CHECK: &str = "test-integrity";

/// Rewrites a step written for the cargo workspace of the root to run on the workspace in
/// `unit`: `{packages}` becomes the whole of it, since the root knows none of its crates, and
/// the step keeps the parser its ID named. False when the step has no meaning there.
fn cargo_in_unit(unit: &Unit, step: &mut toml::Table) -> bool {
    let text = |table: &toml::Table, key: &str| {
        table
            .get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    if text(step, "check") == ROOT_CARGO_CHECK {
        return false;
    }
    if text(step, "program").is_empty() {
        return true;
    }
    let nextest = text(step, "tool") == "cargo-nextest";
    if !step.contains_key("parser") {
        let (id, set) = (text(step, "id"), |value: &str| {
            toml::Value::String(value.to_owned())
        });
        if nextest {
            // nextest writes the report under the unit, and reads the config of the unit; the
            // harness config that asks for the report is at the root.
            step.insert("parser".to_owned(), set("junit"));
            step.insert("measure".to_owned(), set("QM-38"));
            let report = format!("{}/{}", unit.path, crate::parsers::test::REPORT);
            step.insert("report".to_owned(), set(&report));
        } else {
            step.insert("parser".to_owned(), set(&id));
        }
    }
    if step.get("scope").and_then(toml::Value::as_str) == Some("changed-crates") {
        step.remove("scope");
    }
    let up = "../".repeat(unit.path.split('/').count());
    if let Some(toml::Value::Array(args)) = step.get_mut("args") {
        for arg in args.iter_mut() {
            if arg.as_str() == Some("{packages}") {
                *arg = toml::Value::String("--workspace".to_owned());
            }
        }
        if nextest && let Some(at) = args.iter().position(|arg| arg.as_str() == Some("run")) {
            let config = [
                "--config-file".to_owned(),
                format!("{up}.config/nextest.toml"),
            ];
            args.splice(at + 1..=at, config.map(toml::Value::String));
        }
    }
    true
}

/// Settles the [`NEW`] entries of the step's `uses` key; false when the step is left out.
fn fill_uses(app: &Application<'_>, step: &mut toml::Table) -> bool {
    let Some(toml::Value::Array(entries)) = step.get_mut("uses") else {
        return true;
    };
    let has =
        |list: &[toml::Value], text: &str| list.iter().any(|entry| entry.as_str() == Some(text));
    let not_new = format!("!{NEW}");
    if app.new && has(entries, &not_new) {
        return false;
    }
    let always = app.new && has(entries, NEW);
    entries.retain(|entry| entry.as_str() != Some(NEW) && entry.as_str() != Some(&not_new));
    if always {
        step.remove("uses");
    }
    true
}

/// `step` with `{{crate_dir}}/` and `{{crate_dir}}` filled in its `when_changed` globs.
fn fill_crate_dir(mut step: toml::Table, crate_dir: &str) -> toml::Table {
    const KEY: &str = "{{crate_dir}}";
    let dir = crate_dir.trim_end_matches('/');
    let prefix = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    if let Some(toml::Value::Array(globs)) = step.get_mut("when_changed") {
        for glob in globs.iter_mut() {
            if let toml::Value::String(text) = glob {
                *text = text.replace(&format!("{KEY}/"), &prefix).replace(KEY, dir);
            }
        }
    }
    step
}

fn gates_text(tiers: &BTreeMap<&str, Vec<Placed>>, default_branch: &str) -> String {
    let mut out = vec![
        "# The gate steps of `harness verify` (harness.md section 6), merged by `harness init` from"
            .to_owned(),
        "# the language packs. Owner class: local. Edit freely; `harness upgrade` reports pack"
            .to_owned(),
        "# changes and never overwrites this file.".to_owned(),
        String::new(),
        "version = 1".to_owned(),
        String::new(),
        "[repo]".to_owned(),
        format!("default_branch = {}", render::string(default_branch)),
    ];
    for tier in ["fast", "full", "scheduled"] {
        for placed in tiers.get(tier).into_iter().flatten() {
            out.push(String::new());
            if let Some(note) = &placed.note {
                out.extend(render::comment(note));
            }
            out.push(format!("[[{tier}]]"));
            out.extend(render::lines(&placed.step, STEP_KEYS));
        }
    }
    out.push(String::new());
    out.join("\n")
}

fn quality_text(applications: &[Application<'_>], steps: &BTreeSet<String>) -> String {
    let mut out = vec![
        "# The machine copy of the quality rows (docs/standards/quality-measures.md), merged by"
            .to_owned(),
        "# `harness init` from the language packs. Each step has at least one row (HAR-10)."
            .to_owned(),
        String::new(),
        "version = 1".to_owned(),
    ];
    let mut seen = BTreeSet::new();
    for app in applications {
        for raw in &app.pack.quality {
            let toml::Value::Table(mut row) = app.unit.fill_value(&toml::Value::Table(raw.clone()))
            else {
                continue;
            };
            let step = row
                .get("step")
                .and_then(toml::Value::as_str)
                .unwrap_or_default();
            let step = if app.unit.is_root() {
                step.to_owned()
            } else {
                format!("{step}-{}", app.unit.name)
            };
            let qm = row
                .get("qm")
                .and_then(toml::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if !steps.contains(&step) || !seen.insert((qm, step.clone())) {
                continue;
            }
            row.insert("step".to_owned(), toml::Value::String(step));
            out.push(String::new());
            out.push("[[row]]".to_owned());
            out.extend(render::lines(&row, ROW_KEYS));
        }
    }
    out.push(String::new());
    out.join("\n")
}

fn tools_text(applications: &[Application<'_>]) -> Result<String, HarnessError> {
    let mut tools: BTreeMap<String, toml::Table> = BTreeMap::new();
    for app in applications {
        for raw in &app.pack.tools {
            let mut tool = raw.clone();
            let Some(toml::Value::String(name)) = tool.remove("name") else {
                return Err(config(format!(
                    "pack `{}`: a [[tools]] row needs `name`",
                    app.pack.meta.name
                )));
            };
            match tools.get(&name) {
                Some(same) if *same == tool => {}
                Some(_) => return Err(config(format!("two packs pin tool `{name}` differently"))),
                None => {
                    tools.insert(name, tool);
                }
            }
        }
    }
    let mut out = vec![
        "# Pinned outside tools (harness.md section 8.2), merged by `harness init` from the packs."
            .to_owned(),
        "# `harness tools install` installs them under .harness/tools.".to_owned(),
        String::new(),
        "[tool]".to_owned(),
    ];
    for (name, tool) in &tools {
        out.push(String::new());
        out.push(format!("[tool.{name}]"));
        out.extend(render::lines(
            tool,
            &[
                "version",
                "source",
                "install",
                "package",
                "url",
                "sha256",
                "ci_only",
                "version_args",
            ],
        ));
    }
    out.push(String::new());
    Ok(out.join("\n"))
}

/// The project keys of every application, in order, without repeats.
#[must_use]
pub fn seeds(applications: &[Application<'_>]) -> Seeds {
    let mut seeds = Seeds::default();
    for app in applications {
        let unit = &app.unit;
        let keys = &app.pack.project;
        let under = |glob: &String| {
            if unit.is_root() {
                glob.clone()
            } else {
                format!("{}/{glob}", unit.path)
            }
        };
        for glob in &keys.code_globs {
            push_unique(&mut seeds.code_globs, under(glob));
        }
        for glob in &app.pack.meta.build_inputs {
            push_unique(&mut seeds.build_inputs, under(glob));
        }
        for ext in &keys.path_extensions {
            push_unique(&mut seeds.path_extensions, ext.clone());
        }
        for probe in &keys.doctor_probes {
            push_unique(&mut seeds.doctor_probes, probe.clone());
        }
        for component in &keys.ci_components {
            push_unique(&mut seeds.ci_components, component.clone());
        }
        for line in &keys.ci_setup {
            push_unique(&mut seeds.ci_setup, unit.fill(line));
        }
        if let Some(list) = &app.pack.test_list {
            seeds.test_lists.push(TestList {
                unit: unit.name.clone(),
                path: unit.path.clone(),
                argv: list.argv.clone(),
                pattern: list.pattern.clone(),
            });
        }
    }
    seeds
}

#[cfg(test)]
mod tests;
