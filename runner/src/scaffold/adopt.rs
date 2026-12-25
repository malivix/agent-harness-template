//! `harness init` in a project that has its own agent map: the map keeps its text and passes
//! `agents-md`. A title is added where line 1 has none, a second section of one name gets
//! another name, the template's required sections the map lacks go at its end, and
//! `[agents] sections` of the project file lists the project's own sections as optional.
//! `harness sync` then puts the managed block in.

use std::collections::BTreeSet;
use std::path::Path;

use super::lock::checked_path;
use super::toml_text::set_key;
use crate::config::project::{Agents, FILE, Project};
use crate::exit::HarnessError;
use crate::markdown::{self, MdKind};
use crate::pack::render::string;
use crate::policy::{Policy, claude};
use crate::sync::agents_md::{END, START, marker};
use crate::sync::settings;

/// Whose project file it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectFile {
    /// `init` just wrote it, so `init` may set its keys.
    New,
    /// The project had it, so it stays as it is.
    Kept,
}

/// The map as `init` leaves it.
#[derive(Debug, PartialEq, Eq)]
struct Adopted {
    text: String,
    /// The new `[agents] sections`, one inline table each; `None` when the listed ones do.
    sections: Option<Vec<String>>,
    /// What changed, for the report.
    notes: Vec<String>,
}

/// Adopts the map of the project at `root`, whose project file exists. `template` is the text
/// of the template's `AGENTS.md`. A new project file gets the sections set; for a kept one the
/// report names them.
///
/// # Errors
///
/// Returns the error of the project file, a path that leaves the root, a template placeholder
/// or a write.
pub fn agents_file(
    root: &Path,
    template: &str,
    project_file: ProjectFile,
) -> Result<Vec<String>, HarnessError> {
    let path = root.join(FILE);
    let file = crate::config::read(&path)?;
    let project = Project::parse(&file, &path)?;
    let map = checked_path(root, &project.agents.root_map)?;
    let claude_file = checked_path(root, &project.agents.claude_file)?;
    let mut lines = part_files(&project.agents, &map, &claude_file)?;
    let is_file = std::fs::symlink_metadata(&map).is_ok_and(|meta| meta.is_file());
    let current = std::fs::read_to_string(&map).unwrap_or_default();
    if !is_file || current.trim().is_empty() || marker(&current, START).is_some() {
        return Ok(lines);
    }
    let raw: toml::Table = crate::config::parse_toml(&file, &path)?;
    let filled = crate::sync::fill(template, &raw, &project.project.runner)?;
    let adopted = adopt(&current, &filled, &project.agents, &project.project.name);
    if adopted.text != current {
        crate::sync::write_file(&map, &adopted.text)?;
    }
    let name = &project.agents.root_map;
    let notes = adopted.notes.iter();
    lines.extend(notes.map(|note| format!("init: {name}: {note}")));
    if let Some(sections) = adopted.sections {
        if project_file == ProjectFile::New {
            let list = format!("[\n  {},\n]", sections.join(",\n  "));
            crate::sync::write_inside(root, FILE, &set_key(&file, "agents", "sections", &list))?;
            lines.push(format!(
                "init: listed the sections of {name} in [agents] sections of {FILE}"
            ));
        } else {
            lines.push(format!(
                "init: for {name} to pass the checks, set [agents] sections of {FILE} to [{}]",
                sections.join(", ")
            ));
        }
    }
    Ok(lines)
}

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
fn part_files(
    config: &Agents,
    map: &Path,
    claude_file: &Path,
) -> Result<Vec<String>, HarnessError> {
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

/// The text of each `##` heading line, `None` for every other line.
fn headings(text: &str) -> Vec<Option<String>> {
    markdown::lines(text)
        .iter()
        .map(|line| {
            let title = markdown::heading(&line.text).map(|(_, title)| title.to_owned());
            title.filter(|_| line.kind == MdKind::Heading(2))
        })
        .collect()
}

fn adopt(current: &str, template: &str, config: &Agents, name: &str) -> Adopted {
    let mut notes = Vec::new();
    let (managed, tail) = template.split_once(END).unwrap_or(("", template));
    let managed: Vec<String> = headings(managed).into_iter().flatten().collect();

    let body = current.trim_start_matches(['\u{feff}', '\n', '\r']);
    let titled = markdown::lines(body)
        .first()
        .is_some_and(|line| line.kind == MdKind::Heading(1));
    let mut text = String::new();
    if !titled {
        notes.push(format!("added the title `# {name}`"));
        text = format!("# {name}\n\n");
    }

    let mut seen: BTreeSet<String> = managed.iter().cloned().collect();
    let mut titles = managed.clone();
    for (line, title) in body.split_inclusive('\n').zip(headings(body)) {
        let Some(title) = title else {
            text.push_str(line);
            continue;
        };
        let mut unique = title.clone();
        let mut count = 1_u32;
        while !seen.insert(unique.clone()) {
            count = count.saturating_add(1);
            unique = match (count, managed.contains(&title)) {
                (2, true) => format!("{title} (project)"),
                _ => format!("{title} ({count})"),
            };
        }
        if unique == title {
            text.push_str(line);
        } else {
            let end = line.trim_end_matches(['\n', '\r']).len();
            text.push_str("## ");
            text.push_str(&unique);
            text.push_str(line.get(end..).unwrap_or_default());
            notes.push(format!(
                "renamed a second section `## {title}` to `## {unique}`"
            ));
        }
        titles.push(unique);
    }

    for (title, section) in sections(tail) {
        let required = config
            .sections
            .iter()
            .any(|known| known.name == title && known.required);
        if !required || titles.contains(&title) {
            continue;
        }
        text = format!("{}\n\n{section}", text.trim_end_matches(['\n', '\r']));
        notes.push(format!("added the section `## {title}`"));
        titles.push(title);
    }

    Adopted {
        text,
        sections: section_list(&titles, config),
        notes,
    }
}

/// The `##` sections of `text`: the title and the text of each, with one line end.
fn sections(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (line, title) in text.split_inclusive('\n').zip(headings(text)) {
        if let Some(title) = title {
            out.push((title, String::new()));
        }
        if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
        }
    }
    for (_, body) in &mut out {
        body.truncate(body.trim_end().len());
        body.push('\n');
    }
    out
}

/// The `[agents] sections` rows that let a map with the sections `titles` pass, each listed
/// section still required as it was; `None` when the rows of `config` do.
fn section_list(titles: &[String], config: &Agents) -> Option<Vec<String>> {
    let place = |title: &String| config.sections.iter().position(|row| row.name == *title);
    let places: Vec<Option<usize>> = titles.iter().map(place).collect();
    if places.iter().all(Option::is_some) && places.is_sorted() {
        return None;
    }
    let absent = config
        .sections
        .iter()
        .map(|row| &row.name)
        .filter(|name| !titles.contains(name));
    Some(
        titles
            .iter()
            .chain(absent)
            .map(|title| {
                let required = config
                    .sections
                    .iter()
                    .any(|row| row.name == *title && row.required);
                format!("{{ name = {}, required = {required} }}", string(title))
            })
            .collect(),
    )
}
