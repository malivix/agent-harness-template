//! The `ParseContext` type of the `checks` module, in its own file (CODE-13).

use std::path::Path;
use std::time::SystemTime;

use super::ReadingCell;
use crate::measures::RunWhen;
use crate::parsers::OldReport;
use crate::parsers::facts::Asked;

/// A question to an adapter, with the place where its answer is kept for the measures.
#[derive(Clone, Copy, Debug)]
pub struct Question<'a> {
    /// The question.
    pub asked: &'a Asked,
    /// What this run knows about the project.
    pub cell: &'a ReadingCell,
    /// The run.
    pub when: RunWhen,
}

/// What a parser reads beside the program's output.
///
/// The `fmt` parser counts the `Formatting` lines of `rustfmt -v`, so it reads no file. The
/// `test` parser reads the `JUnit` file nextest writes under `root`, and only when it is no
/// longer the `old` one. The `diff-coverage` parser reads the changed lines against
/// `merge_base`.
#[derive(Clone, Copy, Debug)]
pub struct ParseContext<'a> {
    /// The checkout the step ran in.
    pub root: &'a Path,
    /// The folder in it that the program ran in, from which it names files.
    pub folder: &'a Path,
    /// When the step started.
    pub started: SystemTime,
    /// The report file of the step as it was before the program started, `None` when there was
    /// none.
    pub old: Option<&'a OldReport>,
    /// The merge-base commit SHA of the run, or `None` on the first commit or with no default
    /// branch.
    pub merge_base: Option<&'a str>,
    /// The step's parse keys of `harness/gates.toml`: the generic parsers read their measure,
    /// report path and pattern here.
    pub spec: &'a crate::config::gates::ParseSpec,
    /// What the step asked its adapter. Only the parser `facts` reads an answer.
    pub question: Option<Question<'a>>,
}
