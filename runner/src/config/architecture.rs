//! Reads `harness/architecture.toml`, the crate layers and their rules (code.md).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use toml::Spanned;

mod architecture_file;
pub use architecture_file::Architecture;

/// One crate entry, `[crates.<name>]`.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool mirrors one key of the architecture.toml crate table in code.md"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateRow {
    /// The package name.
    pub name: String,
    /// One of the file's `layers`.
    pub layer: String,
    /// False marks a pure crate, whose own `clippy.toml` bans I/O calls. Default true.
    pub io: bool,
    /// The `unsafe` key: true allows `unsafe` and the crate's own lint table.
    pub unsafe_code: bool,
    /// True adds the crate to `{core_packages}`.
    pub core: bool,
    /// True turns the checked arithmetic and indexing lints to deny.
    pub checked_arithmetic: bool,
    /// Fuzz target names.
    pub parsers: Vec<String>,
    /// Module paths that need property tests.
    pub property_required: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    version: Spanned<u32>,
    layers: Vec<String>,
    #[serde(default)]
    crates: BTreeMap<String, RawCrate>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool mirrors one key of the architecture.toml crate table in code.md"
)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCrate {
    layer: Spanned<String>,
    #[serde(default = "io_default")]
    io: bool,
    #[serde(default, rename = "unsafe")]
    unsafe_code: bool,
    #[serde(default)]
    core: bool,
    #[serde(default)]
    checked_arithmetic: bool,
    #[serde(default)]
    parsers: Vec<String>,
    #[serde(default)]
    property_required: Vec<String>,
}

/// A crate with no `io` key may do I/O.
fn io_default() -> bool {
    true
}

type Fault = (Option<u32>, String);

fn check_layers(layers: &[String]) -> Result<(), Fault> {
    let unique: BTreeSet<&String> = layers.iter().collect();
    if layers.is_empty() || unique.len() != layers.len() {
        return Err((None, "`layers` must list each layer once".to_owned()));
    }
    Ok(())
}

fn check_file(text: &str, raw: RawFile) -> Result<Architecture, Fault> {
    if *raw.version.get_ref() != 1 {
        let line = super::line_at(text, raw.version.span().start);
        return Err((line, "`version` must be 1".to_owned()));
    }
    check_layers(&raw.layers)?;
    let mut crates = Vec::new();
    for (name, row) in raw.crates {
        let line = super::line_at(text, row.layer.span().start);
        let layer = row.layer.into_inner();
        if !raw.layers.contains(&layer) {
            return Err((
                line,
                format!(
                    "crate `{name}` has layer `{layer}`; use one of {}",
                    raw.layers.join(", ")
                ),
            ));
        }
        crates.push(CrateRow {
            name,
            layer,
            io: row.io,
            unsafe_code: row.unsafe_code,
            core: row.core,
            checked_arithmetic: row.checked_arithmetic,
            parsers: row.parsers,
            property_required: row.property_required,
        });
    }
    Ok(Architecture {
        crates,
        layers: raw.layers,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::exit::HarnessError;

    const HEAD: &str = "version = 1\nlayers = [\"types\", \"core\"]\n";

    #[test]
    fn loads_the_shipped_architecture() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/roundtrip");
        let file = Architecture::load(&root).unwrap();
        assert_eq!(file.crates.len(), 28);
        assert_eq!(
            file.layers,
            ["types", "core", "ports", "adapters", "faces", "bin"]
        );
        let sandbox = file
            .crates
            .iter()
            .find(|row| row.name == "nexo-sandbox")
            .unwrap();
        assert!(sandbox.unsafe_code && sandbox.io && !sandbox.core);
        let model = file
            .crates
            .iter()
            .find(|row| row.name == "nexo-model")
            .unwrap();
        assert!(!model.io && model.core && !model.checked_arithmetic);
        assert_eq!(file.core_crates().len(), 8);
    }

    #[test]
    fn rejects_unknown_layer() {
        let text = format!("{HEAD}[crates.a]\nlayer = \"faces\"\n");
        match Architecture::from_toml(&text) {
            Err(HarnessError::Config { line, message, .. }) => {
                assert_eq!(line, Some(4));
                assert!(message.contains("faces"), "{message}");
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn rejects_the_retired_allow_key() {
        let text = format!("{HEAD}[[single_purpose_allow]]\nname = \"a\"\nreason = \"x\"\n");
        assert!(matches!(
            Architecture::from_toml(&text),
            Err(HarnessError::Config { ref message, .. }) if message.contains("single_purpose_allow")
        ));
    }
}
