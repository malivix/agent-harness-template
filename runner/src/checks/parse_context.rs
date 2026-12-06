//! The `ParseContext` type of the `checks` module, in its own file (CODE-13).

use std::path::Path;
use std::time::SystemTime;

/// What a parser reads beside the program's output.
///
/// The `fmt` parser counts the `Formatting` lines of `rustfmt -v`, so it reads no file. The
/// `test` parser reads the `JUnit` file nextest writes under `root`, and only when that file is
/// no older than `started`. The `diff-coverage` parser reads the changed lines against
/// `merge_base`.
#[derive(Clone, Copy, Debug)]
pub struct ParseContext<'a> {
    /// The checkout the step ran in.
    pub root: &'a Path,
    /// When the step started.
    pub started: SystemTime,
    /// The merge-base commit SHA of the run, or `None` on the first commit or with no default
    /// branch.
    pub merge_base: Option<&'a str>,
    /// The step's parse keys of `harness/gates.toml`: the generic parsers read their measure,
    /// report path and pattern here.
    pub spec: &'a crate::config::gates::ParseSpec,
}
