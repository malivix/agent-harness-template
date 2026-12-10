//! Whether a change takes the doc examples out of the Rust files it touches.
//!
//! An example is a code fence in a `///` or `//!` comment that rustdoc compiles: one with no
//! info string, or with words of rustdoc only (`no_run`, `should_panic`). Examples in `/** */`
//! comments, in `#[doc]` attributes and indented with no fence are not seen.

use std::path::{Path, PathBuf};

use crate::exit::HarnessError;
use crate::git::{self, Changes};

/// The words of a fence that rustdoc compiles.
const RUST: &[&str] = &[
    "rust",
    "no_run",
    "should_panic",
    "compile_fail",
    "test_harness",
    "standalone_crate",
];

/// A changed file that held an example at `base`, when the changed files hold none now.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub(super) fn taken_out(root: &Path, base: &str) -> Result<Option<PathBuf>, HarnessError> {
    if git::commit_of(root, base)?.is_none() {
        return Ok(None);
    }
    let mut held = None;
    for path in git::changed_files(root, Some(base), Changes::WorkingTree)? {
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        if std::fs::read_to_string(root.join(&path)).is_ok_and(|text| has_example(&text)) {
            return Ok(None);
        }
        let name = path.to_string_lossy().replace('\\', "/");
        if git::show(root, base, &name)?.is_some_and(|text| has_example(&text)) {
            held = held.or(Some(path));
        }
    }
    Ok(held)
}

/// True when the Rust `source` holds an example.
fn has_example(source: &str) -> bool {
    let mut open = false;
    for line in source.lines().map(str::trim_start) {
        let Some(text) = line
            .strip_prefix("///")
            .or_else(|| line.strip_prefix("//!"))
        else {
            open = false;
            continue;
        };
        let Some(info) = text.trim().strip_prefix("```") else {
            continue;
        };
        let is_rust = |word: &str| RUST.contains(&word) || word.starts_with("edition");
        if !open
            && info
                .split([',', ' '])
                .filter(|word| !word.is_empty())
                .all(is_rust)
        {
            return true;
        }
        open = !open;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::has_example;

    #[test]
    fn only_a_fence_that_rustdoc_compiles_is_an_example() {
        for source in [
            "/// ```\n",
            "    //! ```no_run,edition2024\n",
            "/// ```text\n/// a\n/// ```\n/// ```rust\n",
        ] {
            assert!(has_example(source), "{source}");
        }
        for source in [
            "",
            "// ```\n",
            "/// ```text\n/// a\n/// ```\n",
            "/// ```ignore\n/// ```\n",
        ] {
            assert!(!has_example(source), "{source}");
        }
    }
}
