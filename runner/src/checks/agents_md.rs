//! `agents-md` (QM-96): each agent can read the root `AGENTS.md`.
//!
//! - `AGENTS.md` and `CLAUDE.md` exist, and the first line of `CLAUDE.md` is `@AGENTS.md`. Without
//!   it Claude Code does not read the map.
//! - No `AGENTS.override.md` exists in any folder the walker reads. Codex reads that file in
//!   place of the `AGENTS.md` beside it, so it would hide the map from Codex alone.
//! - Only when `[agents]` of `harness/project.toml` sets them: the line limits of the map, of its
//!   `## Safety` section and of each nested map, and the sections that the map must have.
//!
//! `examined` is the count of files read.

use std::path::Path;

use crate::checks::doc_text::{self, Says};
use crate::checks::{CheckContext, CheckOutput};
use crate::config::project::Agents;
use crate::exit::HarnessError;
use crate::markdown::{self, MdKind};
use crate::record::Finding;
use crate::walk;

const QM: &str = "QM-96";
/// The Codex file that replaces the `AGENTS.md` of its folder.
const OVERRIDES: &str = "**/AGENTS.override.md";

/// The fix line of a Claude file whose first line is wrong.
fn claude_fix(config: &Agents) -> String {
    format!(
        "start {} with the line {}",
        config.claude_file, config.claude_import
    )
}
/// Runs the check.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a file cannot be read.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let config = &ctx.project.agents;
    let mut output = CheckOutput::default();
    let agents_path = Path::new(&config.root_map);
    let claude_path = Path::new(&config.claude_file);
    let agents = doc_text::read_optional(ctx.root, agents_path)?;
    let claude = doc_text::read_optional(ctx.root, claude_path)?;
    match &agents {
        Some(text) => {
            output.examined = output.examined.saturating_add(1);
            output.findings.extend(root_findings(text, config));
        }
        None => output.findings.push(say(
            agents_path,
            None,
            format!("{} is missing", config.root_map),
            "run `cargo xtask sync`, which writes it",
        )),
    }
    claude_findings(&mut output, claude.as_deref(), config);
    for path in walk::files(ctx.root, &[doc_text::AGENTS_MAPS])? {
        if path == agents_path {
            continue;
        }
        let text = doc_text::read(ctx.root, &path)?;
        output.examined = output.examined.saturating_add(1);
        let count = text.lines().count();
        if is_over(count, config.max_nested_lines) {
            output.findings.push(say(
                &path,
                None,
                too_long(count, config.max_nested_lines),
                &format!(
                    "cut this AGENTS.md to {} lines; link the detail instead",
                    config.max_nested_lines
                ),
            ));
        }
    }
    for path in walk::files(ctx.root, &[OVERRIDES])? {
        output.findings.push(say(
            &path,
            None,
            "an AGENTS.override.md replaces the AGENTS.md of its folder for Codex".to_owned(),
            "delete AGENTS.override.md; Codex reads it in place of AGENTS.md",
        ));
    }
    Ok(output.whole())
}

/// The findings of the Claude file `claude`: its first line, its length, or its absence.
fn claude_findings(output: &mut CheckOutput, claude: Option<&str>, config: &Agents) {
    let claude_path = Path::new(&config.claude_file);
    match claude {
        Some(text) => {
            output.examined = output.examined.saturating_add(1);
            if text.lines().next().map(str::trim_end) != Some(config.claude_import.as_str()) {
                output.findings.push(say(
                    claude_path,
                    Some(1),
                    format!(
                        "the first line of {} is not `{}`",
                        config.claude_file, config.claude_import
                    ),
                    &claude_fix(config),
                ));
            }
            let count = text.lines().count();
            if is_over(count, config.max_lines) {
                output.findings.push(say(
                    claude_path,
                    None,
                    too_long(count, config.max_lines),
                    &format!(
                        "cut {} to {} lines; keep shared lines in {}",
                        config.claude_file, config.max_lines, config.root_map
                    ),
                ));
            }
        }
        None => output.findings.push(say(
            claude_path,
            None,
            format!("{} is missing", config.claude_file),
            &format!(
                "add {} whose first line is {}",
                config.claude_file, config.claude_import
            ),
        )),
    }
}

fn say(path: &Path, line: Option<u32>, message: String, fix: &str) -> Finding {
    doc_text::finding(
        path,
        line,
        Says {
            qm: QM,
            message,
            fix: fix.to_owned(),
        },
    )
}

/// The findings of the root `AGENTS.md`.
fn root_findings(text: &str, config: &Agents) -> Vec<Finding> {
    let path = Path::new(&config.root_map);
    let lines = markdown::lines(text);
    let mut findings = Vec::new();
    if is_over(lines.len(), config.max_lines) {
        findings.push(say(
            path,
            None,
            too_long(lines.len(), config.max_lines),
            &format!(
                "cut {} to {} lines; move detail into the linked docs",
                config.root_map, config.max_lines
            ),
        ));
    }
    if let Some((number, length)) = safety_section(&lines)
        && is_over(length, config.max_safety_lines)
    {
        findings.push(say(
            path,
            Some(number),
            safety_too_long(length, config.max_safety_lines),
            &format!(
                "cut the Safety section to {} lines; link the rule instead",
                config.max_safety_lines
            ),
        ));
    }
    for section in config.sections.iter().filter(|section| section.required) {
        let is_it = |line: &markdown::MdLine| {
            line.kind == MdKind::Heading(2)
                && markdown::heading(&line.text).is_some_and(|(_, title)| title == section.name)
        };
        if !lines.iter().any(is_it) {
            findings.push(say(
                path,
                None,
                format!("no `## {}` section", section.name),
                "add it, or take it out of `[agents] sections` in harness/project.toml",
            ));
        }
    }
    findings
}

/// True above a limit that the project sets. The default 0 is no limit.
const fn is_over(count: usize, limit: usize) -> bool {
    limit > 0 && count > limit
}

/// The words for a file over its limit.
pub(crate) fn too_long(count: usize, limit: usize) -> String {
    format!("{count} lines, over the limit of {limit}")
}

/// The words for a Safety section over its limit.
pub(crate) fn safety_too_long(count: usize, limit: usize) -> String {
    format!("the Safety section has {count} lines, over the limit of {limit}")
}

/// The line of the heading `## Safety` and the length of its section, for the row
/// `agent-instruction-length`.
pub(crate) fn safety_section(lines: &[markdown::MdLine]) -> Option<(u32, usize)> {
    let mut numbered = lines.iter().enumerate();
    let is_safety = |line: &markdown::MdLine| {
        line.kind == MdKind::Heading(2)
            && markdown::heading(&line.text).is_some_and(|(_, title)| title == "Safety")
    };
    let (index, line) = numbered.find(|(_, line)| is_safety(line))?;
    Some((line.number, section_length(lines, index)))
}

/// The lines of the section whose heading sits at `start`, up to the next `#` or `##`
/// heading, without trailing blank lines.
fn section_length(lines: &[markdown::MdLine], start: usize) -> usize {
    let end = lines
        .iter()
        .enumerate()
        .skip(start.saturating_add(1))
        .find(|(_, line)| matches!(line.kind, MdKind::Heading(1 | 2)))
        .map_or(lines.len(), |(index, _)| index);
    let body = lines.get(start..end).unwrap_or_default();
    let blanks = body
        .iter()
        .rev()
        .take_while(|line| line.kind == MdKind::Blank)
        .count();
    body.len().saturating_sub(blanks)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checks::test_support;
    use crate::fixture::Fixture;

    const CLAUDE: &str = "@AGENTS.md\n\nClaude Code reads this file.\n";
    const LIMITS: &str = "version = 1\n[agents]\nmax_lines = 6\nmax_safety_lines = 3\n\
        max_nested_lines = 2\nsections = [{ name = \"Safety\", required = true }, \
        { name = \"Notes\", required = false }]\n";

    /// The path and the fix of each finding, and the count of files read.
    fn check(name: &str, files: &[(&str, &str)]) -> (Vec<(String, String)>, u64) {
        let fixture = Fixture::new(name);
        for (path, text) in files {
            fixture.write(path, text);
        }
        let output = test_support::run_project(run, &fixture);
        let found = output.findings.into_iter().map(|finding| {
            let path = finding.path.unwrap_or_default();
            (path.display().to_string(), finding.fix)
        });
        (found.collect(), output.examined)
    }

    /// The form of the map is the project's own: no title, long, a heading twice, no Safety.
    #[test]
    fn a_map_of_any_form_passes_by_default() {
        let map = format!(
            "Notes first.\n\n## Own\n\n## Own\n{}",
            "- same\n".repeat(300)
        );
        let claude = format!("{CLAUDE}- same\n");
        let nested = "A line.\n".repeat(90);
        let files = [
            ("AGENTS.md", map.as_str()),
            ("CLAUDE.md", &claude),
            ("crates/a/AGENTS.md", &nested),
        ];
        assert_eq!(check("agents_md_any_form", &files), (Vec::new(), 3));
    }

    #[test]
    fn a_claude_file_without_the_import_on_line_one_is_a_finding() {
        for (name, claude) in [("late", "# Claude\n\n@AGENTS.md\n"), ("none", "Ours.\n")] {
            let files = [("AGENTS.md", "# demo\n"), ("CLAUDE.md", claude)];
            let (found, _) = check(&format!("agents_md_import_{name}"), &files);
            let fix = "start CLAUDE.md with the line @AGENTS.md";
            assert_eq!(found, [("CLAUDE.md".to_owned(), fix.to_owned())]);
        }
    }

    #[test]
    fn an_override_file_is_a_finding_at_any_depth() {
        let files = [
            ("AGENTS.md", "# demo\n"),
            ("CLAUDE.md", CLAUDE),
            ("AGENTS.override.md", "# override\n"),
            ("crates/a/AGENTS.override.md", "# override\n"),
        ];
        let (found, _) = check("agents_md_override", &files);
        let paths: Vec<&str> = found.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(paths, ["AGENTS.override.md", "crates/a/AGENTS.override.md"]);
        assert!(
            found
                .iter()
                .all(|(_, fix)| fix.starts_with("delete AGENTS.override.md"))
        );
    }

    #[test]
    fn missing_files_are_findings() {
        let (found, examined) = check("agents_md_missing_files", &[("README.md", "x\n")]);
        let paths: Vec<&str> = found.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!((paths, examined), (vec!["AGENTS.md", "CLAUDE.md"], 0));
    }

    /// A project that sets limits or required sections keeps them, at the limit and one above.
    #[test]
    fn limits_and_sections_count_when_the_project_sets_them() {
        let run = |name: &str, map: &str, nested: &str| {
            let files = [
                ("harness/project.toml", LIMITS),
                ("AGENTS.md", map),
                ("CLAUDE.md", CLAUDE),
                ("a/AGENTS.md", nested),
            ];
            let (found, _) = check(name, &files);
            found.into_iter().map(|(_, fix)| fix).collect::<Vec<_>>()
        };
        let within = run("agents_md_within", "# d\n\n\n## Safety\n\n- a\n", "1\n2\n");
        assert_eq!(within, Vec::<String>::new());
        let above = run(
            "agents_md_above",
            "# d\n\n\n## Safety\n\n- a\n- b\n",
            "1\n2\n3\n",
        );
        assert_eq!(
            above,
            [
                "cut AGENTS.md to 6 lines; move detail into the linked docs",
                "cut the Safety section to 3 lines; link the rule instead",
                "cut this AGENTS.md to 2 lines; link the detail instead",
            ]
        );
        let missing = run("agents_md_no_section", "# d\n", "1\n");
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert!(missing[0].contains("`[agents] sections`"), "{missing:?}");
    }
}
