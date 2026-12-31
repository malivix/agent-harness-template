//! Show the number of jobs affected by each kind of CI practice.
use super::{Answers, Files, MeasureId, Reason, Tree, View, workflow};
use crate::engine::answer::{Finding, LineRange, Place};
use crate::engine::facts::SideSet;
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("ci-smells");

#[derive(Default)]
struct Jobs {
    examined: u64,
    kinds: BTreeMap<&'static str, (Place, u64)>,
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let files = Files::new(view.formats()?);
    let mut jobs = Jobs::default();
    for (id, file) in view.sources().numbered() {
        if !file.side.has(SideSet::HEAD) || !file.class.may_get_finding() || !workflow(&file.path) {
            continue;
        }
        match files.tree(&file.path) {
            Err(gap) => out.unknown(ROW, gap),
            Ok(tree) => {
                view.work().draw(1 + tree.yaml.nodes.len() as u64)?;
                out.inspected(ROW, SideSet::HEAD, id);
                for group in tree.roots("jobs") {
                    for &job in &tree.children[group] {
                        jobs.visit(&tree, job, out);
                    }
                }
            }
        }
    }
    out.looked(ROW, jobs.examined);
    for (kind, (place, n)) in jobs.kinds {
        let noun = if n == 1 { "job" } else { "jobs" };
        out.finding(ROW, Finding::new(place, format!("{n} {noun} {kind}.")));
    }
    Ok(())
}

impl Jobs {
    fn visit(&mut self, tree: &Tree<'_>, job: usize, out: &mut Answers<'_>) {
        let Some(steps) = tree.child(job, "steps") else {
            return;
        };
        if disabled(tree, job) {
            return;
        }
        self.examined += 1;
        let mut record = |kind| {
            let at = LineRange::one(tree.yaml.nodes[job].line);
            self.kinds
                .entry(kind)
                .or_insert_with(|| (Place::lines(&tree.yaml.path, at).named(kind), 0))
                .1 += 1;
        };
        if tree.child(job, "<<").is_some() {
            out.unknown(ROW, location(tree, job).gap(Reason::UnknownForm));
        } else if tree.child(job, "timeout-minutes").is_none() {
            record("without timeout-minutes");
        }
        let steps = tree.children[steps]
            .iter()
            .copied()
            .filter(|&i| !disabled(tree, i));
        let report = [tree.key(job), tree.field(job, "name")]
            .into_iter()
            .flatten()
            .any(|s| {
                s.eq_ignore_ascii_case("report-only") || s.eq_ignore_ascii_case("report only")
            });
        if !report {
            let mut always = false;
            for i in std::iter::once(job).chain(steps.clone()) {
                if let Some(key) = tree.child(i, "continue-on-error") {
                    match tree.text(key).map(expression) {
                        Some(s) if s.eq_ignore_ascii_case("true") => always = true,
                        Some(s) if s.eq_ignore_ascii_case("false") => (),
                        _ => out.unknown(ROW, location(tree, key).gap(Reason::UnknownForm)),
                    }
                }
            }
            if always {
                record("with unconditional continue-on-error");
            }
        }
        if steps
            .clone()
            .any(|i| tree.field(i, "run").is_some_and(builds))
            && !steps.clone().any(|i| caches(tree, i))
        {
            record("without a recognized dependency cache");
        }
    }
}

fn location(tree: &Tree<'_>, i: usize) -> Place {
    Place::lines(&tree.yaml.path, LineRange::one(tree.yaml.nodes[i].line))
}

fn expression(s: &str) -> &str {
    s.strip_prefix("${{")
        .and_then(|v| v.strip_suffix("}}"))
        .unwrap_or(s)
        .trim()
}

fn disabled(tree: &Tree<'_>, i: usize) -> bool {
    tree.field(i, "if")
        .is_some_and(|s| expression(s).eq_ignore_ascii_case("false"))
}

fn builds(run: &str) -> bool {
    run.lines().any(|line| {
        let mut words = line.split_whitespace();
        matches!(
            (words.next(), words.next()),
            (
                Some("cargo" | "go"),
                Some("test" | "build" | "check" | "fetch" | "clippy" | "mod")
            ) | (
                Some("npm" | "pnpm" | "yarn" | "uv" | "pip" | "pip3" | "poetry"),
                Some("install" | "ci" | "sync" | "build" | "test")
            )
        )
    })
}

fn caches(tree: &Tree<'_>, step: usize) -> bool {
    let Some((action, _)) = tree.field(step, "uses").and_then(|s| s.split_once('@')) else {
        return false;
    };
    let cache = tree
        .child(step, "with")
        .and_then(|i| tree.field(i, "cache"));
    match action.to_ascii_lowercase().as_str() {
        "actions/cache"
        | "actions/cache/restore"
        | "actions/cache/save"
        | "swatinem/rust-cache" => true,
        "actions/setup-go" => cache != Some("false"),
        "actions/setup-node" | "actions/setup-python" | "actions/setup-java" => {
            !matches!(cache, None | Some("" | "false"))
        }
        _ => false,
    }
}
