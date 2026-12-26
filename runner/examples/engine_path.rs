//! Runs the measure engine over a folder from the list of files to the store, and prints how much
//! it found and how long each step took. Nothing is judged.
//!
//! Start it with `cargo run --release --example engine_path -- <folder> <folder for the store>`.
//!
//! It reads only `Cargo.toml` as a manifest. In other languages an import of a package of the
//! project is so among the unresolved ones.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use harness_runner::engine::facts::{FactGroup, FactSet, SourceLanguage, SourceSet};
use harness_runner::engine::{
    Checkout, Dependency, Graph, HistoryScope, Limits, Project, ProjectSettings, ReadPlan,
    SourcePackage, Work, changed_since, commit_lines, history, read, sources,
};
use harness_runner::output;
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

    let needs = FactSet::of(&[FactGroup::Imports]);
    let plan = ReadPlan {
        units: &[],
        needs,
        settings: vec![crates(root, &set)?],
    };
    let reading = read(&set, &Checkout::open(&set).map_err(said)?, plan, &limits).map_err(said)?;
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
    joined(&reading.head, needs, &mut clock)?;
    let work = Work::new(u64::MAX, None, needs);
    for round in ["history", "history again"] {
        past(&set, store, (&work, &mut clock), round)?;
    }
    Ok(())
}

fn joined(project: &Project, needs: FactSet, clock: &mut Clock) -> Done {
    let work = Work::new(u64::MAX, None, needs);
    let found = project.imports(&work).map_err(said)?;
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
    let parts = graph.components(&work).map_err(said)?;
    let mut sizes = vec![0_u32; parts.count as usize];
    for &part in &parts.of {
        sizes[part as usize] += 1;
    }
    sizes.retain(|&size| size > 1);
    let largest = sizes.iter().max().copied().unwrap_or(0);
    let what = format!("{} cycles, {largest} files in the largest", sizes.len());
    clock.say("graph", &what)?;
    let mut files: BTreeMap<String, usize> = BTreeMap::new();
    for gap in &found.unresolved {
        *files.entry(gap.path.display().to_string()).or_default() += 1;
    }
    for (path, times) in files.iter().take(20) {
        output::line(&format!("  {times} unresolved in {path}"))?;
    }
    Ok(())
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

/// The crates of the folder. A manifest that cannot be read ends the run: the rest would only
/// look right.
fn crates(root: &Path, set: &SourceSet) -> Done<ProjectSettings> {
    let mut packages = Vec::new();
    for file in &set.files {
        if !file.path.ends_with("Cargo.toml") {
            continue;
        }
        let manifest: toml::Table = std::fs::read_to_string(root.join(&file.path))?.parse()?;
        let name = manifest
            .get("package")
            .and_then(|package| package.get("name")?.as_str());
        let Some(name) = name else {
            continue;
        };
        let own = |place: &str| manifest.get(place)?.get("name")?.as_str();
        let folder = file.path.parent().unwrap_or(Path::new(""));
        let programs = manifest.get("bin").and_then(toml::Value::as_array);
        let targets = manifest
            .get("lib")
            .into_iter()
            .chain(programs.into_iter().flatten());
        let entries = targets.filter_map(|target| Some(folder.join(target.get("path")?.as_str()?)));
        let mut dependencies = Vec::new();
        list_needs(&manifest, &mut dependencies);
        for target in tables(manifest.get("target")) {
            list_needs(target, &mut dependencies);
        }
        packages.push(SourcePackage {
            language: SourceLanguage::Rust,
            name: own("lib").unwrap_or(name).replace('-', "_"),
            folder: folder.to_owned(),
            entries: entries.collect(),
            dependencies,
        });
    }
    Ok(ProjectSettings {
        packages,
        aliases: Vec::new(),
        source_folders: Vec::new(),
        gaps: Vec::new(),
    })
}

fn tables(value: Option<&toml::Value>) -> impl Iterator<Item = &toml::Table> {
    let all = value.and_then(toml::Value::as_table);
    all.into_iter()
        .flat_map(toml::Table::values)
        .filter_map(toml::Value::as_table)
}

fn list_needs(manifest: &toml::Table, into: &mut Vec<Dependency>) {
    for place in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let needs = manifest.get(place).and_then(toml::Value::as_table);
        for (name, need) in needs.into_iter().flatten() {
            let package = need.get("package").and_then(toml::Value::as_str);
            into.push(Dependency {
                name: name.replace('-', "_"),
                package: package.unwrap_or(name).replace('-', "_"),
            });
        }
    }
}

fn print_gaps(project: &Project) -> Done {
    let with_gaps = project
        .records()
        .iter()
        .filter(|record| !record.gaps.is_empty());
    for record in with_gaps {
        let path = project.sources().file(record.file).map(|file| &file.path);
        output::line(&format!("  {} gaps in {path:?}", record.gaps.len()))?;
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
        output::line(&format!("{step}: {time:.1} ms, {what}"))?;
        self.0 = Instant::now();
        Ok(())
    }
}
