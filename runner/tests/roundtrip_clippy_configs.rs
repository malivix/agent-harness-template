//! The `clippy.toml` copies of the pure crates (QM-32).
//!
//! Clippy reads only the nearest `clippy.toml`, so each crate with `io = false` in
//! `harness/architecture.toml` keeps a copy of the root file plus the QM-32 I/O bans. This test
//! keeps the copies in step with the root, with each other and with the architecture table.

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
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use toml::{Table, Value};

    /// The reason prefix of every row a pure crate adds to the root lists.
    const QM_32: &str = "QM-32:";

    fn workspace_root() -> PathBuf {
        nexo_dir().canonicalize().unwrap()
    }

    fn read(path: &Path) -> Table {
        std::fs::read_to_string(path)
            .unwrap()
            .parse()
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    fn pure_crates(root: &Path) -> BTreeSet<String> {
        let architecture = read(&root.join("harness/architecture.toml"));
        architecture["crates"]
            .as_table()
            .unwrap()
            .iter()
            .filter(|(_, row)| row.get("io").and_then(Value::as_bool) == Some(false))
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The rows of `list` whose reason starts with the QM-32 prefix, and the other rows.
    fn split(list: &Value) -> (Vec<Value>, Vec<Value>) {
        list.as_array().unwrap().iter().cloned().partition(|row| {
            row.get("reason")
                .and_then(Value::as_str)
                .is_some_and(|reason| reason.starts_with(QM_32))
        })
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn pure_crate_clippy_configs_match_root() {
        let root = workspace_root();
        let expected = read(&root.join("clippy.toml"));
        let mut with_copy = BTreeSet::new();
        let mut first_bans: Option<(PathBuf, Vec<Value>)> = None;
        for entry in std::fs::read_dir(root.join("crates")).unwrap() {
            let folder = entry.unwrap().path();
            let path = folder.join("clippy.toml");
            if !path.is_file() {
                continue;
            }
            with_copy.insert(folder.file_name().unwrap().to_string_lossy().into_owned());
            let mut copy = read(&path);
            let mut all_bans = Vec::new();
            for key in ["disallowed-methods", "disallowed-types"] {
                let (bans, rest) = split(&copy[key]);
                assert!(
                    !bans.is_empty(),
                    "{}: {key} has no QM-32 row",
                    path.display()
                );
                all_bans.push(Value::Array(bans));
                copy.insert(key.to_owned(), Value::Array(rest));
            }
            match &first_bans {
                Some((first, bans)) => assert_eq!(
                    &all_bans,
                    bans,
                    "{} has other QM-32 rows than {}",
                    path.display(),
                    first.display()
                ),
                None => first_bans = Some((path.clone(), all_bans)),
            }
            assert_eq!(copy, expected, "{} differs from the root", path.display());
        }
        assert_eq!(with_copy, pure_crates(&root));
    }
}
