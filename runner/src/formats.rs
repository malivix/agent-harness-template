//! Formats beside source code: manifests, locks, settings, documents, YAML, SQL, contracts,
//! Terraform and style sheets. Each reader gives rows or a gap, and never a guess.

mod contract;
pub(crate) use contract::{graphql_roles, response};
pub(crate) use contract::{proto3, reservations};
mod document;
mod format_file;
mod format_kind;
mod hcl;
mod import_settings;
mod lock;
pub(crate) use lock::{
    archive_digests, check_install_names, empty_prior_lock, inventory_cargo, npm_development,
    production_graph,
};
mod manifest;
mod rows;
mod settings;
mod side;
mod sql;
pub(crate) use sql::migration_locks;
pub(crate) use sql::{
    SqlFinding, declared_query, membership, overlaps, query_patterns, schema_columns, unindexed,
};
mod style;
pub(crate) use settings::{SettingType, published_texts, setting_types};
mod yaml;

pub use format_file::FormatFile;
pub use format_kind::FormatKind;
pub use import_settings::project_settings;
pub use manifest::{ManifestEntry, PathName, TargetKind};
pub use rows::{
    CodeBlock, Contract, ContractField, ContractKind, ContractOperation, ContractType, Dependency,
    DependencyKind, Document, DocumentLink, HclBlock, Heading, LockFile, LockedPackage, Manifest,
    ManifestKind, Paragraph, SettingEntry, SettingFile, SettingText, SqlKind, SqlStatement,
    StyleRule, YamlNode, YamlTree,
};

pub use side::read_side;

use crate::engine::answer::{Gap, Reason};
use crate::engine::{ImportAlias, Work};

/// The rows of all formats on one side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Formats {
    /// Manifests.
    pub manifests: Vec<Manifest>,
    /// Lock files.
    pub locks: Vec<LockFile>,
    /// Files with names and values.
    pub settings: Vec<SettingFile>,
    /// Other names for folders, from `paths` in `tsconfig.json`. The reader of settings fills it.
    pub aliases: Vec<ImportAlias>,
    /// Documents.
    pub documents: Vec<Document>,
    /// YAML files.
    pub yaml: Vec<YamlTree>,
    /// Statements of SQL.
    pub statements: Vec<SqlStatement>,
    /// Contracts of services.
    pub contracts: Vec<Contract>,
    /// Blocks of Terraform.
    pub blocks: Vec<HclBlock>,
    /// Rules of style sheets.
    pub styles: Vec<StyleRule>,
    /// Files that were not read.
    pub gaps: Vec<Gap>,
}

impl Formats {
    /// Reads `file` with the reader for its kind. A file without a reader is left out, and one
    /// that cannot be read becomes a gap.
    pub fn read(&mut self, file: &FormatFile<'_>, work: &Work) {
        let Some(kind) = FormatKind::of(file.path) else {
            return;
        };
        let steps = work.draw(file.text.len() as u64);
        let read = steps.and_then(|()| self.add(kind, file, work));
        self.gaps
            .extend(read.err().map(|reason| Gap::file(file.path, reason)));
    }

    /// Adds the rows of the files behind these.
    fn append(&mut self, more: Self) {
        self.manifests.extend(more.manifests);
        self.locks.extend(more.locks);
        self.settings.extend(more.settings);
        self.aliases.extend(more.aliases);
        self.documents.extend(more.documents);
        self.yaml.extend(more.yaml);
        self.statements.extend(more.statements);
        self.contracts.extend(more.contracts);
        self.blocks.extend(more.blocks);
        self.styles.extend(more.styles);
        self.gaps.extend(more.gaps);
    }

    fn add(&mut self, kind: FormatKind, file: &FormatFile<'_>, work: &Work) -> Result<(), Reason> {
        match kind {
            FormatKind::Manifest => manifest::read(file, work, self),
            FormatKind::Lock => lock::read(file, work, self),
            FormatKind::Setting => settings::read(file, work, self),
            FormatKind::Document => document::read(file, work, self),
            FormatKind::Yaml => yaml::read(file, work, self),
            FormatKind::Sql => sql::read(file, work, self),
            FormatKind::Contract => contract::read(file, work, self),
            FormatKind::Hcl => hcl::read(file, work, self),
            FormatKind::Style => style::read(file, work, self),
        }
    }
}

#[cfg(test)]
mod tests;
