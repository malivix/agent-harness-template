//! The whole path on one repository: files, records, imports, cycles, history and the store.

use std::path::PathBuf;
use std::sync::Arc;

use super::facts::{FactGroup, FactSet, SideSet, SourceLanguage};
use super::{
    Checkout, EntryKind, Graph, History, HistoryScope, Limits, PackageEntry, ProjectSettings,
    ReadPlan, SourcePackage, Work, changed_since, commit_lines, history, read, sources,
};
use crate::fixture::Fixture;
use crate::store::{Store, StoreMode};

const CART: &str = "use crate::price::sum;\npub fn total() -> u32 { sum() }\n";

fn repository() -> Fixture {
    let fixture = Fixture::new("engine_whole_path");
    fixture.git_init();
    fixture.write("src/lib.rs", "mod cart;\nmod price;\n");
    fixture.write("src/cart.rs", CART);
    fixture.write("src/price.rs", "pub fn sum() -> u32 { 1 }\n");
    fixture.commit("feat: add a cart");
    // More commits than the store computes again in each run.
    for number in 0..5 {
        fixture.write("notes.txt", &format!("{number}\n"));
        fixture.commit("docs: count");
    }
    fixture.git(&["checkout", "-q", "-b", "feat"]);
    let price = "use crate::cart::total;\npub fn sum() -> u32 { if a() { total() } else { 1 } }\n";
    fixture.write("src/price.rs", price);
    fixture.commit("fix: let the price know its cart");
    fixture
}

fn settings() -> ProjectSettings {
    ProjectSettings {
        packages: vec![SourcePackage {
            language: SourceLanguage::Rust,
            name: "shop".to_owned(),
            folder: PathBuf::new(),
            entries: vec![PackageEntry {
                path: PathBuf::from("src/lib.rs"),
                kind: EntryKind::Library,
            }],
            dependencies: Vec::new(),
        }],
        aliases: Vec::new(),
        source_folders: Vec::new(),
        gaps: Vec::new(),
    }
}

/// The cycles of the import graph of one side, as sorted paths.
fn cycles(project: &super::Project, work: &Work) -> Vec<Vec<String>> {
    let imports = project.imports(work).unwrap();
    assert_eq!(imports.unresolved, []);
    let files = project.sources().files.len();
    let edges: Vec<(u32, u32)> = imports
        .edges
        .iter()
        .map(|edge| (edge.from.0, edge.to.0))
        .collect();
    let graph = Graph::from_edges(u32::try_from(files).unwrap(), &edges).unwrap();
    let parts = graph.components(work).unwrap();
    let mut cycles = vec![Vec::new(); parts.count as usize];
    for ((_, file), &part) in project.sources().numbered().zip(&parts.of) {
        cycles[part as usize].push(file.path.display().to_string());
    }
    cycles.retain(|cycle| cycle.len() > 1);
    cycles
}

#[test]
fn a_change_that_closes_a_cycle_is_seen_from_the_bytes_to_the_graph() {
    let fixture = repository();
    let limits = Limits::gate();
    let set = Arc::new(sources(fixture.root(), Some("main"), &limits).unwrap());
    let needs = FactSet::of(&[FactGroup::Base, FactGroup::Imports]);
    let plan = ReadPlan {
        units: &[],
        needs,
        settings: vec![settings(), settings()],
    };
    let reading = read(&set, &Checkout::open(&set).unwrap(), plan, &limits).unwrap();
    assert!(reading.gaps.is_empty(), "{:?}", reading.gaps);
    assert!(changed_since(&set).unwrap().is_empty());
    let work = Work::new(1 << 20, None, needs);
    let bases = reading.bases.as_ref().unwrap();
    assert_eq!(cycles(&bases[0], &work), [[""; 0]; 0]);
    assert_eq!(
        cycles(&reading.head, &work),
        [["src/cart.rs", "src/price.rs"]]
    );
    let price = |project: &super::Project, side| {
        let mut files = set.numbered();
        let found = files.find(|(_, file)| file.path.ends_with("price.rs") && file.side.has(side));
        project.record(found.unwrap().0).unwrap().functions[0].counts
    };
    assert_eq!(price(&reading.head, SideSet::HEAD).cyclomatic(), 2);
    assert_eq!(price(&bases[0], SideSet::base(0)).cyclomatic(), 1);

    let run = || {
        let store = Store::open(
            &fixture.root().join(".git"),
            StoreMode::On { max_bytes: 1 << 20 },
        );
        let year: History = history(&set, HistoryScope::Year, &store, &work).unwrap();
        let lines = commit_lines(&set, &year, &store, &work).unwrap();
        (year.commits, lines, store.finish())
    };
    let (commits, lines, first) = run();
    assert_eq!((commits.len(), lines.len()), (7, 7));
    assert_eq!((first.added, first.notes), (14, Vec::new()));
    let (again, lines_again, second) = run();
    assert_eq!((again, lines_again), (commits, lines));
    assert_eq!((second.added, second.notes), (0, Vec::new()));
}
