//! The QM-31 layer bans of `deny.toml`.
//!
//! cargo-deny enforces the layers of `harness/architecture.toml` through `[bans] deny` entries
//! with wrappers. This test keeps those entries in step with the architecture table, so a new
//! crate without an entry, or a wrapper list that allows an upward edge, fails.

#[cfg(test)]
mod tests {

    /// The nexo checkout this round-trip test reads, from `NEXO_DIR`. The tests are
    /// `#[ignore]`d so a plain `cargo test` lists them as ignored, never as passed; run them
    /// with `NEXO_DIR=<nexo checkout> cargo test -- --ignored`.
    fn nexo_dir() -> std::path::PathBuf {
        let dir =
            std::env::var_os("NEXO_DIR").expect("round-trip test: set NEXO_DIR to a nexo checkout");
        std::path::PathBuf::from(dir)
    }
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    use toml::{Table, Value};

    /// The reason prefix of every layer entry.
    const QM_31: &str = "QM-31:";

    /// The harness crates and the crates each one allows as a dependent.
    const HARNESS: [(&str, &[&str]); 1] = [("xtask", &["xtask"])];

    fn workspace_root() -> PathBuf {
        nexo_dir().canonicalize().unwrap()
    }

    fn read(path: &Path) -> Table {
        std::fs::read_to_string(path)
            .unwrap()
            .parse()
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// Each crate of the architecture table and the crates allowed to depend on it: the other
    /// crates of its layer or a higher one. A crate with none lists itself, since an empty
    /// wrapper list would ban nothing.
    fn expected(architecture: &Table) -> BTreeMap<String, BTreeSet<String>> {
        let layers: Vec<&str> = architecture["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|layer| layer.as_str().unwrap())
            .collect();
        let rank = |row: &Value| {
            let layer = row["layer"].as_str().unwrap();
            layers
                .iter()
                .position(|known| *known == layer)
                .unwrap_or_else(|| panic!("unknown layer {layer}"))
        };
        let crates = architecture["crates"].as_table().unwrap();
        let mut expected = BTreeMap::new();
        for (name, row) in crates {
            let mut wrappers: BTreeSet<String> = crates
                .iter()
                .filter(|(other, other_row)| *other != name && rank(other_row) >= rank(row))
                .map(|(other, _)| other.clone())
                .collect();
            if wrappers.is_empty() {
                wrappers.insert(name.clone());
            }
            expected.insert(name.clone(), wrappers);
        }
        for (name, wrappers) in HARNESS {
            expected.insert(name.to_owned(), names(wrappers));
        }
        expected
    }

    /// The QM-31 entries of `[bans] deny`, by crate.
    fn actual(deny: &Table) -> BTreeMap<String, BTreeSet<String>> {
        let mut actual = BTreeMap::new();
        for entry in deny["bans"]["deny"].as_array().unwrap() {
            let layered = entry
                .get("reason")
                .and_then(Value::as_str)
                .is_some_and(|reason| reason.starts_with(QM_31));
            if !layered {
                continue;
            }
            let name = entry["crate"].as_str().unwrap().to_owned();
            let wrappers = entry["wrappers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|wrapper| wrapper.as_str().unwrap().to_owned())
                .collect();
            assert!(
                actual.insert(name.clone(), wrappers).is_none(),
                "{name} has two QM-31 entries"
            );
        }
        actual
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn deny_layer_wrappers_match_architecture() {
        let root = workspace_root();
        let architecture = read(&root.join("harness/architecture.toml"));
        let deny = read(&root.join("deny.toml"));
        let expected = expected(&architecture);
        let actual = actual(&deny);
        for (name, wrappers) in &expected {
            assert_eq!(
                actual.get(name),
                Some(wrappers),
                "deny.toml wrappers of {name}"
            );
        }
        let extra: Vec<&String> = actual
            .keys()
            .filter(|name| !expected.contains_key(*name))
            .collect();
        assert_eq!(extra, Vec::<&String>::new(), "QM-31 entries with no crate");
    }
}
