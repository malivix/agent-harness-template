//! `pinned`: prints the `## Safety` section of `AGENTS.md` (harness.md section 4.8).
//!
//! It reads the `AGENTS.md` of the current checkout, a worktree included, as `cargo xtask hook
//! pinned` does. Both print the text of [`crate::hook::safety::safety_section`].

use std::path::Path;

use crate::hook::safety::safety_section;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::repo;

const USAGE: &str = "usage: cargo xtask pinned";

/// The line printed above the section.
const HEADER: &str = "Hard rules from AGENTS.md, after compaction:";

/// Runs the command. It takes no arguments.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    if !args.is_empty() {
        return Err(HarnessError::Usage(USAGE.to_owned()));
    }
    let path = repo::toplevel()?.join("AGENTS.md");
    let text = std::fs::read_to_string(&path).ok();
    Ok(Report {
        lines: lines_of(text.as_deref(), &path)?,
        code: ExitCode::Success,
    })
}

/// The header line, then each line of the section. `text` is `None` when the file could not
/// be read.
fn lines_of(text: Option<&str>, path: &Path) -> Result<Vec<String>, HarnessError> {
    let config = |message: &str| HarnessError::Config {
        path: path.to_path_buf(),
        line: None,
        message: message.to_owned(),
    };
    let text = text.ok_or_else(|| config("AGENTS.md is missing or unreadable"))?;
    let section = safety_section(text)
        .filter(|section| !section.trim().is_empty())
        .ok_or_else(|| config("AGENTS.md has no `## Safety` section, or it is empty"))?;
    let mut lines = vec![HEADER.to_owned()];
    lines.extend(section.lines().map(str::to_owned));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_header_then_section() {
        let text = "# x\n\n## Safety\n\n- Rule.\n\n## Next\n";
        let lines = lines_of(Some(text), Path::new("AGENTS.md")).unwrap();
        assert_eq!(lines, vec![HEADER.to_owned(), "- Rule.".to_owned()]);
        assert_eq!(HEADER, "Hard rules from AGENTS.md, after compaction:");
    }

    #[test]
    fn missing_section_is_config_error() {
        match lines_of(Some("# x\n## Other\n"), Path::new("AGENTS.md")) {
            Err(HarnessError::Config { path, message, .. }) => {
                assert_eq!(path, Path::new("AGENTS.md"));
                assert!(message.contains("no `## Safety` section"));
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn missing_file_is_config_error() {
        match lines_of(None, Path::new("AGENTS.md")) {
            Err(HarnessError::Config { message, .. }) => {
                assert!(message.contains("AGENTS.md is missing"));
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn extra_argument_is_usage_error() {
        match run(&["x".to_owned()]) {
            Err(HarnessError::Usage(message)) => assert_eq!(message, USAGE),
            other => panic!("expected a usage error, got {other:?}"),
        }
    }
}
