//! The keys of a member manifest that stop tests from running.
//!
//! A switch is `autotests = false` under `[package]`, or `test = false`, `doctest = false` or
//! `harness = false` in a target table: `[lib]`, `[[bin]]`, `[[test]]`, `[[bench]]` or
//! `[[example]]`, and a non-empty `required-features` on a `[[test]]` or `[[bench]]`, which
//! keeps the target out of a default run. A new or changed `default-members` in `[workspace]`
//! is a switch too, because a plain `cargo test` then skips the other members.
//!
//! A target is a `[[test]]` or `[[bench]]` table by name. A switch the head adds and a target
//! the head drops are findings.

use std::collections::BTreeSet;

/// What one manifest holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// Each switch, as `[lib] test = false`.
    pub switches: BTreeSet<String>,
    /// Each `[[test]]` and `[[bench]]` target, as `[[test]] it`.
    pub targets: BTreeSet<String>,
}

const TARGET_KEYS: &[&str] = &["test", "doctest", "harness"];
const PACKAGE_KEYS: &[&str] = &["autotests"];

/// Reads the manifest text.
///
/// # Errors
///
/// Returns the TOML error text when the manifest does not parse.
pub fn read(text: &str) -> Result<Manifest, String> {
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| error.to_string())?;
    let mut manifest = Manifest::default();
    if let Some(package) = table.get("package").and_then(toml::Value::as_table) {
        add_switches(&mut manifest, "[package]", package, PACKAGE_KEYS);
    }
    if let Some(defaults) = table
        .get("workspace")
        .and_then(|workspace| workspace.get("default-members"))
        .and_then(toml::Value::as_array)
    {
        let listed: Vec<String> = defaults
            .iter()
            .filter_map(toml::Value::as_str)
            .map(|member| format!("\"{member}\""))
            .collect();
        manifest.switches.insert(format!(
            "[workspace] default-members = [{}]",
            listed.join(", ")
        ));
    }
    if let Some(lib) = table.get("lib").and_then(toml::Value::as_table) {
        add_switches(&mut manifest, "[lib]", lib, TARGET_KEYS);
    }
    for kind in ["bin", "test", "bench", "example"] {
        let Some(list) = table.get(kind).and_then(toml::Value::as_array) else {
            continue;
        };
        for target in list.iter().filter_map(toml::Value::as_table) {
            let name = target
                .get("name")
                .and_then(toml::Value::as_str)
                .unwrap_or("?");
            let label = format!("[[{kind}]] {name}");
            add_switches(&mut manifest, &label, target, TARGET_KEYS);
            if kind == "test" || kind == "bench" {
                let gated = target
                    .get("required-features")
                    .and_then(toml::Value::as_array)
                    .is_some_and(|features| !features.is_empty());
                if gated {
                    manifest
                        .switches
                        .insert(format!("{label} required-features"));
                }
                manifest.targets.insert(label);
            }
        }
    }
    Ok(manifest)
}

fn add_switches(manifest: &mut Manifest, label: &str, table: &toml::Table, keys: &[&str]) {
    for key in keys {
        if table.get(*key).and_then(toml::Value::as_bool) == Some(false) {
            manifest.switches.insert(format!("{label} {key} = false"));
        }
    }
}

/// What the head adds or drops against the merge base, as finding messages.
#[must_use]
pub fn weakened(base: &Manifest, head: &Manifest) -> Vec<String> {
    let added = head
        .switches
        .difference(&base.switches)
        .map(|switch| format!("`{switch}` was added, so those tests no longer run"));
    let dropped = base
        .targets
        .difference(&head.targets)
        .map(|target| format!("the target `{target}` was removed"));
    added.chain(dropped).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_test_settings_of_a_manifest() {
        let manifest = read(
            "[package]\nname = \"a\"\nautotests = false\n[lib]\ntest = false\ndoctest = true\n\
             [[test]]\nname = \"it\"\nharness = false\n[[bench]]\nname = \"b\"\n",
        )
        .unwrap();
        let switches: Vec<&str> = manifest.switches.iter().map(String::as_str).collect();
        assert_eq!(
            switches,
            [
                "[[test]] it harness = false",
                "[lib] test = false",
                "[package] autotests = false"
            ]
        );
        let targets: Vec<&str> = manifest.targets.iter().map(String::as_str).collect();
        assert_eq!(targets, ["[[bench]] b", "[[test]] it"]);
    }

    #[test]
    fn reports_manifest_changes_that_stop_tests() {
        let base = read("[package]\nname = \"a\"\n[[test]]\nname = \"it\"\n").unwrap();
        let head = read("[package]\nname = \"a\"\n[lib]\ndoctest = false\n").unwrap();
        assert_eq!(
            weakened(&base, &head),
            [
                "`[lib] doctest = false` was added, so those tests no longer run",
                "the target `[[test]] it` was removed"
            ]
        );
        assert_eq!(weakened(&head, &head), Vec::<String>::new());
        let gated =
            read("[package]\nname = \"a\"\n[[test]]\nname = \"it\"\nrequired-features = [\"x\"]\n")
                .unwrap();
        assert_eq!(
            weakened(&base, &gated),
            ["`[[test]] it required-features` was added, so those tests no longer run"]
        );
    }

    #[test]
    fn a_broken_manifest_is_an_error() {
        let error = read("[package\n").unwrap_err();
        assert!(error.contains("TOML parse error"), "{error}");
    }
}
