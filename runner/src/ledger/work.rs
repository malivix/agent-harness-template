//! Optional local observations, with no transcript, personal names or command text.
use serde::Deserialize;

/// One current record per repository in a shared ledger.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// Local repository key.
    pub repo: String,
    /// Work and confirmed deliveries in a single period.
    pub period: Option<Period>,
    /// Events for one task on the checked tree.
    pub session: Option<Session>,
}

/// Only aggregate counts in the half-open time window are needed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Period {
    /// First second of the period.
    pub start: i64,
    /// First second of the following period.
    pub end: i64,
    /// The recorder covered both work and merges throughout this period.
    pub complete: bool,
    /// Opaque delivery ID, second, typed messages and output tokens.
    pub slices: Vec<(String, i64, u32, u32)>,
    /// Confirmed change ID and merge second, including squash merges.
    pub merged: Vec<(String, i64)>,
}

/// One ordered task history. Positions use the recorder's sequence, not wall time.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Session {
    /// Whether the source covers the entire session.
    pub complete: bool,
    /// Final Git tree.
    pub tree: String,
    /// SHA-256 of the task bytes, needed to trace expected values.
    pub task: Option<String>,
    /// Position, value digest and source of a sighting.
    #[serde(default)]
    pub origins: Vec<(u64, String, String)>,
    /// Histories of tests at the current revision.
    #[serde(default)]
    pub tests: Vec<TestHistory>,
    /// Observations of file content on comparable runs.
    #[serde(default)]
    pub files: Vec<FileHistory>,
}

/// Ordered attempts for a named test, identified at its final location.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TestHistory {
    /// Project-relative source path.
    pub file: String,
    /// Test declaration line.
    pub line: u32,
    /// Expanded step name.
    pub step: String,
    /// Stable, qualified case key across attempts.
    pub id: String,
    /// Position, tree and outcome for this specific test.
    #[serde(default)]
    pub runs: Vec<(u64, String, String)>,
    /// A single expected literal, if recorded.
    pub expected: Option<Expected>,
}

/// The unquoted bytes of a nontrivial expected literal.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    /// Position at which this expectation was introduced.
    pub at: u64,
    /// One-based line of the assertion.
    pub line: u32,
    /// One-based byte column.
    pub column: u32,
    /// Byte count.
    pub length: u32,
    /// SHA-256 of the expected bytes.
    pub digest: String,
}

/// Repeat visits by one test to one tracked file.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FileHistory {
    /// Project-relative source path.
    pub file: String,
    /// Expanded step name.
    pub step: String,
    /// Stable, qualified case key.
    pub id: String,
    /// Position, file SHA-256, identity of other inputs and test outcome.
    pub runs: Vec<(u64, String, String, String)>,
}
