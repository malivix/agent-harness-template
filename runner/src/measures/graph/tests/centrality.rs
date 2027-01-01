//! Independent numeric examples for three module measures with different units.
use super::{Made, changed, found, outcome, path, path_of};
use crate::engine::answer::{BaseValue, Outcome};
use crate::measures::{Catalog, Crossing, RunWhen, UNITS, run};
use crate::parsers::facts::{Beside, Case};
use std::collections::BTreeMap;

const ROW: &str = "centrality-k-core";
const RANK: &str = "PageRank";
const BETWEEN: &str = "betweenness";
const CORE: &str = "core number";

fn graph(n: usize, edges: &[(usize, usize)]) -> Case {
    Made {
        count: n,
        head: edges.iter().copied().collect(),
        base: std::collections::BTreeSet::default(),
    }
    .case()
}
fn values(case: &Case) -> BTreeMap<(String, String), f64> {
    let rows = found(outcome(ROW, case));
    let mut values = BTreeMap::new();
    for (f, _) in rows {
        let key = (path_of(&f), f.place.name.as_deref().unwrap().to_owned());
        assert!(
            values
                .insert(key, f.sides.head.amount.as_number().unwrap())
                .is_none()
        );
    }
    values
}
fn number(values: &BTreeMap<(String, String), f64>, node: usize, name: &str) -> f64 {
    values[&(path(node), name.to_owned())]
}

#[test]
fn chain_with_one_shortest_path_and_an_isolate() {
    let v = values(&graph(4, &[(0, 1), (1, 2)]));
    assert_eq!(v.len(), 12);
    let at = |node, name| number(&v, node, name);
    assert!((at(1, BETWEEN) - 1.0 / 6.0).abs() < 1e-10);
    assert!(at(3, CORE).abs() < 1e-10);
    assert!((at(0, CORE) - 1.0).abs() < 1e-10);
    assert!(at(2, RANK) > at(1, RANK) && at(1, RANK) > at(0, RANK));
    assert!((at(0, RANK) - at(3, RANK)).abs() < 1e-10);
    assert!(((0..4).map(|i| at(i, RANK)).sum::<f64>() - 1.0).abs() < 1e-10);
}
#[test]
fn a_diamond_shares_credit_and_has_a_two_core() {
    let v = values(&graph(4, &[(0, 1), (0, 2), (1, 3), (2, 3)]));
    for i in 0..4 {
        assert!((number(&v, i, CORE) - 2.0).abs() < 1e-10);
    }
    for i in [1, 2] {
        assert!((number(&v, i, BETWEEN) - 1.0 / 12.0).abs() < 1e-10);
    }
}
#[test]
fn duplicate_imports_and_a_reverse_link_do_not_add_undirected_neighbors() {
    let files = [
        ("m0.py", "import m1\nimport m1\n"),
        ("m1.py", "import m0\n"),
        ("m2.py", "import m1\n"),
    ];
    let once = [("m0.py", "import m1\n")];
    let v = values(&changed(&files, &files));
    assert_eq!(v, values(&changed(&files, &once)));
    for i in 0..3 {
        assert!((number(&v, i, CORE) - 1.0).abs() < 1e-10);
    }
}
#[test]
fn a_star_gets_two_separate_percentile_marks_and_no_core_mark() {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    for n in [29, 30] {
        let mut edges = Vec::new();
        for i in 1..n {
            edges.extend([(0, i), (i, 0)]);
        }
        let case = graph(n, &edges);
        let judged = case.judge(row, unit, Beside::NOTHING).unwrap();
        let Outcome::Found { rows, .. } = judged.outcome else {
            panic!("no values")
        };
        assert_eq!(rows.len(), 3 * n);
        for ((f, _), crossing) in rows.iter().zip(judged.crossings) {
            let name = f.place.name.as_deref().unwrap();
            let hub = path_of(f) == path(0);
            if hub && name == BETWEEN {
                assert!((f.sides.head.amount.as_number().unwrap() - 1.0).abs() < 1e-10);
            }
            assert!(matches!(
                f.sides.bases.as_slice(),
                [BaseValue::Known { .. }]
            ));
            let expected = if n < 30 {
                Crossing::TooFew
            } else if hub && name != CORE {
                Crossing::Beyond
            } else {
                Crossing::Within
            };
            assert_eq!(crossing, expected, "{n} {name} {}", path_of(f));
        }
    }
}
#[test]
fn adding_a_third_module_makes_betweenness_defined_only_at_head() {
    let before = [("m0.py", "import m1\n"), ("m1.py", "x=1\n")];
    let now = [("m1.py", "import m2\n"), ("m2.py", "x=1\n")];
    let rows = found(outcome(ROW, &changed(&before, &now)));
    let middle = rows
        .iter()
        .find(|(f, _)| path_of(f) == path(1) && f.place.name.as_deref() == Some(BETWEEN))
        .unwrap();
    assert!((middle.0.sides.head.amount.as_number().unwrap() - 0.5).abs() < 1e-10);
    assert!(matches!(
        middle.0.sides.bases.as_slice(),
        [BaseValue::Unknown(_)]
    ));
}
#[test]
fn a_missing_target_leaves_the_graph_open() {
    let files = [
        ("m0.ts", "import './gone';\n"),
        ("m1.ts", "export const x = 1;\n"),
    ];
    assert!(matches!(
        outcome(ROW, &changed(&files, &files)),
        Outcome::Unknown { .. }
    ));
}

#[test]
fn an_external_package_is_not_an_unresolved_local_target() {
    let files = [("m0.py", "import nowhere\n"), ("m1.py", "x = 1\n")];
    let rows = values(&changed(&files, &files));
    assert_eq!(rows.len(), 4);
    for i in 0..2 {
        assert!((number(&rows, i, RANK) - 0.5).abs() < 1e-10);
        assert!(number(&rows, i, CORE).abs() < 1e-10);
    }
}
