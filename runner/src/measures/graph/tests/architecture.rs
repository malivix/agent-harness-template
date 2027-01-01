//! The architecture overview points to the original results without a second mark.
use super::{changed, found, graph, outcome};
use crate::engine::answer::{Outcome, Reason};
use crate::measures::{Catalog, Crossing, UNITS};
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "architecture-smells";

fn links(case: &Case) -> Vec<(&'static str, u64)> {
    let list = Catalog::load().unwrap();
    let row = list.find(ROW).unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let result = case.judge(row, unit, Beside::NOTHING).unwrap();
    let entries = found(result.outcome);
    assert_eq!(result.crossings, vec![Crossing::NoMark; entries.len()]);
    entries
        .iter()
        .map(|(f, _)| (f.also_reported_by.unwrap(), super::count_of(f)))
        .collect()
}

#[test]
fn the_cycle_is_listed_once_and_the_source_still_reports_it() {
    let case = changed(
        &[("a.py", "import b\n"), ("b.py", "")],
        &[("b.py", "import a\n")],
    );
    let results = links(&case);
    assert!(
        results.contains(&("new-dependency-cycle", 1)),
        "{results:?}"
    );
    assert!(results.contains(&("lines-of-code", 1)));
    assert_eq!(results.len(), 2);
    assert_eq!(found(outcome("new-dependency-cycle", &case)).len(), 1);
}

#[test]
fn growing_one_file_is_a_size_observation_only() {
    let body = "x=1\n".repeat(501);
    let case = changed(&[("one.py", "x=0\n")], &[("one.py", &body)]);
    assert_eq!(links(&case), [("lines-of-code", 1)]);
}

#[test]
fn a_new_hub_is_distinct_from_the_files_that_grew() {
    let edges: Vec<_> = (1..9).map(|i| (0, i)).collect();
    let results = links(&graph(30, &edges));
    assert!(results.contains(&("fan-in-fan-out", 1)), "{results:?}");
    assert!(results.contains(&("lines-of-code", 1)));
}

#[test]
fn no_base_or_unresolved_import_leaves_the_overview_open() {
    let mut case = graph(3, &[(0, 1)]);
    case.base = None;
    assert!(
        matches!(outcome(ROW,&case),Outcome::Unknown{why,..} if why.contains(&Reason::NoMergeBase))
    );
    let missing = changed(&[("a.ts", "")], &[("a.ts", "import './absent';\n")]);
    assert!(
        matches!(outcome(ROW,&missing),Outcome::Unknown{why,..} if why.contains(&Reason::UnclearLink))
    );
}
