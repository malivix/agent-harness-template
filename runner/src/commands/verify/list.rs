//! A preview of the plan. No run folder, tool probes, checks or saved passes.

use std::ffi::OsString;
use std::path::Path;

use super::{ExitCode, HarnessError, PlannedStep, Report, Verdict, one, text};
use crate::config::gates::{Action, Step};
use crate::message::plain;
use crate::verify::uses::{Uses, uses};
use crate::workspace::Workspace;

pub(super) fn show() -> Result<Report, HarnessError> {
    let vars: Vec<_> = std::env::vars_os().collect();
    let mut lines = vec!["Project checks before tool and cache checks".to_owned()];
    let workspace = std::env::current_dir()
        .ok()
        .and_then(|here| crate::workspace::root_of(&here));
    if let Some(root) = workspace {
        for repo in Workspace::load(&root)?.repos() {
            lines.push(plain(&format!("== repo {} ==", repo.name)));
            lines.extend(project(&repo.dir, &vars)?);
        }
    } else {
        lines.extend(project(&crate::repo::toplevel()?, &vars)?);
    }
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}

fn project(root: &Path, vars: &[(OsString, OsString)]) -> Result<Vec<String>, HarnessError> {
    let options = super::parse_options(&[])?;
    let inputs = super::selected_inputs(root, &options, vars)?;
    let planned = one::plan(root, &inputs, &options)?;
    let down = super::ci_is_down(inputs.place, vars);
    let rest = one::ci_plan(root, &inputs, &options)?;
    let has_ci = !down && inputs.snapshot.is_none() && inputs.project.forge.kind != "none";
    let mut lines = Vec::new();
    let candidates: Vec<_> = one::candidates(&inputs.branch).collect();
    // The planner can restore a required check from the base, even after its
    // declaration was removed. A check moved between local and CI still appears once.
    let extra = planned.iter().chain(&rest).map(|p| &p.step);
    let mut seen = std::collections::BTreeSet::new();
    for step in candidates
        .iter()
        .chain(extra)
        .filter(|s| seen.insert(&s.id))
    {
        let own = |p: &&PlannedStep| p.step.id == step.id && p.verdict != Verdict::Removed;
        let local = planned.iter().find(own);
        let remote = rest.iter().find(own);
        let selected = local.or(remote);
        let reason = if let Some(entry) = selected {
            let when = if local.is_some() {
                "selected locally"
            } else if has_ci {
                "CI"
            } else if one::forge_only(&entry.step) {
                "needs CI with access to approvals"
            } else {
                "no CI, run by name"
            };
            selection(entry, inputs.first_run.as_deref(), when)
        } else if !candidates.iter().any(|s| s.id == step.id) {
            "removed on this branch".to_owned()
        } else if uses(root, step) == Uses::Covered {
            text::reason("another step covers it", None)
        } else if inputs.branch.scheduled.iter().any(|s| s.id == step.id) {
            "scheduled".to_owned()
        } else {
            "run by name".to_owned()
        };
        let actual = selected.map_or(step, |entry| &entry.step);
        let report = if crate::verify::render::only_reports(actual, &inputs.quality) {
            " (report only)"
        } else {
            ""
        };
        lines.push(plain(&format!(
            "{}  {}  [{reason}]{report}",
            step.id,
            purpose(actual)
        )));
    }
    Ok(lines)
}

fn selection(entry: &PlannedStep, first_run: Option<&str>, when: &str) -> String {
    match &entry.verdict {
        Verdict::Run => when.to_owned(),
        Verdict::Skip(why) | Verdict::Lost(why) | Verdict::Broken(why) => {
            text::reason(why, first_run)
        }
        Verdict::Missing(tool) => tool.fact.clone(),
        Verdict::Defer => "CI".to_owned(),
        Verdict::CiUnavailable => "CI unavailable".to_owned(),
        Verdict::Removed => "removed on this branch".to_owned(),
    }
}

fn purpose(step: &Step) -> String {
    let id = match &step.action {
        Action::Program { program, .. } => return format!("Run {program}"),
        Action::Check(id) => id.as_str(),
    };
    match id {
        "agents-md" => "Check instructions for agents",
        "links" => "Check links between local files",
        "commits" => "Review commit messages",
        "test-integrity" => "Find removed tests and weakened assertions",
        "test-lists" => "Compare test names with the previous revision",
        "generated-drift" => "Find generated files that need updating",
        "protected-diff" => "Check approval for changes to protected files",
        "unsafe-scope" => "Check where unsafe Rust is used",
        "secrets" => "Check for accidentally included secrets",
        "duplicates" => "Find repeated code",
        "measures" => "Report what changed across project measures",
        "mutants" => "Try small changes to see which tests notice",
        "fetch-lists" => "Import release dates for the measures",
        _ => id,
    }
    .to_owned()
}
