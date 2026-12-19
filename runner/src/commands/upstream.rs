//! `harness upstream <proposal> [--to <template-dir>]` (design D-7 item 6, finding S12): exports
//! a harness change proposal whose target is the engine, so it goes to the template repository
//! instead of into this project.
//!
//! The export is the proposal text after a header and an evidence summary: whether the ledger
//! chain verifies, the records by kind, and the records on the proposal's `Rule:`. With `--to`
//! it writes `<template-dir>/docs/harness/upstream/<date>-<project>-<slug>.md`, where the slug
//! is the proposal's file name without its date, and refuses to overwrite a file there. Without
//! `--to` it prints the export. It never commits, pushes or opens a pull request: a person or
//! an agent in the template repository takes it from there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Report;
use crate::exit::{ExitCode, HarnessError};

pub(super) const USAGE: &str = "usage: harness upstream <proposal.md> [--to <template-dir>]";

/// The export folder, relative to the template repository.
pub(super) const FOLDER: &str = "docs/harness/upstream";

fn usage(text: &str) -> HarnessError {
    HarnessError::Usage(format!("{text}\n{USAGE}"))
}

/// The parsed command line.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    proposal: PathBuf,
    to: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Options, HarnessError> {
    let mut proposal = None;
    let mut to = None;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if word == "--to" {
            let folder = words.next().ok_or_else(|| usage("`--to` needs a folder"))?;
            to = Some(PathBuf::from(folder));
        } else if word.starts_with('-') {
            return Err(usage(&format!("unknown flag `{word}`")));
        } else if proposal.replace(PathBuf::from(word)).is_some() {
            return Err(usage("name one proposal"));
        }
    }
    let proposal = proposal.ok_or_else(|| usage("name the proposal file"))?;
    Ok(Options { proposal, to })
}

/// Runs the command at the current root with the real clock.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let options = parse(args)?;
    let root = super::ledger_cmd::here()?;
    let here = std::env::current_dir().unwrap_or_else(|_| root.clone());
    run_in(&root, &here, &options, crate::clock::now())
}

fn run_in(root: &Path, here: &Path, options: &Options, now: u64) -> Result<Report, HarnessError> {
    let path = here.join(&options.proposal);
    let text = std::fs::read_to_string(&path).map_err(|error| {
        usage(&format!(
            "cannot read the proposal {}: {error}",
            path.display()
        ))
    })?;
    let date: String = crate::clock::utc_time(now).chars().take(10).collect();
    let project = slug(&crate::ledger::repo_name(root));
    let export = export(root, &path, &text, &date);
    let Some(folder) = &options.to else {
        return Ok(Report {
            lines: export.lines().map(str::to_owned).collect(),
            code: ExitCode::Success,
        });
    };
    let template = here.join(folder);
    if !template.is_dir() {
        return Err(usage(&format!(
            "the template folder {} does not exist",
            template.display()
        )));
    }
    let name = format!("{date}-{project}-{}.md", proposal_slug(&path));
    let target = template.join(FOLDER).join(&name);
    if target.exists() {
        return Err(usage(&format!(
            "{} exists already; remove it or export later",
            target.display()
        )));
    }
    let failed = |error: std::io::Error| HarnessError::Environment {
        what: format!("cannot write {}: {error}", target.display()),
        install: format!("check that {} is writable", template.join(FOLDER).display()),
    };
    std::fs::create_dir_all(template.join(FOLDER)).map_err(failed)?;
    std::fs::write(&target, export).map_err(failed)?;
    Ok(Report {
        lines: vec![
            format!("upstream: wrote {}", target.display()),
            "upstream: nothing was committed or pushed; open the change in the template \
             repository"
                .to_owned(),
        ],
        code: ExitCode::Success,
    })
}

/// The export text of the proposal `text` read from `path`, for the project at `root`.
fn export(root: &Path, path: &Path, text: &str, date: &str) -> String {
    let title = text
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .unwrap_or("harness change");
    let shown = path
        .strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string();
    format!(
        "# Upstream: {title}\n\n\
         Status: **Proposed** (exported by `harness upstream`, {date})\n\
         From: {} (harness {})\n\
         Proposal: {shown}\n\n\
         ## Evidence summary\n\n{}\n\n\
         ## Proposal\n\n{}\n",
        crate::ledger::repo_name(root),
        env!("CARGO_PKG_VERSION"),
        evidence(root, rule_of(text)).join("\n"),
        text.trim_end()
    )
}

/// The `Rule:` line of a proposal.
fn rule_of(text: &str) -> Option<&str> {
    text.lines()
        .find_map(|line| line.strip_prefix("Rule:"))
        .map(str::trim)
        .filter(|rule| !rule.is_empty())
}

/// The evidence summary lines: the chain, the records by kind, the records on `rule`.
fn evidence(root: &Path, rule: Option<&str>) -> Vec<String> {
    let (faults, checked) = crate::ledger::verify_chain(root);
    let chain = if faults.is_empty() {
        format!("- Ledger: the chain and its anchor verify; {checked} records checked.")
    } else {
        format!(
            "- Ledger: does not verify ({} faults in {checked} records); treat the evidence as \
             unverified. First fault: {}",
            faults.len(),
            faults.first().map_or("", String::as_str)
        )
    };
    let lines = crate::ledger::read_all(root);
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for line in &lines {
        *kinds.entry(line.kind.as_str()).or_default() += 1;
    }
    let by_kind = if kinds.is_empty() {
        "none".to_owned()
    } else {
        kinds
            .iter()
            .map(|(kind, count)| format!("{kind} {count}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut out = vec![chain, format!("- Records by kind: {by_kind}.")];
    if let Some(rule) = rule {
        let on_rule = lines
            .iter()
            .filter(|line| line.kind != crate::ledger::NOTE)
            .filter(|line| line.entry.check == rule || line.entry.rules.iter().any(|r| r == rule))
            .count();
        out.push(format!(
            "- Records on `{rule}` (notes left out): {on_rule}."
        ));
    }
    out
}

/// The file name of `path` without a leading `YYYY-MM-DD-` and the `.md` extension.
fn proposal_slug(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    let dated = stem.len() > 11
        && stem.bytes().take(10).enumerate().all(|(at, byte)| {
            if at == 4 || at == 7 {
                byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        });
    let rest = if dated {
        stem.get(11..).unwrap_or_default()
    } else {
        stem.as_str()
    };
    slug(rest)
}

/// `text` in lower case with every run of other characters than letters and digits one `-`.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "proposal".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use crate::ledger::{Class, Entry};

    const NOW: u64 = 1_795_000_000;
    const PROPOSAL: &str = "# Proposal: gate `QM-05` (fmt)\n\nStatus: **Proposed**\nRule: QM-05\n\n\
                            ## Change\n\nMake it a gate.\n";

    fn options(words: &[&str]) -> Options {
        parse(
            &words
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>(),
        )
        .unwrap()
    }

    #[test]
    fn exports_into_the_template_folder_once_and_prints_without_one() {
        let project = Fixture::new("upstream_project");
        let root = project.root();
        project.write(
            "docs/harness/proposals/2026-11-18-gate-fmt-qm-05.md",
            PROPOSAL,
        );
        for _ in 0..2 {
            let mut entry = Entry::new("verify", "fmt", Class::Fmt, NOW);
            entry.rules = vec!["QM-05".to_owned()];
            crate::ledger::append(root, &entry).unwrap();
        }
        let template = Fixture::new("upstream_template");
        let to = template.root().to_string_lossy().into_owned();
        let proposal = "docs/harness/proposals/2026-11-18-gate-fmt-qm-05.md";
        let report = run_in(root, root, &options(&[proposal, "--to", &to]), NOW).unwrap();
        let target = template
            .root()
            .join(FOLDER)
            .join("2026-11-18-upstream-project-gate-fmt-qm-05.md");
        assert_eq!(
            report.lines[0],
            format!("upstream: wrote {}", target.display())
        );
        let text = std::fs::read_to_string(&target).unwrap();
        assert!(
            text.starts_with("# Upstream: Proposal: gate `QM-05` (fmt)\n"),
            "{text}"
        );
        assert!(
            text.contains("the chain and its anchor verify; 2 records checked"),
            "{text}"
        );
        assert!(text.contains("- Records by kind: verify 2."), "{text}");
        assert!(
            text.contains("- Records on `QM-05` (notes left out): 2."),
            "{text}"
        );
        assert!(text.contains("## Proposal\n\n# Proposal: gate"), "{text}");
        run_in(root, root, &options(&[proposal, "--to", &to]), NOW).unwrap_err();
        let printed = run_in(root, root, &options(&[proposal]), NOW).unwrap();
        assert!(
            printed.lines[0].starts_with("# Upstream: "),
            "{:?}",
            printed.lines
        );
    }

    #[test]
    fn bad_command_lines_are_refused() {
        parse(&[]).unwrap_err();
        parse(&["a.md".to_owned(), "b.md".to_owned()]).unwrap_err();
        parse(&["a.md".to_owned(), "--to".to_owned()]).unwrap_err();
        assert_eq!(proposal_slug(Path::new("x/2026-11-18-a_b.md")), "a-b");
        assert_eq!(proposal_slug(Path::new("plain.md")), "plain");
    }
}
