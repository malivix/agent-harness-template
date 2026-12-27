//! `agents-md` (QM-96): the root `AGENTS.md`, `CLAUDE.md` and each crate `AGENTS.md`, against
//! harness.md.
//!
//! - `AGENTS.md` exists, starts with a `# <name>` title, has at most `MAX_LINES` lines, and
//!   holds the `##` sections of `SECTIONS` in that order and no other. Its `## Safety`
//!   section, from the heading to the next `#` or `##` heading, has at most `MAX_SAFETY`
//!   lines, trailing blank lines left out.
//! - `CLAUDE.md` exists, its first line is `@AGENTS.md`, and it has at most `MAX_LINES` lines.
//! - A line with a letter or a digit appears once across the two files. A table rule, a blank
//!   line, a code line and a heading can repeat. A heading of a known section appears once.
//! - Every other `AGENTS.md`, such as a crate map, has at most `MAX_CRATE_LINES` lines.
//! - No `AGENTS.override.md` exists in any folder the walker reads. Codex reads that file in
//!   place of the `AGENTS.md` beside it, so it would hide the map from Codex alone.
//!
//! The limits are the QM-96 row of quality-measures.md. `examined` is the count of files read.

use std::collections::BTreeSet;
use std::path::Path;

use crate::checks::doc_text::{self, Says};
use crate::checks::{CheckContext, CheckOutput};
use crate::config::project::{Agents, Section};
use crate::exit::HarnessError;
use crate::markdown::{self, MdKind};
use crate::record::Finding;
use crate::walk;

const QM: &str = "QM-96";
// The limits and the `##` sections come from `[agents]` of `harness/project.toml`; the
// defaults are the first project's: 100, 20 and 40 lines and six sections.

/// The Codex file that replaces the `AGENTS.md` of its folder.
const OVERRIDES: &str = "**/AGENTS.override.md";

const SAFETY_FIX: &str = "add the ## Safety section";
/// The fix line of a Claude file whose first line is wrong.
fn claude_fix(config: &Agents) -> String {
    format!(
        "start {} with the line {}",
        config.claude_file, config.claude_import
    )
}
/// The `##` section names of `[agents] sections`, in order.
fn section_names(config: &Agents) -> String {
    let names: Vec<&str> = config
        .sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    names.join(", ")
}
/// The `##` section names of `[agents] sections`, in order, each optional one marked
/// `(optional)`, for the fix line of a missing root map.
fn sections_to_add(config: &Agents) -> String {
    let names: Vec<String> = config
        .sections
        .iter()
        .map(|section| {
            if section.required {
                section.name.clone()
            } else {
                format!("{} (optional)", section.name)
            }
        })
        .collect();
    names.join(", ")
}
/// The fix line of a section out of order.
fn order_fix(config: &Agents) -> String {
    format!("put the sections in this order: {}", section_names(config))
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
            &format!(
                "add {} with the sections {}, in this order",
                config.root_map,
                sections_to_add(config)
            ),
        )),
    }
    claude_findings(&mut output, claude.as_deref(), config);
    output
        .findings
        .extend(repeated_lines(config, agents.as_deref(), claude.as_deref()));
    for path in walk::files(ctx.root, &[doc_text::AGENTS_MAPS])? {
        if path == agents_path {
            continue;
        }
        let text = doc_text::read(ctx.root, &path)?;
        output.examined = output.examined.saturating_add(1);
        let count = text.lines().count();
        if count > config.max_nested_lines {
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
            if count > config.max_lines {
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
    if lines.len() > config.max_lines {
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
    if lines.first().map(|line| line.kind) != Some(MdKind::Heading(1)) {
        findings.push(say(
            path,
            Some(1),
            "the first line is not a `# <name>` title".to_owned(),
            &format!("start {} with # <name> and one sentence", config.root_map),
        ));
    }
    let sections: Vec<(u32, String, usize)> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.kind == MdKind::Heading(2))
        .filter_map(|(index, line)| {
            markdown::heading(&line.text).map(|(_, title)| (line.number, title.to_owned(), index))
        })
        .collect();
    findings.extend(order_findings(&sections, config));
    match safety_section(&lines) {
        None => findings.push(say(
            path,
            None,
            "no `## Safety` section".to_owned(),
            SAFETY_FIX,
        )),
        Some((number, length)) => {
            if length > config.max_safety_lines {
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
        }
    }
    findings
}

/// Unknown, missing and out-of-order `##` sections. The first section out of order is the one
/// finding for the order. A missing Safety section has its own finding.
fn order_findings(sections: &[(u32, String, usize)], config: &Agents) -> Vec<Finding> {
    let path = Path::new(&config.root_map);
    let mut findings = Vec::new();
    let mut last = 0_usize;
    let mut reported = false;
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (number, title, _) in sections {
        if !seen.insert(title) {
            findings.push(say(
                path,
                Some(*number),
                format!("a second `## {title}` section"),
                &format!("keep one ## {title} section; merge the rules into it"),
            ));
            continue;
        }
        match config
            .sections
            .iter()
            .position(|section| &section.name == title)
        {
            None => findings.push(say(
                path,
                Some(*number),
                format!("`## {title}` is not in `[agents] sections` of harness/project.toml"),
                "list the section there with required = false, or rename or remove it",
            )),
            Some(position) if position < last => {
                if !reported {
                    reported = true;
                    findings.push(say(
                        path,
                        Some(*number),
                        format!("`## {title}` comes after a section it must precede"),
                        &order_fix(config),
                    ));
                }
            }
            Some(position) => last = position,
        }
    }
    for Section { name, required } in &config.sections {
        let present = sections.iter().any(|(_, title, _)| title == name);
        if *required && !present && name != "Safety" {
            findings.push(say(
                path,
                None,
                format!("no `## {name}` section"),
                &format!("add the ## {name} section, as in harness/templates/AGENTS.md.in"),
            ));
        }
    }
    findings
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

/// Each line with a letter or a digit that already appeared in `AGENTS.md` or earlier in
/// `CLAUDE.md`.
fn repeated_lines(config: &Agents, agents: Option<&str>, claude: Option<&str>) -> Vec<Finding> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut findings = Vec::new();
    for (name, text) in [
        (config.root_map.as_str(), agents),
        (config.claude_file.as_str(), claude),
    ] {
        for line in markdown::lines(text.unwrap_or_default()) {
            let key = line.text.trim();
            let structure = matches!(line.kind, MdKind::Code | MdKind::Heading(_));
            if structure || !key.chars().any(char::is_alphanumeric) || seen.insert(key.to_owned()) {
                continue;
            }
            findings.push(say(
                Path::new(name),
                Some(line.number),
                format!("the line `{key}` repeats an earlier line"),
                &format!("remove the line; keep one copy in {}", config.root_map),
            ));
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    use crate::checks::test_support;
    use crate::fixture::Fixture;
    use crate::record::Finding;

    const CLAUDE: &str = "@AGENTS.md\n\nClaude Code reads this file.\n";

    fn agents(safety_lines: usize, extra: &str) -> String {
        let mut text = String::from("# demo\n\nA demo repository.\n\n## Safety\n\n");
        for index in 0..safety_lines {
            writeln!(text, "- Safety rule {index}.").unwrap();
        }
        text.push_str(
            "\n## Commands\n\n- `cargo xtask verify fast`: the fast gate.\n\n\
             ## Where things live\n\n| Need | Path |\n| --- | --- |\n| Docs | `docs/` |\n\n\
             ## How to work\n\n1. Read the plan.\n",
        );
        text.push_str(extra);
        text.push_str("\n## Done means\n\nThe report quotes the gate.\n");
        text
    }

    fn check(test: &str, files: &[(&str, &str)]) -> (Fixture, Vec<Finding>, u64) {
        let fixture = Fixture::new(test);
        for (path, text) in files {
            fixture.write(path, text);
        }
        let output = test_support::run(run, &fixture);
        (fixture, output.findings, output.examined)
    }

    fn fixes(findings: &[Finding]) -> Vec<&str> {
        findings
            .iter()
            .map(|finding| finding.fix.as_str())
            .collect()
    }

    #[test]
    fn planted_agents_md_form_one() {
        let text = agents(3, "").replace("## Safety\n\n", "");
        let (_, findings, _) = check(
            "planted_agents_md_form_one",
            &[("AGENTS.md", &text), ("CLAUDE.md", CLAUDE)],
        );
        assert_eq!(
            fixes(&findings),
            ["add the ## Safety section"],
            "{findings:?}"
        );
    }

    #[test]
    fn planted_agents_md_form_two() {
        let (_, findings, _) = check(
            "planted_agents_md_form_two",
            &[
                ("AGENTS.md", &agents(3, "")),
                ("CLAUDE.md", "# Claude\n\n@AGENTS.md\n"),
            ],
        );
        assert_eq!(
            fixes(&findings),
            ["start CLAUDE.md with the line @AGENTS.md"],
            "{findings:?}"
        );
    }

    #[test]
    fn clean_agents_md_passes() {
        let (_, findings, examined) = check(
            "clean_agents_md_passes",
            &[
                ("AGENTS.md", &agents(20 - 3, "")),
                ("CLAUDE.md", CLAUDE),
                ("crates/a/AGENTS.md", "# a\n\nThe a crate.\n"),
            ],
        );
        assert_eq!(findings, []);
        assert_eq!(examined, 3);
    }

    /// An `AGENTS.md` of exactly `total` lines, padded with numbered steps.
    fn agents_of_length(total: usize) -> String {
        let base = agents(3, "").lines().count();
        let mut extra = String::new();
        for index in 2..total.saturating_sub(base).saturating_add(2) {
            writeln!(extra, "{index}. Step {index}.").unwrap();
        }
        let text = agents(3, &extra);
        assert_eq!(text.lines().count(), total);
        text
    }

    #[test]
    fn clean_agents_md_100_lines_pass() {
        let (_, findings, _) = check(
            "clean_agents_md_100_lines_pass",
            &[("AGENTS.md", &agents_of_length(100)), ("CLAUDE.md", CLAUDE)],
        );
        assert_eq!(findings, []);
    }

    #[test]
    fn clean_agents_md_safety_20_lines_pass() {
        let text = agents(18, "");
        let (_, findings, _) = check(
            "clean_agents_md_safety_20_lines_pass",
            &[("AGENTS.md", &text), ("CLAUDE.md", CLAUDE)],
        );
        assert_eq!(findings, []);
    }

    #[test]
    fn planted_agents_md_second_safety_section() {
        let text = agents(3, "\n## Safety\n\n- Again.\n");
        let (_, findings, _) = check(
            "planted_agents_md_second_safety_section",
            &[("AGENTS.md", &text), ("CLAUDE.md", CLAUDE)],
        );
        assert_eq!(
            fixes(&findings),
            ["keep one ## Safety section; merge the rules into it"],
            "{findings:?}"
        );
    }

    #[test]
    fn repeated_code_lines_are_not_findings() {
        let claude = format!("{CLAUDE}\n```text\ncargo xtask verify fast\n```\n");
        let text = agents(3, "\n```text\ncargo xtask verify fast\n```\n");
        let (_, findings, _) = check(
            "agents_md_repeated_code_lines",
            &[("AGENTS.md", &text), ("CLAUDE.md", &claude)],
        );
        assert_eq!(findings, []);
    }

    #[test]
    fn planted_agents_md_101_lines() {
        let text = agents_of_length(101);
        let (_, findings, _) = check(
            "planted_agents_md_101_lines",
            &[("AGENTS.md", &text), ("CLAUDE.md", CLAUDE)],
        );
        assert_eq!(
            fixes(&findings),
            ["cut AGENTS.md to 100 lines; move detail into the linked docs"],
            "{findings:?}"
        );
    }

    #[test]
    fn planted_agents_md_sections_out_of_order() {
        let text = agents(3, "")
            .replace("## Commands\n", "## Placeholder\n")
            .replace("## How to work\n", "## Commands\n")
            .replace("## Placeholder\n", "## How to work\n");
        let (_, findings, _) = check(
            "planted_agents_md_sections_out_of_order",
            &[("AGENTS.md", &text), ("CLAUDE.md", CLAUDE)],
        );
        assert_eq!(
            fixes(&findings),
            [
                "put the sections in this order: Safety, Commands, Where things live, How to work, \
                 Rules easy to get wrong here, Done means"
            ],
            "{findings:?}"
        );
    }

    #[test]
    fn planted_agents_md_repeated_line() {
        let claude = format!("{CLAUDE}- Safety rule 1.\n");
        let (_, findings, _) = check(
            "planted_agents_md_repeated_line",
            &[("AGENTS.md", &agents(3, "")), ("CLAUDE.md", &claude)],
        );
        assert_eq!(
            fixes(&findings),
            ["remove the line; keep one copy in AGENTS.md"],
            "{findings:?}"
        );
        assert_eq!(findings[0].line, Some(4));
    }

    #[test]
    fn planted_agents_md_safety_21_lines() {
        let (_, findings, _) = check(
            "planted_agents_md_safety_21_lines",
            &[("AGENTS.md", &agents(21 - 2, "")), ("CLAUDE.md", CLAUDE)],
        );
        assert_eq!(
            fixes(&findings),
            ["cut the Safety section to 20 lines; link the rule instead"],
            "{findings:?}"
        );
    }

    #[test]
    fn planted_agents_md_crate_file_41_lines() {
        let crate_file = format!("# a\n\n{}", "A line.\n".repeat(39));
        let (_, findings, _) = check(
            "planted_agents_md_crate_file_41_lines",
            &[
                ("AGENTS.md", &agents(3, "")),
                ("CLAUDE.md", CLAUDE),
                ("crates/a/AGENTS.md", &crate_file),
            ],
        );
        assert_eq!(
            fixes(&findings),
            ["cut this AGENTS.md to 40 lines; link the detail instead"],
            "{findings:?}"
        );
    }

    #[test]
    fn planted_agents_md_claude_101_lines() {
        let mut claude = String::from(CLAUDE);
        for index in 0..98 {
            writeln!(claude, "Claude note {index}.").unwrap();
        }
        let (_, findings, _) = check(
            "planted_agents_md_claude_101_lines",
            &[("AGENTS.md", &agents(3, "")), ("CLAUDE.md", &claude)],
        );
        assert_eq!(
            fixes(&findings),
            ["cut CLAUDE.md to 100 lines; keep shared lines in AGENTS.md"],
            "{findings:?}"
        );
    }

    #[test]
    fn planted_agents_md_override_file() {
        let (_, findings, _) = check(
            "planted_agents_md_override_file",
            &[
                ("AGENTS.md", &agents(3, "")),
                ("CLAUDE.md", CLAUDE),
                ("AGENTS.override.md", "# override\n"),
                ("crates/a/AGENTS.override.md", "# override\n"),
            ],
        );
        let paths: Vec<_> = findings
            .iter()
            .map(|finding| (finding.qm.as_str(), finding.path.as_deref()))
            .collect();
        assert_eq!(
            fixes(&findings),
            [
                "delete AGENTS.override.md; Codex reads it in place of AGENTS.md",
                "delete AGENTS.override.md; Codex reads it in place of AGENTS.md"
            ],
            "{findings:?}"
        );
        assert_eq!(
            paths,
            [
                ("QM-96", Some(Path::new("AGENTS.override.md"))),
                ("QM-96", Some(Path::new("crates/a/AGENTS.override.md")))
            ],
            "{findings:?}"
        );
    }

    #[test]
    fn missing_files_are_findings() {
        let (_, findings, examined) = check("agents_md_missing_files", &[("README.md", "x\n")]);
        assert_eq!(
            fixes(&findings),
            [
                "add AGENTS.md with the sections Safety, Commands, Where things live, How to work, \
                 Rules easy to get wrong here (optional), Done means, in this order",
                "add CLAUDE.md whose first line is @AGENTS.md"
            ]
        );
        assert_eq!(examined, 0);
    }
}
