//! Helpers that the four docs checks share: reading a Markdown file and building a finding.

use std::path::{Path, PathBuf};

use crate::exit::HarnessError;
use crate::record::Finding;

/// The glob of every `AGENTS.md`, root and crate maps alike.
pub(crate) const AGENTS_MAPS: &str = "**/AGENTS.md";

// The agent-facing files and the docs folders of `links` are `[docs] agent_files` and
// `[docs] link_scope` of `harness/project.toml` (`crate::config::project::Docs`).

/// The text of `path` under `root`, or `None` when no such file exists.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file exists and cannot be read.
pub(crate) fn read_optional(root: &Path, path: &Path) -> Result<Option<String>, HarnessError> {
    let full = root.join(path);
    if !full.is_file() {
        return Ok(None);
    }
    std::fs::read_to_string(&full)
        .map(Some)
        .map_err(|error| HarnessError::Environment {
            what: format!("cannot read {}: {error}", full.display()),
            install: "check the file permissions and that the file is UTF-8".to_owned(),
        })
}

/// The text of `path` under `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be read.
pub(crate) fn read(root: &Path, path: &Path) -> Result<String, HarnessError> {
    read_optional(root, path)?.ok_or_else(|| HarnessError::Environment {
        what: format!("{} is gone", root.join(path).display()),
        install: "run the check again on a stable checkout".to_owned(),
    })
}

/// What one finding says.
pub(crate) struct Says<'a> {
    /// The QM ID.
    pub(crate) qm: &'a str,
    /// What is wrong.
    pub(crate) message: String,
    /// The fix line.
    pub(crate) fix: String,
}

/// A finding at `path` and `line`, with no value and no limit.
pub(crate) fn finding(path: &Path, line: Option<u32>, says: Says<'_>) -> Finding {
    Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: says.qm.to_owned(),
        path: Some(PathBuf::from(path)),
        line,
        value: None,
        limit: None,
        message: says.message,
        fix: says.fix,
    }
}

/// The finding of a code fence in `text` that opens and never closes. Every line below it
/// reads as code, so without this finding the docs checks would read nothing there.
pub(crate) fn fence_finding(path: &Path, text: &str, qm: &str) -> Option<Finding> {
    crate::markdown::unclosed_fence(text).map(|line| {
        finding(
            path,
            Some(line),
            Says {
                qm,
                message: "a code fence opens here and never closes".to_owned(),
                fix: crate::markdown::FENCE_FIX.to_owned(),
            },
        )
    })
}

/// `count` as a `u64` for `examined`.
pub(crate) fn count(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn read_optional_is_none_for_a_missing_file() {
        let fixture = Fixture::new("doc_text_read_optional");
        fixture.write("a.md", "text\n");
        assert_eq!(
            read_optional(fixture.root(), Path::new("a.md")).unwrap(),
            Some("text\n".to_owned())
        );
        assert_eq!(
            read_optional(fixture.root(), Path::new("b.md")).unwrap(),
            None
        );
        let error = read(fixture.root(), Path::new("b.md")).unwrap_err();
        assert_eq!(error.exit_code(), crate::exit::ExitCode::Environment);
    }
}
