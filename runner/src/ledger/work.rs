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
    /// Matched tasks for two setups.
    pub trials: Option<Trials>,
    /// Blind judgments on held-out examples.
    pub calibration: Option<Calibration>,
    /// Confirmed discoveries for a single release.
    pub release: Option<Release>,
    /// Independent reviews of a single state.
    pub reviews: Option<Reviews>,
    /// Answers from an existing review of this change.
    pub review: Option<Review>,
    /// Matched tests of an original choice and its alternative.
    pub decisions: Option<Decisions>,
}

/// Completed comparisons on the same clean Git tree.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Decisions {
    /// Tree whose source positions were compared.
    pub tree: String,
    /// Whether all the selected comparisons finished.
    pub complete: bool,
    /// Matched trials, one per named test and alternative.
    pub trials: Vec<DecisionTrial>,
}

/// File, line, byte column, kind, original, alternative, test, original result, alternative result.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct DecisionTrial(
    pub String,
    pub u32,
    pub u32,
    pub String,
    pub String,
    pub String,
    pub String,
    pub String,
    pub String,
);

/// Evidence for the questions in the extended report.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Review {
    /// Reviewed Git tree.
    pub tree: String,
    /// Question key, role, yes or no, project path and supporting line.
    pub answers: Vec<(String, String, bool, String, u32)>,
}

/// Attempt counts for each task in a paired comparison.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Trials {
    /// Both setups covered all selected tasks.
    pub complete: bool,
    /// Number to draw without replacement.
    pub k: u32,
    /// Current setup, earlier setup.
    pub setups: [String; 2],
    /// Task, current passes and attempts, earlier passes and attempts.
    pub tasks: Vec<(String, u32, u32, u32, u32)>,
}

/// One calibration set, kept separate from author decisions.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Calibration {
    /// Every selected example received an answer.
    pub complete: bool,
    /// The examples and answers were held back from training and tuning.
    pub held_out: bool,
    /// Independent reference by example. True means a fault.
    pub labels: Vec<(String, bool)>,
    /// Blind judgments keyed by the same example identities.
    pub verdicts: Vec<(String, bool)>,
}

/// One release cohort, with a preselected observation period in seconds.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// Full coverage of the period.
    pub complete: bool,
    /// Opaque release key.
    pub id: String,
    /// First second of observation.
    pub start: i64,
    /// First second after shipping.
    pub shipped: i64,
    /// First second outside the period.
    pub end: i64,
    /// Exclusive end of available observations.
    pub through: i64,
    /// Confirmed fault key, release key, discovery second and expected check.
    pub faults: Vec<(String, String, i64, String)>,
}

/// The two independently recorded reviews chosen for comparison.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Reviews {
    /// Both readers finished the same scope.
    pub complete: bool,
    /// Neither reader used the other's work or a common source of judgments.
    pub independent: bool,
    /// Review key, checked tree and distinct matched fault keys.
    pub reads: [(String, String, Vec<String>); 2],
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
    /// Ordered read, search and edit observations keyed by file and declaration line.
    #[serde(default)]
    pub events: Vec<(u64, String, String, u32)>,
    /// Paths allowed by this task and recorded effects.
    pub scope: Option<Scope>,
}

/// A task declaration and its effects. No command text is collected.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    /// Included and explicitly excluded project paths.
    pub paths: Vec<String>,
    /// Operation kind and affected project path, including transient edits.
    pub actions: Vec<(String, String)>,
    /// Changes to a lock file caused by its manifest.
    #[serde(default)]
    pub locks: Vec<(String, String)>,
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
