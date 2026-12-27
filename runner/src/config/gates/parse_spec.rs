//! The `ParseSpec` type of the `gates` module, in its own file (CODE-13).

/// How a program step's output is read: the `parser`, `measure`, `report` and `pattern` keys
/// of its `harness/gates.toml` row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParseSpec {
    /// The parser name. `None` means the step ID, as the first project's xtask keyed its parsers.
    pub parser: Option<String>,
    /// The measure ID of each finding of a generic parser.
    pub measure: Option<String>,
    /// A configured `JUnit` or SARIF path, or the absolute path bound to one test invocation.
    pub report: Option<String>,
    /// The reports that the parser `facts` hands to its adapter. A row gets those in a form that it
    /// can read.
    pub reports: Vec<String>,
    /// The nextest output requested by `{nextest-junit}`, before binding the run directory.
    pub nextest: Option<super::NextestReport>,
    /// The regex of the `lines` parser, with the named groups `msg` and, optionally, `path`
    /// and `line`.
    pub pattern: Option<String>,
}

impl ParseSpec {
    /// No key set: the parser is the step ID.
    pub const NONE: Self = Self {
        parser: None,
        measure: None,
        report: None,
        reports: Vec::new(),
        nextest: None,
        pattern: None,
    };

    /// The parser name of the step `id`.
    #[must_use]
    pub fn parser_of<'a>(&'a self, id: &'a str) -> &'a str {
        self.parser.as_deref().unwrap_or(id)
    }

    /// True for the step `id` when it asks an adapter.
    #[must_use]
    pub fn asks_adapter(&self, id: &str) -> bool {
        self.parser_of(id) == "facts"
    }
}
