//! Standard output shared by the runner and the Cargo build script (CODE-41).

use std::io::Write;

/// Write a line without rewriting Cargo directives.
pub(crate) fn line(text: &str) -> std::io::Result<()> {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the one output module of xtask (CODE-41)"
    )]
    let mut out = std::io::stdout().lock();
    writeln!(out, "{text}")
}
