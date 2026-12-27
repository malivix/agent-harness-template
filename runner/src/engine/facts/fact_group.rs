//! The `FactGroup` type.

use serde::Deserialize;

/// A group of facts that the engine can deliver. A row names those that it uses, and the engine
/// computes only the groups of the rows that are due.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum FactGroup {
    /// The list of files.
    Files,
    /// The change: files, lines, pairs, commits.
    Change,
    /// The records at the merge bases.
    Base,
    /// The text of files while they are read.
    Text,
    /// Counts from the tree.
    Tree,
    /// Declared names.
    Items,
    /// The insides of types and the uses of fields.
    Types,
    /// Numbers and texts in the code.
    Literals,
    /// Which functions are tests.
    Tests,
    /// The blocks of a function.
    Flow,
    /// Definitions and uses in a function.
    DefUse,
    /// The import graph.
    Imports,
    /// Uses of names and targets of calls.
    Links,
    /// Equal text.
    Copies,
    /// Documents.
    Documents,
    /// Past commits.
    History,
    /// Manifests, locks, SQL, contracts and all other formats but documents.
    Formats,
    /// Files with settings and environment names.
    Settings,
    /// `harness/declared.toml`.
    Declared,
    /// The lists of words that the harness brings.
    WordLists,
    /// Planted faults and look-alikes.
    Fixtures,
    /// The text of the task.
    Task,
    /// The results of this run and of past runs.
    Runs,
    /// The sessions of agents.
    Sessions,
    /// What people and reviewers said about findings.
    Marks,
    /// The answers of adapters.
    Evidence,
}
