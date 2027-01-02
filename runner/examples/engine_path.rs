//! Runs the measure engine over a folder from the list of files to the store, and prints how much
//! it found and how long each step took. Nothing is judged.
//!
//! Start it with `cargo run --release --example engine_path -- <folder> <folder for the store>`.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use harness_runner::engine::answer::Reason;
use harness_runner::engine::facts::{FactGroup, FactSet, FileId, Link, SideSet, SourceSet};
use harness_runner::engine::{
    Checkout, Graph, HistoryScope, Limits, Project, ReadPlan, Work, changed_since, commit_lines,
    history, read, sources,
};
use harness_runner::formats::{project_settings, read_side};
use harness_runner::message::Message;
use harness_runner::store::{Store, StoreMode};

type Done<T = ()> = Result<T, Box<dyn Error>>;

fn main() -> Done {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [root, store] = arguments.as_slice() else {
        return Err("give a folder and a folder for the store".into());
    };
    let limits = Limits::gate();
    let mut clock = Clock(Instant::now());
    let set = Arc::new(sources(root, None, &limits).map_err(said)?);
    clock.say("list", &format!("{} files", set.files.len()))?;

    let needs = FactSet::of(&[
        FactGroup::Imports,
        FactGroup::Links,
        FactGroup::Copies,
        FactGroup::Flow,
        FactGroup::DefUse,
    ]);
    let work = Work::new(u64::MAX, None, needs);
    let bytes = Checkout::open(&set).map_err(said)?;
    let formats = read_side(&set, SideSet::HEAD, &bytes, &work, limits.threads);
    let settings = project_settings(&formats, &set, SideSet::HEAD);
    let (packages, unread) = (settings.packages.len(), settings.gaps.len());
    clock.say(
        "settings",
        &format!("{packages} packages, {unread} not read"),
    )?;

    let plan = ReadPlan {
        units: &[],
        needs,
        settings: vec![settings],
    };
    let reading = read(&set, &bytes, plan, &limits).map_err(said)?;
    let counts = reading.counts;
    let what = format!(
        "{} files, {} kB, {} tokens, {} not read",
        counts.files,
        counts.bytes / 1000,
        counts.tokens,
        reading.gaps.files.len()
    );
    clock.say("read", &what)?;
    print_gaps(&reading.head)?;
    let changed = changed_since(&set).map_err(said)?;
    let changes = changed.files.len() + changed.list.len();
    clock.say("second look", &format!("{changes} changed"))?;
    joined(&reading.head, &work, &mut clock)?;
    links(&reading.head, &work, &mut clock)?;
    flows(&reading.head, &work, &mut clock)?;
    for round in ["history", "history again"] {
        past(&set, store, (&work, &mut clock), round)?;
    }
    Ok(())
}

fn joined(project: &Project, work: &Work, clock: &mut Clock) -> Done {
    let found = project.imports(work).map_err(said)?;
    let (edges, outside) = (found.edges.len(), found.outside.len());
    let unresolved = found.unresolved.len();
    let counts = format!("{edges} edges, {outside} outside, {unresolved} unresolved");
    clock.say("imports", &counts)?;
    let pairs: Vec<(u32, u32)> = found
        .edges
        .iter()
        .map(|edge| (edge.from.0, edge.to.0))
        .collect();
    let count = u32::try_from(project.sources().files.len())?;
    let graph = Graph::from_edges(count, &pairs).map_err(said)?;
    let parts = graph.components(work).map_err(said)?;
    let mut sizes = vec![0_u32; parts.count as usize];
    for &part in &parts.of {
        sizes[part as usize] += 1;
    }
    sizes.retain(|&size| size > 1);
    let largest = sizes.iter().max().copied().unwrap_or(0);
    let what = format!("{} cycles, {largest} files in the largest", sizes.len());
    clock.say("graph", &what)?;
    let mut files: BTreeMap<String, usize> = BTreeMap::new();
    for own in &found.unresolved {
        *files
            .entry(own.gap(project).path.display().to_string())
            .or_default() += 1;
    }
    for (path, times) in files.iter().take(20) {
        Message::Line(format!("  {times} unresolved in {path}")).show()?;
    }
    Ok(())
}

fn links(project: &Project, work: &Work, clock: &mut Clock) -> Done {
    project.uses(work).map_err(said)?;
    clock.say("names", "joined")?;
    let links = project.links(work).map_err(said)?;
    clock.say("calls", "joined")?;
    let mut counts = [0_usize; 5];
    for (file, row) in calls(project) {
        counts[match links.target(harness_runner::engine::facts::RowRef { file, row }) {
            Link::Certain(_) => 0,
            Link::Doubtful { .. } => 1,
            Link::Missing => 2,
            Link::Local => 3,
            Link::Outside(_) => 4,
        }] += 1;
    }
    let [certain, doubtful, missing, local, outside] = counts;
    let what = format!(
        "{certain} certain, {doubtful} doubtful, {missing} missing, {local} local, {outside} outside"
    );
    clock.say("targets", &what)?;
    project.copies(work).map_err(said)?;
    clock.say("copies", "joined")
}

/// Every call of the project.
fn calls(project: &Project) -> impl Iterator<Item = (FileId, u32)> + '_ {
    let records = project.records().iter();
    records.flat_map(|record| {
        (0_u32..)
            .zip(&record.calls)
            .map(|(row, _)| (record.file, row))
    })
}

fn flows(project: &Project, work: &Work, clock: &mut Clock) -> Done {
    let kept = project.kept(work).map_err(said)?;
    let mut failed: BTreeMap<Reason, usize> = BTreeMap::new();
    for own in kept {
        if let Err(reason) = project.def_use(own.row, work) {
            *failed.entry(reason).or_default() += 1;
        }
    }
    clock.say(
        "flow",
        &format!("{} functions, failed {failed:?}", kept.len()),
    )
}

fn past(set: &SourceSet, store: &Path, (work, clock): (&Work, &mut Clock), name: &str) -> Done {
    let kept = Store::open(store, StoreMode::On { max_bytes: 1 << 28 });
    let year = history(set, HistoryScope::Year, &kept, work).map_err(said)?;
    let lines = commit_lines(set, &year, &kept, work).map_err(said)?;
    let report = kept.finish();
    let what = format!(
        "{} commits, {} with lines, {} rows stored, notes {:?}",
        year.commits.len(),
        lines.len(),
        report.added,
        report.notes
    );
    clock.say(name, &what)?;
    Ok(())
}

fn print_gaps(project: &Project) -> Done {
    let with_gaps = project
        .records()
        .iter()
        .filter(|record| !record.gaps.is_empty());
    for record in with_gaps {
        let path = project.sources().file(record.file).map(|file| &file.path);
        Message::Line(format!("  {} gaps in {path:?}", record.gaps.len())).show()?;
    }
    Ok(())
}

fn said(error: impl Debug) -> String {
    format!("{error:?}")
}

/// Prints a step with the time since the last one.
struct Clock(Instant);

impl Clock {
    fn say(&mut self, step: &str, what: &str) -> Done {
        let time = self.0.elapsed().as_secs_f64() * 1e3;
        Message::Line(format!("{step}: {time:.1} ms, {what}")).show()?;
        self.0 = Instant::now();
        Ok(())
    }
}
