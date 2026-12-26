//! `cargo xtask commit-msg <file>`: checks one commit message (GIT-01, GIT-02).
//!
//! It reads the file and cleans it as git's `scissors` mode does: it cuts at the scissors line
//! that `git commit -v` writes above the diff, then drops each comment line. The comment
//! string is `core.commentString`, else `core.commentChar`, else `#`. For `auto`, it is the
//! prefix of the scissors line when there is one, else `#`. Then it calls
//! [`commit_message::check`]. Each finding prints as a `commits` check line, so the hook and
//! the `commits` check give one text. The trailer rule for harness paths also reads the staged
//! paths (`git diff --cached --name-only`), through the code of the `commits` check. For
//! `--amend` the hook cannot tell an amend from a new commit, so it sees the staged change only,
//! not the paths of `HEAD`; `verify fast` and CI judge the whole commit. With no
//! `harness_change_globs`, or nothing staged, it reads no paths.
//!
//! While a merge of only the default branch waits for its commit, the message passes: Git wrote
//! it, and the staged paths are those of the default branch. The `commits` check of `verify`
//! and CI still reads what the merge changed by hand.
//!
//! The hook gets only the file, so it cannot see `git commit -m` or a `--cleanup` flag. With
//! `-m`, `--cleanup=whitespace` or `--cleanup=verbatim`, git keeps the comment lines and the
//! text below a scissors line, which this hook drops. Such a message can pass here and fail
//! the `commits` check. The `commits` step of CI reads the real commit, so it is the backstop.

use std::path::Path;

use super::{Report, problem_line};
use crate::config::project::{Commits, Project};
use crate::exit::{ExitCode, HarnessError};
use crate::{commit_message, git, repo};

/// The usage line.
pub(super) const USAGE: &str = "usage: cargo xtask commit-msg <file>";

/// The check ID each line prints with.
const CHECK: &str = "commits";

/// The scissors line after its comment string and a space, as git writes it.
const CUT: &str = "------------------------ >8 ------------------------";

/// Checks the message file named by the one argument, with the comment string of the
/// repository's git config.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let [file] = args else {
        return Err(HarnessError::Usage(USAGE.to_owned()));
    };
    let path = Path::new(file);
    let text = std::fs::read_to_string(path).map_err(|error| {
        HarnessError::Usage(format!("cannot read {}: {error}\n{USAGE}", path.display()))
    })?;
    let root = repo::toplevel()?;
    let comment = git::comment_string(&root)?;
    let project = Project::load(&root)?;
    // The same name as for the trusted copy of the project file.
    let default_branch =
        git::origin_head(&root)?.unwrap_or_else(|| project.default_branch().to_owned());
    if git::merges_default_branch(&root, &default_branch)? {
        return Ok(Report {
            lines: vec!["commit-msg: ok".to_owned()],
            code: ExitCode::Success,
        });
    }
    let staged = if project.commits.harness_change_globs.is_empty() {
        Vec::new()
    } else {
        git::staged_paths(&root)
    };
    Ok(check_text_with(
        path,
        &text,
        comment.as_deref(),
        &project.commits,
        &staged,
    ))
}

/// The report for the message file `path` with the text `text`, with the first project's commit
/// policy.
#[cfg(test)]
fn check_text(path: &Path, text: &str, comment: Option<&str>) -> Report {
    check_text_with(path, text, comment, &Commits::default(), &[])
}

/// The report for the message file `path` with the text `text`, under `policy`. `staged` are
/// the paths of the commit being made; the trailer rule of the `commits` check judges them too.
fn check_text_with(
    path: &Path,
    text: &str,
    comment: Option<&str>,
    policy: &Commits,
    staged: &[std::path::PathBuf],
) -> Report {
    let message = message_body(text, comment);
    let mut found = commit_message::check_with(&message, policy);
    found.extend(crate::checks::commits::harness_change_for_new_commit(
        &message, staged, policy,
    ));
    let mut lines: Vec<String> = found
        .iter()
        .map(|finding| format!("{}: {}", path.display(), problem_line(CHECK, finding)))
        .collect();
    let gating = found
        .iter()
        .filter(|finding| finding.qm == commit_message::QM)
        .count();
    if gating == 0 {
        lines.push("commit-msg: ok".to_owned());
        return Report {
            lines,
            code: ExitCode::Success,
        };
    }
    lines.push(format!("commit-msg: {gating} problems"));
    Report {
        lines,
        code: ExitCode::Failed,
    }
}

/// The message git keeps from `text`: the lines above the scissors line, without the comment
/// lines. `comment` is the configured comment string, if any.
fn message_body(text: &str, comment: Option<&str>) -> String {
    let scissors_prefix = || {
        text.lines()
            .find_map(|line| line.strip_suffix(CUT)?.strip_suffix(' '))
            .filter(|prefix| !prefix.is_empty())
    };
    let comment = match comment {
        None => "#",
        Some("auto") => scissors_prefix().unwrap_or("#"),
        Some(value) => value,
    };
    let cut = format!("{comment} {CUT}");
    let mut message = String::new();
    for line in text
        .lines()
        .take_while(|line| *line != cut)
        .filter(|line| !line.starts_with(comment))
    {
        message.push_str(line);
        message.push('\n');
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commit_message::{FIX_FORM, FIX_LENGTH};
    use crate::fixture::Fixture;

    fn run_with(test: &str, message: &str) -> Report {
        let fixture = Fixture::new(test);
        fixture.write("COMMIT_EDITMSG", message);
        let path = fixture.root().join("COMMIT_EDITMSG");
        check_text(&path, message, None)
    }

    const DIFF: &str = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -0,0 +1 @@\n+x\n";

    #[test]
    fn cuts_at_scissors_line() {
        let text = format!(
            "feat(xtask): add workon\n\nWhy it is needed.\n# Please enter\n\
             # ------------------------ >8 ------------------------\n# Do not modify\n{DIFF}"
        );
        assert_eq!(
            message_body(&text, None),
            "feat(xtask): add workon\n\nWhy it is needed.\n"
        );
    }

    #[test]
    fn custom_comment_string_drops_its_lines() {
        let text = format!(
            "feat(xtask): add workon\n#1 is kept\n; Please enter\n\
             ; ------------------------ >8 ------------------------\n{DIFF}"
        );
        assert_eq!(
            message_body(&text, Some(";")),
            "feat(xtask): add workon\n#1 is kept\n"
        );
    }

    #[test]
    fn auto_comment_char_reads_scissors_prefix() {
        let text = format!(
            "feat(xtask): add workon\n#1 is kept\n@ Please enter\n\
             @ ------------------------ >8 ------------------------\n{DIFF}"
        );
        assert_eq!(
            message_body(&text, Some("auto")),
            "feat(xtask): add workon\n#1 is kept\n"
        );
        assert_eq!(
            message_body("feat(xtask): add workon\n# note\n", Some("auto")),
            "feat(xtask): add workon\n"
        );
    }

    #[test]
    fn verbose_message_passes_check() {
        let report = run_with(
            "verbose_message_passes_check",
            &format!(
                "feat(xtask): add workon\n\n# ------------------------ >8 \
                 ------------------------\n{DIFF}"
            ),
        );
        assert_eq!(report.lines, vec!["commit-msg: ok".to_owned()]);
    }

    #[test]
    fn accepts_conventional_header() {
        let report = run_with("accepts_conventional_header", "feat(xtask): add workon\n");
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(
            report.lines.last().map(String::as_str),
            Some("commit-msg: ok")
        );
    }

    #[test]
    fn rejects_missing_type() {
        let report = run_with("rejects_missing_type", "add workon\n");
        assert_eq!(report.code, ExitCode::Failed);
        let found: Vec<&String> = report
            .lines
            .iter()
            .filter(|line| line.contains(FIX_FORM))
            .collect();
        assert_eq!(found.len(), 1, "{:?}", report.lines);
        assert!(
            found[0].contains("commits: the header `add workon`"),
            "{found:?}"
        );
        assert_eq!(
            report.lines.last().map(String::as_str),
            Some("commit-msg: 1 problems")
        );
    }

    /// A trailer rule is a report row (owner decision 2026-12-02), so it never fails the hook.
    #[test]
    fn short_trailer_prints_but_passes() {
        let report = run_with(
            "short_trailer_prints_but_passes",
            "fix(x): y\n\nWhy.\n\nTest-change: too short\n",
        );
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(
            report.lines.last().map(String::as_str),
            Some("commit-msg: ok")
        );
        assert!(
            report.lines[0].contains("under the floor"),
            "{:?}",
            report.lines
        );
    }

    #[test]
    fn rejects_header_over_72() {
        let header = format!("feat(xtask): {}", "a".repeat(60));
        assert_eq!(header.chars().count(), 73);
        let report = run_with("rejects_header_over_72", &format!("{header}\n"));
        assert_eq!(report.code, ExitCode::Failed);
        let line = report
            .lines
            .iter()
            .find(|line| line.contains(FIX_LENGTH))
            .unwrap();
        assert!(line.contains("72"), "{line}");
    }

    #[test]
    fn ignores_comment_lines() {
        let report = run_with(
            "ignores_comment_lines",
            "feat(xtask): add workon\n# Please enter the commit message for your changes.\n\
             # Lines starting with '#' will be ignored.\n",
        );
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(report.lines, vec!["commit-msg: ok".to_owned()]);
    }

    #[test]
    fn missing_file_exits_two() {
        let error = run(&[]).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Usage);
        assert_eq!(error.to_string(), USAGE);
    }
}
