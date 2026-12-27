//! The `FormatKind` type.

use std::path::Path;

use super::manifest::is_requirements;

/// Which reader a file gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FormatKind {
    /// What a package says about itself.
    Manifest,
    /// The exact packages.
    Lock,
    /// Names and values.
    Setting,
    /// Text for people.
    Document,
    /// YAML without another meaning.
    Yaml,
    /// SQL.
    Sql,
    /// What a service promises.
    Contract,
    /// Terraform.
    Hcl,
    /// A style sheet.
    Style,
}

const NAMES: &[(&str, FormatKind)] = &[
    ("Cargo.toml", FormatKind::Manifest),
    ("Pipfile", FormatKind::Manifest),
    ("environment.yaml", FormatKind::Manifest),
    ("environment.yml", FormatKind::Manifest),
    ("go.mod", FormatKind::Manifest),
    ("package.json", FormatKind::Manifest),
    ("pyproject.toml", FormatKind::Manifest),
    ("setup.cfg", FormatKind::Manifest),
    ("setup.py", FormatKind::Manifest),
    ("Cargo.lock", FormatKind::Lock),
    ("go.sum", FormatKind::Lock),
    ("package-lock.json", FormatKind::Lock),
    ("pnpm-lock.yaml", FormatKind::Lock),
    ("poetry.lock", FormatKind::Lock),
    ("uv.lock", FormatKind::Lock),
    ("yarn.lock", FormatKind::Lock),
];

const ENDINGS: &[(&str, FormatKind)] = &[
    ("avsc", FormatKind::Contract),
    ("cfg", FormatKind::Setting),
    ("css", FormatKind::Style),
    ("env", FormatKind::Setting),
    ("gql", FormatKind::Contract),
    ("graphql", FormatKind::Contract),
    ("hcl", FormatKind::Hcl),
    ("ini", FormatKind::Setting),
    ("json", FormatKind::Setting),
    ("markdown", FormatKind::Document),
    ("md", FormatKind::Document),
    ("properties", FormatKind::Setting),
    ("proto", FormatKind::Contract),
    ("rst", FormatKind::Document),
    ("scss", FormatKind::Style),
    ("sql", FormatKind::Sql),
    ("tf", FormatKind::Hcl),
    ("toml", FormatKind::Setting),
    ("txt", FormatKind::Document),
    ("yaml", FormatKind::Yaml),
    ("yml", FormatKind::Yaml),
];

impl FormatKind {
    /// The kind of a file, from its name. `None` when no reader is there for it.
    #[must_use]
    pub fn of(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        if let Some((_, kind)) = NAMES.iter().find(|(known, _)| *known == name) {
            return Some(*kind);
        }
        if is_requirements(path) {
            return Some(Self::Manifest);
        }
        // It is code of CMake.
        if name == "CMakeLists.txt" {
            return None;
        }
        // `.env`, `.env.example`: the ending says nothing.
        if name == ".env" || name.starts_with(".env.") {
            return Some(Self::Setting);
        }
        let ending = path.extension()?.to_str()?;
        let is_data = matches!(ending, "json" | "yaml" | "yml");
        let is_named = ["asyncapi.", "openapi.", "swagger."];
        let is_named = is_named.iter().any(|start| name.starts_with(start));
        if is_data && (is_named || name.ends_with(".schema.json")) {
            return Some(Self::Contract);
        }
        let known = ENDINGS.iter().find(|(known, _)| *known == ending);
        known.map(|(_, kind)| *kind)
    }
}
