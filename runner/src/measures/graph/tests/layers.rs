//! Hand calculations for layered import graphs.
use super::{found, graph, outcome};
use crate::engine::answer::Outcome;
use crate::parsers::facts::{Case, CaseRun};

const ROW: &str = "decoupling-m-score";
const DL: &str = "Decoupling Level";
const M: &str = "M-score";

fn check(case: &Case, dl: f64, score: f64) -> [String; 2] {
    let rows = found(outcome(ROW, case));
    assert_eq!(rows.len(), 2);
    [(DL, dl), (M, score)].map(|(name, want)| {
        let (f, _) = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(f.sides.bases, []);
        let got = f.sides.head.amount.as_number().unwrap();
        assert!((got - want).abs() < 1e-10, "{name} {got} != {want}");
        f.text.clone()
    })
}

#[test]
fn independent_islands_and_a_chain_in_either_order() {
    check(&graph(3, &[]), 1.0, 1.0);
    for links in [[(0, 1), (1, 2)], [(2, 1), (1, 0)]] {
        let mut case = graph(3, &links);
        case.base = None;
        check(&case, 0.5, 0.5);
    }
}

#[test]
fn two_clients_and_three_links_into_a_cycle_have_different_weights() {
    let mut case = graph(4, &[(0, 1), (1, 0), (2, 0), (2, 1), (3, 0)]);
    case.files.insert("extra.md".into(), "Notes".into());
    case.files.get_mut("m2.py").unwrap().push_str("import m0\n");
    check(&case, 0.5, 0.625);
}

#[test]
fn the_fifth_member_counts_internal_density_and_the_sixth_costs_size() {
    check(
        &graph(5, &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 0)]),
        1.0,
        0.75,
    );
    let links: Vec<_> = (0..6)
        .flat_map(|i| (0..6).filter(move |&j| i != j).map(move |j| (i, j)))
        .collect();
    check(&graph(6, &links), 5_f64.ln() / 6_f64.ln(), 0.0);
}

#[test]
fn an_unresolved_relative_import_prevents_both_estimates() {
    let mut case = Case::default();
    case.files
        .insert("a.ts".into(), "import './missing';\n".into());
    assert!(
        matches!(outcome(ROW, &case), Outcome::Unknown { why, .. } if why.contains(&crate::engine::answer::Reason::UnclearLink))
    );
}

fn readings(times: usize) -> CaseRun {
    let mut run: CaseRun = serde_json::from_str("{}").unwrap();
    run.times = times;
    run.values = [(DL, 0.25), (M, 0.75)]
        .map(|(name, n)| {
            (
                ROW.into(),
                name.into(),
                serde_json::json!({"bound":"exact","number":n}),
            )
        })
        .to_vec();
    run
}

#[test]
fn compare_each_column_with_its_own_last_twenty_values() {
    let mut case = graph(2, &[(0, 1)]);
    case.runs = vec![readings(19)];
    assert!(
        check(&case, 0.5, 0.5)
            .iter()
            .all(|t| !t.contains("change "))
    );
    let mut oldest = readings(1);
    oldest.values[0].2["number"] = 1.into();
    case.runs = vec![oldest, readings(20)];
    let [dl, m] = check(&case, 0.5, 0.5);
    assert!(dl.contains("change +0.2500"), "{dl}");
    assert!(m.contains("change -0.2500"), "{m}");
    let mut bad = readings(1);
    bad.values.push(bad.values[0].clone());
    bad.values[1].2["number"] = 2.into();
    case.runs.push(bad);
    assert!(
        check(&case, 0.5, 0.5)
            .iter()
            .all(|t| !t.contains("change "))
    );
}
