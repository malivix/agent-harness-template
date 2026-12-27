//! The adapter `coverage`: which lines and branches ran when the tests of the project ran.
//!
//! It starts no tool. It reads the reports that the steps of the project have written: LCOV, which
//! the coverage tools of Rust, Python and TypeScript write, and the profile of `go test`. It says
//! what the report says and joins nothing: only the unit knows the functions.

use std::collections::HashSet;
use std::path::Path;

use super::tool_reports::{Form, REPORT, text_of};
use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;

mod go_profile;
mod lcov;
mod ran_lines;
mod report_root;

use ran_lines::RanLines;
use report_root::ReportRoot;

/// The adapter.
pub(super) const ADAPTER: Coverage = Coverage;

/// The adapter for coverage reports.
#[derive(Clone, Copy, Debug)]
pub(super) struct Coverage;

impl Adapter for Coverage {
    fn name(&self) -> &'static str {
        "coverage"
    }

    fn reads_reports(&self) -> bool {
        true
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Ok(answer(request))
    }
}

/// The files of a report, or why it cannot be read.
type Loaded = Result<Vec<RanLines>, Reason>;

fn answer(request: &Request) -> Evidence {
    let mut evidence = Evidence::begin(request, "reports", env!("CARGO_PKG_VERSION"));
    let root = super::project_root(request);
    // Only the changed files are judged, and a report of a large project fills the answer.
    let changed: HashSet<&str> = request.changed.iter().map(|file| &*file.path).collect();
    let wanted = (root != Path::new(&request.folder)).then_some(&changed);
    // Several rows read the same reports.
    let mut read: Vec<(&str, Loaded)> = Vec::new();
    for row in &request.rows {
        let items = request.items.get(row).map_or(&[][..], Vec::as_slice);
        if items.is_empty() {
            let left = LeftOut::new(row, LeftOut::WHOLE_ROW, Reason::ToolAbsent);
            evidence.left_out.push(left);
        }
        for item in items {
            if !read.iter().any(|(name, _)| name == item) {
                let path = Path::new(item.strip_prefix(REPORT).unwrap_or(item));
                read.push((item, load(path, root)));
            }
            let mut known = read.iter().filter(|(name, _)| name == item);
            match known.next().map(|(_, seen)| seen) {
                Some(Ok(files)) => {
                    let is_wanted =
                        |file: &&RanLines| wanted.is_none_or(|own| own.contains(&*file.path));
                    let files = files.iter().filter(is_wanted);
                    evidence
                        .facts
                        .extend(files.flat_map(|file| facts(row, item, file)));
                    let done = evidence.done.entry(row.clone());
                    done.or_default().push(item.clone());
                }
                Some(Err(reason)) => evidence.left_out.push(LeftOut::new(row, item, *reason)),
                None => {}
            }
        }
    }
    for probe in &request.probes {
        let folder = Path::new(&request.folder).join(&probe.folder);
        if let Some(files) = probed(&folder) {
            let own = files
                .iter()
                .flat_map(|file| facts(&probe.row, &probe.id, file));
            evidence.probe_facts.insert(probe.id.clone(), own.collect());
        }
    }
    evidence
}

/// What the reports at the top of a probe say, or `None` when one of them is not whole.
fn probed(folder: &Path) -> Option<Vec<RanLines>> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder).ok()? {
        let path = entry.ok()?.path();
        if Form::of(&path) == Some(Form::Coverage) {
            all.extend(load(&path, folder).ok()?);
        }
    }
    Some(all)
}

fn load(path: &Path, root: &Path) -> Loaded {
    let text = text_of(path)?;
    let place = ReportRoot::new(path, root);
    if text.starts_with("mode:") {
        go_profile::read(&text, &place)
    } else {
        lcov::read(&text, &place)
    }
}

/// What the unit reads.
///
/// | Unit | Line | Value |
/// | --- | --- | --- |
/// | `ran`, `missed` | the first of lines that follow each other | how many they are |
/// | `function` | its first line | 1 when it ran |
/// | `branch` | that of the decision; the name is that of the way out | 1 when it was taken |
fn facts(row: &str, item: &str, file: &RanLines) -> Vec<EvidenceFact> {
    let fact = |unit: &str, line: u32, value: u32, way: Option<&String>| EvidenceFact {
        row: row.to_owned(),
        item: item.to_owned(),
        path: Some(file.path.clone()),
        line: Some(line),
        value: f64::from(value),
        base: None,
        unit: Some(unit.to_owned()),
        tries: None,
        name: way.cloned(),
        text: None,
    };
    // One fact for each line would fill the answer of a large change.
    let mut runs: Vec<(u32, u32, bool)> = Vec::new();
    for (&line, &ran) in &file.lines {
        match runs.last_mut() {
            Some((first, count, same)) if *same == ran && *first + *count == line => *count += 1,
            _ => runs.push((line, 1, ran)),
        }
    }
    let lines = runs.into_iter().map(|(first, count, ran)| {
        let unit = if ran { "ran" } else { "missed" };
        fact(unit, first, count, None)
    });
    let functions = file.functions.iter();
    let functions = functions.map(|(line, ran)| fact("function", *line, u32::from(*ran), None));
    // Only one row reads them, and there are more of them than of all the rest.
    let branches = file.branches.iter().filter(|_| row == "branch-coverage");
    let branches =
        branches.map(|((line, way), ran)| fact("branch", *line, u32::from(*ran), Some(way)));
    lines.chain(functions).chain(branches).collect()
}

#[cfg(test)]
mod tests;
