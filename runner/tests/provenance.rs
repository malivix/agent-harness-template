//! Acceptance test 5 of the design (section 4): `docs/provenance.toml` accounts for every nexo
//! item. The first test always runs: the file parses, every row names a known action, and no
//! row is left at `review`. The second checks nexo's files, rule headings, quality measures,
//! steps, commands, hooks, skills and agents. It needs a nexo checkout in `NEXO_DIR`; like the
//! `nexo_roundtrip_*` tests it is ignored by default, so a plain run lists it as ignored and
//! never as passed. Run it with `NEXO_DIR=<nexo> cargo test --test provenance -- --ignored`.

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// The actions the file header lists, `review` aside.
    const ACTIONS: &[&str] = &[
        "keep",
        "generalize",
        "pack",
        "generated",
        "seed",
        "skeleton",
        "example",
        "proposed",
        "retired",
        "drop",
    ];

    fn provenance() -> toml::Table {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/provenance.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        toml::from_str(&text).unwrap()
    }

    fn rows<'a>(file: &'a toml::Table, kind: &str) -> Vec<&'a toml::Table> {
        file.get(kind)
            .and_then(toml::Value::as_array)
            .map_or_else(Vec::new, |rows| {
                rows.iter().filter_map(toml::Value::as_table).collect()
            })
    }

    fn text<'a>(row: &'a toml::Table, key: &str) -> &'a str {
        row.get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
    }

    /// The `key` values of the rows of `kind`.
    fn ids(file: &toml::Table, kind: &str, key: &str) -> BTreeSet<String> {
        rows(file, kind)
            .iter()
            .map(|row| text(row, key).to_owned())
            .collect()
    }

    #[test]
    fn every_row_is_settled() {
        let file = provenance();
        let mut count = 0;
        let mut open = Vec::new();
        for kind in ["file", "rule", "measure", "item"] {
            for row in rows(&file, kind) {
                count += 1;
                let action = text(row, "action");
                let name = format!("{kind} {}{}", text(row, "path"), text(row, "id"));
                if action == "review" {
                    open.push(name);
                } else {
                    assert!(
                        ACTIONS.contains(&action),
                        "{name}: unknown action `{action}`"
                    );
                }
            }
        }
        assert!(
            count > 1000,
            "only {count} rows; the file did not parse as expected"
        );
        assert!(open.is_empty(), "rows still at `review`: {open:?}");
    }

    fn nexo_dir() -> PathBuf {
        let dir = std::env::var_os("NEXO_DIR")
            .expect("provenance against nexo: set NEXO_DIR to a nexo checkout");
        PathBuf::from(dir)
    }

    fn missing(wanted: &BTreeSet<String>, have: &BTreeSet<String>) -> Vec<String> {
        wanted.difference(have).cloned().collect()
    }

    /// The `## ID` rule headings of nexo's standards, as `tools/provenance_seed.py` reads them.
    fn rule_ids(nexo: &Path) -> BTreeSet<String> {
        let heading = regex::Regex::new(r"^#{2,4} ([A-Z]+-\d+[a-z]?)\b").unwrap();
        let mut found = BTreeSet::new();
        for entry in std::fs::read_dir(nexo.join("docs/standards")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "md") {
                continue;
            }
            for line in std::fs::read_to_string(&path).unwrap().lines() {
                if let Some(captures) = heading.captures(line) {
                    found.insert(captures[1].to_owned());
                }
            }
        }
        found
    }

    /// Every QM ID nexo's quality catalogue names, in a table row or in the text.
    fn measure_ids(nexo: &Path) -> BTreeSet<String> {
        let id = regex::Regex::new(r"QM-\d+[a-z]?(?:\.[a-z0-9-]+)?").unwrap();
        let text =
            std::fs::read_to_string(nexo.join("docs/standards/quality-measures.md")).unwrap();
        id.find_iter(&text)
            .map(|found| found.as_str().to_owned())
            .collect()
    }

    /// The step IDs of nexo's `harness/gates.toml`, every tier.
    fn step_ids(nexo: &Path) -> BTreeSet<String> {
        let text = std::fs::read_to_string(nexo.join("harness/gates.toml")).unwrap();
        let file: toml::Table = toml::from_str(&text).unwrap();
        ["fast", "full", "scheduled"]
            .iter()
            .flat_map(|tier| rows(&file, tier))
            .map(|step| text_owned(step, "id"))
            .collect()
    }

    fn text_owned(row: &toml::Table, key: &str) -> String {
        text(row, key).to_owned()
    }

    /// The names in `folder` of nexo: skill folders, or agent files without `.md`.
    fn names(nexo: &Path, folder: &str) -> BTreeSet<String> {
        std::fs::read_dir(nexo.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter_map(|path| {
                let name = path.file_name()?.to_string_lossy().into_owned();
                Some(name.strip_suffix(".md").map_or(name.clone(), str::to_owned))
            })
            .collect()
    }

    /// The names `pattern` captures in the nexo source files `files`.
    fn captured(nexo: &Path, files: &[&str], pattern: &str) -> BTreeSet<String> {
        let pattern = regex::Regex::new(pattern).unwrap();
        let mut found = BTreeSet::new();
        for file in files {
            let text = std::fs::read_to_string(nexo.join(file)).unwrap();
            for line in text.lines() {
                if let Some(captures) = pattern.captures(line) {
                    found.insert(captures[1].to_owned());
                }
            }
        }
        found
    }

    /// The `cargo xtask` commands: the names the command dispatch matches.
    fn command_names(nexo: &Path) -> BTreeSet<String> {
        captured(
            nexo,
            &["xtask/src/commands.rs", "xtask/src/main.rs"],
            r#"name == "([a-z][a-z-]*)""#,
        )
    }

    /// The `cargo xtask hook <name>` hooks: the names the hook dispatch matches.
    fn hook_names(nexo: &Path) -> BTreeSet<String> {
        captured(nexo, &["xtask/src/hook.rs"], r#"^\s*"([a-z][a-z-]*)" =>"#)
    }

    #[test]
    #[ignore = "provenance against nexo: needs NEXO_DIR"]
    fn every_nexo_item_has_a_row() {
        let nexo = nexo_dir();
        let file = provenance();
        let output = Command::new("git")
            .args(["ls-files"])
            .current_dir(&nexo)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git ls-files failed in {}",
            nexo.display()
        );
        let tracked: BTreeSet<String> = String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert!(tracked.len() > 100, "{} tracked files", tracked.len());
        let paths = ids(&file, "file", "path");
        assert_eq!(missing(&tracked, &paths), Vec::<String>::new(), "files");

        let rules = rule_ids(&nexo);
        assert!(rules.len() > 200, "{} rule headings", rules.len());
        assert_eq!(
            missing(&rules, &ids(&file, "rule", "id")),
            Vec::<String>::new(),
            "rules"
        );

        let measures = measure_ids(&nexo);
        assert!(measures.len() > 180, "{} measures", measures.len());
        let have = ids(&file, "measure", "id");
        assert_eq!(missing(&measures, &have), Vec::<String>::new(), "measures");

        let items = |kinds: &[&str]| -> BTreeSet<String> {
            rows(&file, "item")
                .iter()
                .filter(|row| kinds.contains(&text(row, "kind")))
                .map(|row| text_owned(row, "id"))
                .collect()
        };
        let steps = step_ids(&nexo);
        let step_rows = items(&["step", "check"]);
        assert_eq!(missing(&steps, &step_rows), Vec::<String>::new(), "steps");
        let skills = names(&nexo, ".agents/skills");
        assert_eq!(
            missing(&skills, &items(&["skill"])),
            Vec::<String>::new(),
            "skills"
        );
        let agents = names(&nexo, ".agents/agents");
        assert_eq!(
            missing(&agents, &items(&["agent"])),
            Vec::<String>::new(),
            "agents"
        );
        println!(
            "provenance: {} files, {} rules, {} measures, {} steps, {} skills, {} agents, all with rows",
            tracked.len(),
            rules.len(),
            measures.len(),
            steps.len(),
            skills.len(),
            agents.len()
        );
    }

    #[test]
    #[ignore = "provenance against nexo: needs NEXO_DIR"]
    fn every_nexo_command_and_hook_has_a_row() {
        let nexo = nexo_dir();
        let file = provenance();
        // A command or hook row's ID starts with the name, as in `tools install` or
        // `doctor (SessionStart)`.
        let first_words = |kind: &str| -> BTreeSet<String> {
            rows(&file, "item")
                .iter()
                .filter(|row| text(row, "kind") == kind)
                .filter_map(|row| text(row, "id").split_whitespace().next().map(str::to_owned))
                .collect()
        };
        let commands = command_names(&nexo);
        assert!(commands.len() > 10, "{} commands", commands.len());
        assert_eq!(
            missing(&commands, &first_words("command")),
            Vec::<String>::new(),
            "commands"
        );
        let hooks = hook_names(&nexo);
        assert!(hooks.len() >= 5, "{} hooks", hooks.len());
        assert_eq!(
            missing(&hooks, &first_words("hook")),
            Vec::<String>::new(),
            "hooks"
        );
        println!(
            "provenance: {} commands, {} hooks, all with rows",
            commands.len(),
            hooks.len()
        );
    }
}
