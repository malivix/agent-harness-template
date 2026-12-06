//! Writes `harness/project.toml` for `harness init`: the template text with the init answers
//! and the pack keys set as text edits, so its comments stay.

use super::detect::UnitChoice;
use super::toml_text::{append, set_key};
use crate::pack::merge::Seeds;
use crate::pack::render::{lines, string};

/// The init answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// `[project] name`.
    pub name: String,
    /// `[owner] login`, when given.
    pub owner: Option<String>,
    /// `[workspace] vcs`.
    pub vcs: String,
    /// `[workspace] layout`.
    pub layout: String,
    /// `[workspace] default_branch`.
    pub default_branch: String,
    /// `[project] packs`: the root packs, `core` last.
    pub packs: Vec<String>,
    /// `[[unit]]` rows.
    pub units: Vec<UnitChoice>,
    /// `[project] runner_version`: the template version.
    pub runner_version: String,
    /// `[harness] template_repo`: the template source's `origin` remote, or empty.
    pub template_repo: String,
}

fn strings(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|item| string(item)).collect();
    format!("[{}]", parts.join(", "))
}

fn value_of<'a>(raw: &'a toml::Table, table: &str, key: &str) -> Option<&'a toml::Value> {
    raw.get(table)
        .and_then(toml::Value::as_table)
        .and_then(|inner| inner.get(key))
}

/// The project file: `template` with `settings` and `seeds` set.
#[must_use]
pub fn render(template: &str, settings: &Settings, seeds: &Seeds) -> String {
    let raw: toml::Table = toml::from_str(template).unwrap_or_default();
    let mut text = template.to_owned();
    let mut set = |table: &str, key: &str, value: String| {
        text = set_key(&text, table, key, &value);
    };
    set("project", "name", string(&settings.name));
    set("project", "packs", strings(&settings.packs));
    set(
        "project",
        "runner_version",
        string(&settings.runner_version),
    );
    if let Some(owner) = &settings.owner {
        set("owner", "login", string(owner));
    }
    set("workspace", "layout", string(&settings.layout));
    set("workspace", "vcs", string(&settings.vcs));
    set(
        "workspace",
        "default_branch",
        string(&settings.default_branch),
    );
    if !seeds.code_globs.is_empty() {
        set("commits", "code_globs", strings(&seeds.code_globs));
    }
    let mut extensions: Vec<String> = value_of(&raw, "docs", "path_extensions")
        .and_then(toml::Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        });
    for ext in &seeds.path_extensions {
        if !extensions.contains(ext) {
            extensions.push(ext.clone());
        }
    }
    set("docs", "path_extensions", strings(&extensions));
    set("scope", "build_inputs", strings(&seeds.build_inputs));
    set("scope", "harness_packages", "[]".to_owned());
    set("harness", "crate", "\"\"".to_owned());
    set("harness", "crate_dir", "\"\"".to_owned());
    set("harness", "template_repo", string(&settings.template_repo));
    let probes: Vec<String> = seeds
        .doctor_probes
        .iter()
        .map(|probe| strings(probe))
        .collect();
    set("doctor", "probes", format!("[{}]", probes.join(", ")));
    if settings.packs.iter().any(|pack| pack == "rust") {
        set(
            "ci",
            "rust_toolchain",
            string(&crate::config::project::Ci::default().rust_toolchain),
        );
        set("ci", "rust_components", strings(&seeds.ci_components));
    }
    set("ci", "setup", strings(&seeds.ci_setup));
    set("hooks", "test_commands", strings(&seeds.test_commands));
    // The root rust pack's `{packages}` steps name cargo crates; with units the default
    // provider would be `globs`, the units' folders.
    if !settings.units.is_empty() && settings.packs.iter().any(|pack| pack == "rust") {
        set("repo", "packages", string("cargo"));
    }
    blocks(text, settings, seeds)
}

/// `text` with the `[[unit]]`, `[[hooks.format]]`, `[[hooks.lint]]` and `[[test_list]]`
/// blocks appended.
fn blocks(mut text: String, settings: &Settings, seeds: &Seeds) -> String {
    for unit in &settings.units {
        text = append(
            &text,
            &format!(
                "[[unit]]\nname = {}\npath = {}\npacks = {}\n",
                string(&unit.name),
                string(&unit.path),
                strings(&unit.packs)
            ),
        );
    }
    for (header, rules) in [("hooks.format", &seeds.format), ("hooks.lint", &seeds.lint)] {
        for rule in rules {
            text = append(
                &text,
                &format!(
                    "[[{header}]]\nglob = {}\nprogram = {}\nargs = {}\n",
                    string(&rule.glob),
                    string(&rule.program),
                    strings(&rule.args)
                ),
            );
        }
    }
    for list in &seeds.test_lists {
        let mut table = toml::Table::new();
        table.insert("unit".to_owned(), toml::Value::String(list.unit.clone()));
        table.insert("path".to_owned(), toml::Value::String(list.path.clone()));
        let argv = list.argv.iter().cloned().map(toml::Value::String).collect();
        table.insert("argv".to_owned(), toml::Value::Array(argv));
        if let Some(pattern) = &list.pattern {
            table.insert("pattern".to_owned(), toml::Value::String(pattern.clone()));
        }
        let body = lines(&table, &["unit", "path", "argv", "pattern"]).join("\n");
        text = append(&text, &format!("[[test_list]]\n{body}\n"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::{FileRule, Packages, Project, TestList};

    #[test]
    fn the_template_file_takes_the_answers_and_still_loads() {
        let template = include_str!("../../../template/harness/project.toml");
        let settings = Settings {
            name: "demo".to_owned(),
            owner: Some("someone".to_owned()),
            vcs: "git".to_owned(),
            layout: "monorepo".to_owned(),
            default_branch: "trunk".to_owned(),
            packs: vec!["rust".to_owned(), "core".to_owned()],
            units: vec![UnitChoice {
                name: "web".to_owned(),
                path: "apps/web".to_owned(),
                packs: vec!["typescript".to_owned()],
            }],
            runner_version: "0.1.0".to_owned(),
            template_repo: "https://example.test/t".to_owned(),
        };
        let seeds = Seeds {
            code_globs: vec!["src/**".to_owned()],
            path_extensions: vec![".rs".to_owned()],
            format: vec![FileRule {
                glob: "**/*.rs".to_owned(),
                program: "rustfmt".to_owned(),
                args: Vec::new(),
            }],
            test_lists: vec![TestList {
                unit: "web".to_owned(),
                path: "apps/web".to_owned(),
                argv: vec!["vitest".to_owned(), "list".to_owned()],
                pattern: Some(r"^(?P<name>\S+)$".to_owned()),
            }],
            ..Seeds::default()
        };
        let text = render(template, &settings, &seeds);
        let project = Project::parse(&text, std::path::Path::new("harness/project.toml")).unwrap();
        assert_eq!(project.project.name, "demo");
        assert_eq!(project.harness.template_repo, "https://example.test/t");
        assert_eq!(project.workspace.default_branch.as_deref(), Some("trunk"));
        assert_eq!(
            project.units.first().map(|unit| unit.path.as_str()),
            Some("apps/web")
        );
        assert_eq!(project.hooks.format.len(), 1);
        assert_eq!(project.test_list.len(), 1);
        assert!(project.docs.path_extensions.contains(&".rs".to_owned()));
        assert_eq!(project.doctor.probes, Vec::<Vec<String>>::new());
        assert_eq!(project.harness.crate_name, "");
        assert!(text.contains("# shown in AGENTS.md"), "comments stay");
    }

    /// The root rust pack's `{packages}` steps name cargo crates. In a monorepo with units the
    /// default provider is `globs`, which would hand them the units' folders (`clippy@web`
    /// with `apps/web` as an argument), so init pins the provider to `cargo`.
    #[test]
    fn a_rust_root_with_units_keeps_the_cargo_packages() {
        let template = include_str!("../../../template/harness/project.toml");
        let unit = UnitChoice {
            name: "web".to_owned(),
            path: "apps/web".to_owned(),
            packs: vec!["typescript".to_owned()],
        };
        let settings = |packs: &[&str], units: Vec<UnitChoice>| Settings {
            name: "demo".to_owned(),
            vcs: "git".to_owned(),
            layout: "monorepo".to_owned(),
            default_branch: "main".to_owned(),
            packs: packs.iter().map(|pack| (*pack).to_owned()).collect(),
            units,
            runner_version: "0.1.0".to_owned(),
            template_repo: String::new(),
            ..Settings::default()
        };
        let provider = |answers: &Settings| {
            let text = render(template, answers, &Seeds::default());
            Project::parse(&text, std::path::Path::new("harness/project.toml"))
                .unwrap()
                .repo
                .packages
        };
        assert_eq!(
            provider(&settings(&["rust", "core"], vec![unit.clone()])),
            Some(Packages::Cargo)
        );
        assert_eq!(provider(&settings(&["rust", "core"], Vec::new())), None);
        assert_eq!(provider(&settings(&["core"], vec![unit])), None);
    }
}
