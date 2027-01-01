//! All three runs must finish the same tests with the same observations.
use super::trace::Record;
use crate::engine::answer::Reason;
use crate::fixture::Fixture;
use crate::sha256::hex;
use serde_json::{Value, json};

const SOURCE: &str = "def classify(x):\n    if x > 0:\n        return 2\n    return 3\n";
const SUITE: &str = "def test_positive():\n    assert classify(2) == 2\n";
const REV: &str = "ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12";

fn sample() -> Value {
    let test = json!({"id":"test_positive","passed":true,"observed":hex(b"2"),"calls":1});
    let target = json!({"revision":REV,"source":hex(SOURCE.as_bytes()),"suite":hex(SUITE.as_bytes()),"build":hex(b"python3.13"),"target":"local"});
    let run = json!({"input":target,"exit":0,"finished":true,"tests":[test]});
    json!({"format":1,"path":"src/data.py","suite":"tests/test_data.py","function":"classify","line":1,"original":run,"copy":run,"recorded":run,"count":3,"calls":[{"test":"test_positive","id":0,"steps":[[0,0],[1,1],[2,3]],"closed":true}],"complete":true})
}

fn read(data: &Value) -> Result<Record, Reason> {
    let dir = Fixture::new(std::thread::current().name().unwrap());
    dir.write("src/data.py", SOURCE);
    dir.write("tests/test_data.py", SUITE);
    Record::read(&data.to_string(), dir.root(), REV)
}

#[test]
fn one_completed_call_covers_one_path() {
    let result = read(&sample()).unwrap();
    assert_eq!(result.path, "src/data.py");
    assert_eq!(result.function, "classify");
    assert_eq!(result.line, 1);
    let result = result.paths.unwrap();
    assert_eq!(result.total, 2);
    assert_eq!(result.visited, [0]);
}

#[test]
fn incomplete_or_inconsistent_results_do_not_count() {
    for (field, wrong) in [
        ("/format", json!(2)),
        ("/complete", json!(false)),
        ("/count", json!(2)),
        ("/copy/exit", json!(1)),
        ("/recorded/tests/0/passed", json!(false)),
        ("/original/tests/0/id", json!("test_other")),
        ("/copy/input/build", json!(hex(b"other"))),
        ("/recorded/input/target", json!("other")),
        ("/original/input/revision", json!("e".repeat(40))),
        ("/copy/tests/0/observed", json!(hex(b"3"))),
        ("/original/finished", json!(false)),
        ("/recorded/tests/0/calls", json!(2)),
        ("/recorded/tests", json!([])),
        ("/calls/0/test", json!("test_other")),
        ("/calls/0/closed", json!(false)),
        ("/calls/0/id", json!(1)),
        ("/calls/0/steps/0/0", json!(1)),
        ("/calls/0/steps/2/1", json!(4)),
        ("/calls/0/steps/2/0", json!(1)),
        ("/calls", json!([])),
        ("/function", json!("missing")),
        ("/line", json!(2)),
        ("/path", json!("../other.py")),
        ("/suite", json!("missing.py")),
    ] {
        let mut data = sample();
        *data.pointer_mut(field).unwrap() = wrong;
        assert!(read(&data).is_err(), "accepted {field}");
    }
}

#[test]
fn agreement_cannot_replace_the_actual_revision_or_files() {
    for key in ["revision", "source", "suite"] {
        let mut data = sample();
        for side in ["original", "copy", "recorded"] {
            data[side]["input"][key] = json!("0".repeat(if key == "revision" { 40 } else { 64 }));
        }
        assert_eq!(read(&data).unwrap_err(), Reason::OtherTree, "{key}");
    }
}

#[test]
fn different_invocations_can_finish_out_of_order_but_never_twice() {
    let mut data = sample();
    for side in ["original", "copy", "recorded"] {
        data[side]["tests"][0]["calls"] = json!(2);
    }
    let mut second = data["calls"][0].clone();
    second["id"] = json!(1);
    second["steps"] = json!([[0, 0], [1, 2], [2, 4]]);
    data["calls"] = json!([second, data["calls"][0]]);
    data["count"] = json!(6);
    assert_eq!(read(&data).unwrap().paths.unwrap().visited, [0, 1]);
    data["calls"][0]["id"] = json!(0);
    assert_eq!(read(&data).unwrap_err(), Reason::UnknownForm);
}

fn adapter(data: &Value) -> crate::adapters::Evidence {
    report_for(data, "path-coverage", SUITE)
}

fn report_for(data: &Value, row: &str, suite: &str) -> crate::adapters::Evidence {
    use crate::adapters::{ADAPTERS, ChangedLines, Request, Room};
    let project = Fixture::new(std::thread::current().name().unwrap());
    project.write("src/data.py", SOURCE);
    project.write("tests/test_data.py", suite);
    project.write("run.counted.json", &data.to_string());
    let req = Request {
        format: 1,
        id: "test".into(),
        tree: REV.into(),
        folder: project.root().display().to_string(),
        adapter: "counted_copy".into(),
        changed: vec![ChangedLines {
            path: "src/data.py".into(),
            old_path: None,
            lines: vec![(1, 4)],
        }],
        items: std::collections::BTreeMap::from([(
            row.to_owned(),
            vec![format!(
                "report:{}",
                project.root().join("run.counted.json").display()
            )],
        )]),
        rows: vec![row.into()],
        ..Request::default()
    };
    let room = Room::open(project.root()).unwrap();
    let adapter = ADAPTERS.iter().find(|a| a.name() == req.adapter).unwrap();
    adapter.run(&req, &room).unwrap().checked(&req, &[])
}

#[test]
fn report_shows_the_missing_segment_and_coverage() {
    let result = adapter(&sample());
    assert!(result.left_out.is_empty(), "{result:?}");
    let [hit] = result.facts.as_slice() else {
        panic!("{result:?}")
    };
    assert_eq!(hit.name.as_deref(), Some("classify"));
    assert_eq!(hit.path.as_deref(), Some("src/data.py"));
    assert_eq!(hit.line, Some(1));
    let note = hit.text.as_deref().unwrap();
    assert!(
        note.contains("1 of 2") && note.contains("50%") && note.contains("missing 1"),
        "{note}"
    );
}

fn both_sides() -> Value {
    let mut data = sample();
    for side in ["original", "copy", "recorded"] {
        data[side]["tests"][0]["calls"] = json!(2);
    }
    let mut second = data["calls"][0].clone();
    second["id"] = json!(1);
    second["steps"] = json!([[0, 0], [1, 2], [2, 4]]);
    data["calls"].as_array_mut().unwrap().push(second);
    data["count"] = json!(6);
    data
}

#[test]
fn a_complete_record_of_both_sides_leaves_no_missing_path() {
    let mut data = both_sides();
    let result = adapter(&data);
    assert!(
        result.left_out.is_empty()
            && matches!(result.facts.as_slice(), [f] if f.value == 0.0 && f.text.as_deref().unwrap().contains("100%")),
        "{result:?}"
    );
    data["count"] = json!(7);
    let broken = adapter(&data);
    assert!(
        broken.done.values().all(Vec::is_empty)
            && broken.facts.is_empty()
            && !broken.left_out.is_empty(),
        "{broken:?}"
    );
}

fn with_another_file(before: &str, now: &str) -> crate::engine::answer::Outcome {
    use crate::measures::{Catalog, UNITS};
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("path-coverage").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let case = Case {
        base: Some(std::collections::BTreeMap::from([(
            "src/other.py".into(),
            before.into(),
        )])),
        files: std::collections::BTreeMap::from([
            ("src/data.py".into(), SOURCE.into()),
            ("src/other.py".into(), now.into()),
            ("tests/test_data.py".into(), SUITE.into()),
        ]),
        ..Case::default()
    };
    let evidence = adapter(&both_sides());
    let beside = Beside {
        evidence: Some(&evidence),
        ..Beside::NOTHING
    };
    case.judge(row, unit, beside).unwrap().outcome
}

#[test]
fn deleting_a_return_can_change_an_unrecorded_function() {
    use crate::engine::answer::Outcome;
    let after = "def other(x):\n    return 3\n";
    assert!(matches!(
        with_another_file(after, after),
        Outcome::Clear { .. }
    ));
    let before = "def other(x):\n    if x < 0: return 0\n    return 3\n";
    assert!(matches!(
        with_another_file(before, after),
        Outcome::Unknown { .. }
    ));
}

#[test]
fn an_unread_file_may_hold_another_function() {
    let large = "x".repeat(crate::engine::Limits::FILE_BYTES + 1);
    let result = with_another_file("", &large);
    assert!(
        matches!(result, crate::engine::answer::Outcome::Unknown { .. }),
        "{result:?}"
    );
}

#[test]
fn the_fraction_keeps_half_a_percent_and_lists_ranges() {
    let record = super::trace::Segments {
        total: 8,
        visited: vec![0, 3, 7],
    };
    assert_eq!(
        record.summary(),
        "3 of 8 paths taken (37.5%), missing 1–2, 4–6"
    );
}

fn rank(n: usize, pairs: &[(u32, u32)], calls: &[&[usize]]) -> Result<(u32, u32), Reason> {
    use crate::engine::{EdgeKind, FlowEdge, Work, facts::FactSet};
    let edges: Vec<_> = pairs
        .iter()
        .map(|&(from, to)| FlowEdge {
            from,
            to,
            kind: EdgeKind::Next,
        })
        .collect();
    let walks: Vec<_> = calls.iter().map(|c| c.to_vec()).collect();
    super::basis::of(
        n,
        &edges,
        &walks,
        &Work::new(1_000_000, None, FactSet::default()),
    )
}

#[test]
fn visiting_every_branch_can_still_leave_a_dimension_out() {
    let graph = &[
        (0, 1),
        (1, 2),
        (1, 3),
        (2, 3),
        (3, 4),
        (3, 5),
        (4, 5),
        (5, 6),
    ];
    let yes = &[0, 1, 3, 4, 6, 7][..];
    let no = &[0, 2, 5, 7][..];
    assert_eq!(rank(7, graph, &[yes, no, yes]), Ok((2, 3)));
    assert_eq!(
        rank(7, graph, &[yes, no, &[0, 1, 3, 5, 7], &[0, 2, 4, 6, 7]]),
        Ok((3, 3))
    );
}

#[test]
fn the_number_of_loop_trips_matters_but_is_not_a_new_dimension_every_time() {
    let graph = &[(0, 1), (1, 2), (1, 3), (2, 1)];
    assert_eq!(
        rank(4, graph, &[&[0, 1, 3, 2], &[0, 1, 3, 1, 3, 2], &[0, 2]]),
        Ok((2, 2))
    );
    assert_eq!(rank(4, graph, &[&[0, 1, 3]]), Err(Reason::ReportCut));
    assert_eq!(rank(4, graph, &[&[0, 2, 2]]), Err(Reason::UnknownForm));
    assert_eq!(
        rank(4, &[(0, 3), (1, 2)], &[&[0]]),
        Err(Reason::UnknownForm)
    );
    assert_eq!(
        rank(4, &[(0, 3), (0, 1), (1, 2), (2, 1)], &[&[0]]),
        Err(Reason::UnknownForm)
    );
}

#[test]
fn rational_rank_keeps_the_fourth_independent_vector() {
    let edges = &[(0, 1), (0, 1), (1, 2), (1, 2), (2, 3), (2, 3)];
    assert_eq!(
        rank(4, edges, &[&[0, 2, 4], &[1, 3, 4], &[1, 2, 5], &[0, 3, 5]]),
        Ok((4, 4))
    );
}

#[test]
fn basis_does_not_need_an_enumerable_path_count() {
    let code = format!(
        "def classify(x):\n    a = 0\n{}    return a\n",
        "    if x > 0:\n        a = 2\n".repeat(63)
    );
    let dir = Fixture::new("many_binary_choices");
    dir.write("src/data.py", &code);
    dir.write("tests/test_data.py", SUITE);
    let mut data = sample();
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["source"] = json!(hex(code.as_bytes()));
    }
    let edges = std::iter::once(0)
        .chain((0..63).flat_map(|i| [1 + i * 3, 3 + i * 3]))
        .chain([190]);
    let steps = edges.enumerate().collect::<Vec<_>>();
    data["calls"][0]["steps"] = json!(steps);
    data["count"] = json!(steps.len());
    let record = Record::read(&data.to_string(), dir.root(), REV).unwrap();
    assert_eq!(record.basis, Ok((1, 64)));
    assert_eq!(record.paths.unwrap_err(), Reason::TooLarge);
}

#[derive(Clone, Copy)]
enum Defect {
    OtherLine,
    CutReport,
}

fn basis_report(defect: Defect) -> crate::engine::answer::Outcome {
    use crate::measures::{Catalog, UNITS};
    use crate::parsers::facts::{Beside, Case};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("basis-path-coverage").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let case = Case {
        files: std::collections::BTreeMap::from([("src/data.py".into(), SOURCE.into())]),
        ..Case::default()
    };
    let mut report = adapter(&sample());
    let items = report.done.remove("path-coverage").unwrap();
    report.done.insert(row.id.0.to_owned(), items);
    let mut fact = report.facts[0].clone();
    fact.row = row.id.0.to_owned();
    fact.unit = Some("rank".into());
    let mut all = fact.clone();
    all.unit = Some("all".into());
    all.value = 2.0;
    if matches!(defect, Defect::OtherLine) {
        all.line = Some(5);
    } else {
        report.left_out.push(crate::adapters::LeftOut::new(
            row.id.0,
            "report:second.counted.json",
            Reason::ReportCut,
        ));
    }
    report.facts = vec![fact, all];
    let beside = Beside {
        evidence: Some(&report),
        ..Beside::NOTHING
    };
    case.judge(row, unit, beside).unwrap().outcome
}

#[test]
fn a_denominator_from_another_function_cannot_certify_a_share() {
    let result = basis_report(Defect::OtherLine);
    assert!(
        matches!(result, crate::engine::answer::Outcome::Unknown { .. }),
        "{result:?}"
    );
}

#[test]
fn one_cut_report_does_not_hide_the_other_measured_share() {
    let result = basis_report(Defect::CutReport);
    assert!(
        matches!(&result,crate::engine::answer::Outcome::Found{rows,open,..} if rows.len()==1 && !open.is_empty()),
        "{result:?}"
    );
}

#[test]
fn repeated_calls_fit_the_work_limit_at_sixty_four_paths() {
    let code = format!(
        "def classify(x):\n    a = 0\n{}    return a\n",
        "    if x > 0:\n        a = 2\n".repeat(6)
    );
    let dir = Fixture::new("repeated_choices");
    dir.write("src/data.py", &code);
    dir.write("tests/test_data.py", SUITE);
    let steps = std::iter::once(0)
        .chain((0..6).flat_map(|i| [1 + i * 3, 3 + i * 3]))
        .chain([19])
        .enumerate()
        .collect::<Vec<_>>();
    for n in [1, 256] {
        let mut data = sample();
        for side in ["original", "copy", "recorded"] {
            data[side]["input"]["source"] = json!(hex(code.as_bytes()));
            data[side]["tests"][0]["calls"] = json!(n);
        }
        let calls: Vec<_> = (0..n)
            .map(|id| json!({"test":"test_positive","closed":true,"id":id,"steps":steps}))
            .collect();
        data["calls"] = json!(calls);
        data["count"] = json!(n * steps.len());
        let record = Record::read(&data.to_string(), dir.root(), REV).unwrap();
        assert_eq!(record.prime, Ok([(1, 64), (13, 30)]), "calls {n}");
    }
}

#[test]
fn a_python_local_named_goto_keeps_the_straight_run() {
    let dir = Fixture::new("linear_keyword");
    for name in ["result", "goto"] {
        let code = format!(
            "def classify(x):\n    {name} = 0\n    if x > 0:\n        {name} = 2\n    return {name}\n"
        );
        dir.write("src/data.py", &code);
        dir.write("tests/test_data.py", SUITE);
        let mut data = sample();
        for side in ["original", "copy", "recorded"] {
            data[side]["input"]["source"] = json!(hex(code.as_bytes()));
        }
        data["calls"][0]["steps"] = json!([[0, 0], [1, 1], [2, 3], [3, 4]]);
        data["count"] = json!(4);
        let record = Record::read(&data.to_string(), dir.root(), REV).unwrap();
        assert_eq!(record.linear, Ok((1, 3)), "{name}");
    }
}

fn single_hits(n: usize, count: usize) -> Record {
    use std::fmt::Write;
    let mut choices = String::new();
    for i in 1..=n {
        writeln!(choices, "    if x == {i}:\n        a = 2").unwrap();
    }
    let code = format!("def classify(x):\n    a = 0\n{choices}    return a\n");
    let dir = Fixture::new(std::thread::current().name().unwrap());
    dir.write("src/data.py", &code);
    dir.write("tests/test_data.py", SUITE);
    let mut data = sample();
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["source"] = json!(hex(code.as_bytes()));
        data[side]["tests"][0]["calls"] = json!(count);
    }
    let mut total = 0;
    let calls: Vec<_> = (0..count)
        .map(|id| {
            let mut edges = vec![0];
            for i in 0..n {
                if id == i {
                    edges.extend([1 + 3 * i, 3 + 3 * i]);
                } else {
                    edges.push(2 + 3 * i);
                }
            }
            edges.push(n * 3 + 1);
            total += edges.len();
            let steps = edges.into_iter().enumerate().collect::<Vec<_>>();
            json!({"test":"test_positive","closed":true,"id":id,"steps":steps})
        })
        .collect();
    data["calls"] = json!(calls);
    data["count"] = json!(total);
    Record::read(&data.to_string(), dir.root(), REV).unwrap()
}

#[test]
fn repeated_elimination_cannot_starve_the_straight_runs() {
    let record = single_hits(16, 256);
    assert_eq!(record.linear, Ok((33, 153)));
    assert_eq!(record.basis, Ok((17, 17)));
}

#[test]
fn saturated_paths_and_expensive_rank_still_leave_the_straight_runs() {
    let record = single_hits(63, 64);
    assert_eq!(record.paths.unwrap_err(), Reason::TooLarge);
    assert_eq!(record.linear, Ok((127, 2080)));
}

#[test]
fn assignments_reaching_the_return_are_distinct_from_overwritten_values() {
    let code = "def classify(x):\n    a = 0\n    if x > 0:\n        a = 2\n    if x > 3:\n        a = 3\n    return a\n";
    let dir = Fixture::new("write_and_read");
    dir.write("src/data.py", code);
    dir.write("tests/test_data.py", SUITE);
    for (edges, want) in [
        (vec![vec![0, 1, 3, 4, 6, 7]], [(2, 4), (3, 5), (3, 6)]),
        (
            vec![vec![0, 1, 3, 4, 6, 7], vec![0, 2, 5, 7]],
            [(3, 4), (4, 5), (5, 6)],
        ),
        (
            vec![
                vec![0, 1, 3, 4, 6, 7],
                vec![0, 2, 5, 7],
                vec![0, 1, 3, 5, 7],
            ],
            [(4, 4), (5, 5), (6, 6)],
        ),
    ] {
        let mut data = sample();
        for side in ["original", "copy", "recorded"] {
            data[side]["input"]["source"] = json!(hex(code.as_bytes()));
            data[side]["tests"][0]["calls"] = json!(edges.len());
        }
        data["count"] = json!(edges.iter().map(Vec::len).sum::<usize>());
        data["calls"] = json!(
            edges
                .into_iter()
                .enumerate()
                .map(|(id, walk)| {
                    let steps = walk.into_iter().enumerate().collect::<Vec<_>>();
                    json!({"test":"test_positive","closed":true,"id":id,"steps":steps})
                })
                .collect::<Vec<_>>()
        );
        let record = Record::read(&data.to_string(), dir.root(), REV).unwrap();
        assert_eq!(record.data, Ok(want));
    }
}

#[test]
fn the_next_iteration_can_read_the_value_from_the_last_one() {
    let code = "def classify(x):\n    a = 0\n    while x > 0:\n        a = a + 1\n        x = x - 1\n    return a\n";
    let dir = Fixture::new("loop_variables");
    dir.write("src/data.py", code);
    dir.write("tests/test_data.py", SUITE);
    for (edges, writes, pairs) in [
        (vec![0, 1, 3, 5], 2, 2),
        (vec![0, 1, 2, 4, 3, 5], 4, 5),
        (vec![0, 1, 2, 4, 2, 4, 3, 5], 4, 7),
    ] {
        let mut data = sample();
        for side in ["original", "copy", "recorded"] {
            data[side]["input"]["source"] = json!(hex(code.as_bytes()));
        }
        let steps = edges.into_iter().enumerate().collect::<Vec<_>>();
        data["calls"][0]["steps"] = json!(steps);
        data["count"] = json!(steps.len());
        let record = Record::read(&data.to_string(), dir.root(), REV).unwrap();
        assert_eq!(record.data, Ok([(writes, 4), (pairs, 8), (pairs, 8)]));
    }
}

fn recorded_loops(code: &str, walk: Vec<usize>) -> Record {
    let dir = Fixture::new(std::thread::current().name().unwrap());
    dir.write("src/data.py", code);
    dir.write("tests/test_data.py", SUITE);
    let mut data = sample();
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["source"] = json!(hex(code.as_bytes()));
    }
    let steps = walk.into_iter().enumerate().collect::<Vec<_>>();
    data["calls"][0]["steps"] = json!(steps);
    data["count"] = json!(steps.len());
    Record::read(&data.to_string(), dir.root(), REV).unwrap()
}

#[test]
fn inner_loop_visits_start_over_on_each_outer_pass() {
    let code = "def classify(x):\n    while x > 0:\n        y = x\n        while y > 0:\n            y = y - 1\n        x = x - 1\n    return x\n";
    let record = recorded_loops(
        code,
        vec![0, 1, 2, 4, 5, 7, 5, 7, 6, 8, 2, 4, 5, 7, 6, 8, 3, 9],
    );
    let loops = record.loops.unwrap();
    assert_eq!(
        loops.iter().map(|l| (l.first, l.seen)).collect::<Vec<_>>(),
        [(2, 4), (4, 6)]
    );
}

#[test]
fn break_counts_an_iteration_even_without_a_back_edge() {
    let code = "def classify(x):\n    while x > 0:\n        if x == 9:\n            break\n        x = x - 1\n    return x\n";
    let record = recorded_loops(code, vec![0, 1, 2, 4, 6, 8]);
    assert_eq!(record.loops.unwrap()[0].seen, 2);
}

#[test]
fn never_reaching_an_inner_loop_is_different_from_zero_iterations() {
    let code = "def classify(x):\n    while x > 0:\n        y = x\n        while y > 0:\n            y = y - 1\n        x = x - 1\n    return x\n";
    let record = recorded_loops(code, vec![0, 1, 3, 9]);
    let loops = record.loops.unwrap();
    assert_eq!(loops[0].seen, 1);
    assert_eq!(loops[1].seen, 0);
}

#[test]
fn the_iteration_binding_is_not_a_second_decision() {
    for (items, walk, seen) in [
        ("items", vec![0, 1, 2, 4, 5, 3, 6], Some(2)),
        ("items", vec![0, 1, 3, 6], Some(1)),
        ("[1,2,3]", vec![0, 1, 2, 4, 5, 2, 4, 5, 2, 4, 5, 3, 6], None),
    ] {
        let text = format!(
            "def classify(items):\n    for item in {items}:\n        print(item)\n    return 0\n"
        );
        let record = recorded_loops(&text, walk);
        assert_eq!(
            record.loops.map(|l| l[0].seen),
            seen.ok_or(Reason::UnclearLink)
        );
    }
}

#[test]
fn the_unchanged_input_at_a_comparison_counts_even_in_reverse_order() {
    let dir = Fixture::new("recorded_integers");
    let suite = "[[0,3]]";
    let code = SOURCE.replace("x > 0", "0 < x");
    dir.write("src/data.py", &code);
    dir.write("tests/data.json", suite);
    let mut data = sample();
    data["suite"] = json!("tests/data.json");
    data["comparison_suite"] = json!("integer-pairs-v1");
    data["calls"][0]["test"] = json!("case-0");
    data["calls"][0]["steps"] = json!([[0, 0], [1, 2], [2, 4]]);
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["source"] = json!(hex(code.as_bytes()));
        data[side]["input"]["suite"] = json!(hex(suite.as_bytes()));
        data[side]["tests"][0]["id"] = json!("case-0");
        data[side]["tests"][0]["observed"] = json!(hex(b"3"));
    }
    let record = Record::read(&data.to_string(), dir.root(), REV).unwrap();
    let comparisons = record.comparisons.unwrap();
    assert_eq!(comparisons.len(), 1);
    assert_eq!(comparisons[0].line, 2);
    assert_eq!(comparisons[0].seen, 2);
    assert_eq!(comparisons[0].missing, 5);
    assert_eq!(comparisons[0].distance, Ok(Some((true, 1))));
    data["calls"][0]["steps"] = json!([[0, 0], [1, 1], [2, 3]]);
    assert_eq!(
        Record::read(&data.to_string(), dir.root(), REV)
            .unwrap()
            .comparisons
            .unwrap_err(),
        Reason::ToolFailed
    );
}

#[test]
fn report_the_changed_comparison_after_a_line_break() {
    let dir = Fixture::new("integer_line");
    let suite = "[[17,0]]";
    let code =
        "fn classify(x: i32) -> i32 {\n    if\n        x > 18 { return 1; }\n    return 0;\n}\n";
    dir.write("src/data.rs", code);
    dir.write("tests/data.json", suite);
    let mut data = sample();
    data["path"] = json!("src/data.rs");
    data["suite"] = json!("tests/data.json");
    data["comparison_suite"] = json!("integer-pairs-v1");
    data["calls"][0]["test"] = json!("case-0");
    data["calls"][0]["steps"] = json!([[0, 0], [1, 2], [2, 4]]);
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["source"] = json!(hex(code.as_bytes()));
        data[side]["input"]["suite"] = json!(hex(suite.as_bytes()));
        data[side]["tests"][0]["id"] = json!("case-0");
        data[side]["tests"][0]["observed"] = json!(hex(b"0"));
    }
    let record = Record::read(&data.to_string(), dir.root(), REV).unwrap();
    let comparisons = record.comparisons.unwrap();
    assert_eq!(comparisons[0].line, 3);
    assert_eq!(comparisons[0].seen, 1);
    assert_eq!(comparisons[0].missing, 6);
    assert_eq!(comparisons[0].distance, Ok(Some((true, 2))));
}

#[test]
fn no_credit_for_a_damaged_integer_report() {
    let suite = "[[2,2]]";
    let check = |data: &Value| report_for(data, "boundary-coverage", suite);
    let mut data = sample();
    data["comparison_suite"] = json!("integer-pairs-v1");
    data["calls"][0]["test"] = json!("case-0");
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["suite"] = json!(hex(suite.as_bytes()));
        data[side]["tests"][0]["id"] = json!("case-0");
    }
    let valid = check(&data);
    assert_eq!(valid.facts.len(), 1, "{valid:?}");
    assert!(valid.left_out.is_empty(), "{valid:?}");
    for (field, wrong) in [
        ("/calls/0/steps/1/0", json!(0)),
        ("/calls/0/steps", json!([[0, 0], [1, 2], [2, 4]])),
        ("/calls/0/test", json!("case-1")),
        ("/calls/0/closed", json!(false)),
        ("/recorded/input/source", json!(hex(b"other"))),
        ("/copy/input/revision", json!("a".repeat(40))),
        ("/original/input/suite", json!(hex(b"other"))),
        ("/original/tests/0/passed", json!(false)),
        ("/recorded/tests/0/calls", json!(2)),
        ("/original/finished", json!(false)),
        ("/count", json!(4)),
        ("/comparison_suite", json!("unknown")),
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(field).unwrap() = wrong;
        let got = check(&bad);
        assert!(
            got.facts.is_empty()
                && got.done.values().all(Vec::is_empty)
                && !got.left_out.is_empty(),
            "{field}: {got:?}"
        );
    }
}

#[test]
fn use_only_disjoint_declared_integer_blocks_for_a_recorded_input() {
    let check = |suite: &str, row: &str| {
        let mut data = sample();
        data["comparison_suite"] = json!("integer-pairs-v1");
        data["calls"][0]["test"] = json!("case-0");
        for side in ["original", "copy", "recorded"] {
            data[side]["input"]["suite"] = json!(hex(suite.as_bytes()));
            data[side]["tests"][0]["id"] = json!("case-0");
        }
        report_for(&data, row, suite)
    };
    let blocks = |s: &str| format!(r#"{{"cases":[[2,2]],"blocks":{s}}}"#);
    let id = "input-partition-coverage";
    let good = check(&blocks("[[2,2],[-8,1],[9,20]]"), id);
    assert_eq!(good.facts.len(), 2, "{good:?}");
    assert_eq!(
        good.facts[0].text.as_deref(),
        Some("Untested ranges by position in the suite: 2, 3.")
    );
    for bad in [
        "[]",
        "[[3,1]]",
        "[[1,2],[2,3]]",
        "[[-1,0]]",
        "[[1,3],[6,9],[7,10]]",
    ] {
        let suite = blocks(bad);
        assert_eq!(check(&suite, id).left_out.len(), 1);
        assert_eq!(check(&suite, "cell-table").facts.len(), 1);
    }
    assert_eq!(check("[[2,2]]", id).left_out.len(), 1);
    assert_eq!(
        check(r#"{"cases":[[2,2]],"blocks":[[1,2]],"blocks":[[2,8]]}"#, id)
            .left_out
            .len(),
        1
    );
}

#[test]
fn the_ledger_separates_missing_routes_from_impossible_ones() {
    let dir = Fixture::new("integer_series");
    let suite = "[[0,5]]";
    let code = "def classify(x):\n    y = -1\n    if x < 3:\n        y = 5\n    if 7 < x:\n        y = 6\n    return y\n";
    dir.write("src/data.py", code);
    dir.write("tests/data.json", suite);
    let mut data = sample();
    data["suite"] = json!("tests/data.json");
    data["comparison_suite"] = json!("integer-series-v1");
    data["calls"][0]["test"] = json!("case-0");
    data["calls"][0]["steps"] = json!([[0, 0], [1, 1], [2, 3], [3, 5], [4, 7]]);
    data["count"] = json!(5);
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["source"] = json!(hex(code.as_bytes()));
        data[side]["input"]["suite"] = json!(hex(suite.as_bytes()));
        data[side]["tests"][0]["id"] = json!("case-0");
        data[side]["tests"][0]["observed"] = json!(hex(b"5"));
    }
    let report = |input: &Value| {
        let record = Record::read(&input.to_string(), dir.root(), REV);
        super::facts(&record, "open-path-ledger", "report")
    };
    let hit = report(&data).unwrap();
    assert_eq!(
        hit[0].text.as_deref(),
        Some("Untested routes in decision order are FF, FT. Impossible routes excluded: 1.")
    );
    data["calls"][0]["steps"] = json!([[0, 0], [1, 2], [2, 4], [3, 6], [4, 7]]);
    assert_eq!(report(&data).unwrap_err(), Reason::ToolFailed);
}

#[test]
fn the_previous_route_count_needs_the_actual_base_and_matching_target() {
    let dir = Fixture::new("past_ledger");
    dir.git_init();
    dir.write("src/data.py", SOURCE);
    let suite = "[[2,2]]";
    dir.write("tests/data.json", suite);
    let revision = dir.commit("test: prepare the old comparison");
    let mut data = sample();
    data["suite"] = json!("tests/data.json");
    data["comparison_suite"] = json!("integer-pairs-v1");
    data["calls"][0]["test"] = json!("case-0");
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["suite"] = json!(hex(suite.as_bytes()));
        data[side]["tests"][0]["id"] = json!("case-0");
    }
    let head = Record::read(&data.to_string(), dir.root(), REV).unwrap();
    let path = dir.root().join("run.counted.json");
    let base = |old: &Value| {
        dir.write("run.counted.base.json", &old.to_string());
        super::prior(&head, &path, dir.root(), std::slice::from_ref(&revision))
    };
    assert_eq!(base(&data), None);
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["revision"] = json!(revision);
    }
    dir.write("tests/data.json", "[]");
    assert_eq!(base(&data), Some(1));
    for field in ["target", "source", "suite", "build"] {
        let mut bad = data.clone();
        for side in ["original", "copy", "recorded"] {
            bad[side]["input"][field] = json!("0".repeat(64));
        }
        assert_eq!(base(&bad), None, "{field}");
    }
}

#[test]
fn series_accept_the_declared_types_and_optional_semicolons_of_the_recorder() {
    let dir = Fixture::new("series_types");
    let suite = "[[2,5]]";
    dir.write("tests/data.json", suite);
    let mut data = sample();
    data["suite"] = json!("tests/data.json");
    data["comparison_suite"] = json!("integer-series-v1");
    data["calls"][0]["test"] = json!("case-0");
    data["calls"][0]["steps"] = json!([[0, 0], [1, 1], [2, 3], [3, 4]]);
    data["count"] = json!(4);
    let mut missed = vec![];
    for (lang, code) in [
        (
            "rs",
            "fn classify(x:i32) -> i32 {\n    let mut y: i32 = 0;\n    if x > 0 { y = 5; }\n    return y;\n}\n",
        ),
        (
            "go",
            "package main\nfunc classify(x int) int {\n    var y int = 0\n    if x > 0 { y = 5 }\n    return y\n}\n",
        ),
        (
            "ts",
            "function classify(x:number):number {\n    let y: number = 0\n    if (x > 0) { y = 5; }\n    return y;\n}\n",
        ),
        (
            "ts",
            "function classify(x:number):number {\n    let y = 0\n    if (x > 0) { y = 5; }\n    return y;\n}\n",
        ),
    ] {
        let path = format!("src/data.{lang}");
        dir.write(&path, code);
        data["path"] = json!(path);
        data["line"] = json!(if lang == "go" { 2 } else { 1 });
        for side in ["original", "copy", "recorded"] {
            data[side]["input"]["source"] = json!(hex(code.as_bytes()));
            data[side]["input"]["suite"] = json!(hex(suite.as_bytes()));
            data[side]["tests"][0]["id"] = json!("case-0");
            data[side]["tests"][0]["observed"] = json!(hex(b"5"));
        }
        let record = Record::read(&data.to_string(), dir.root(), REV).unwrap();
        if record.ledger.map(|entry| entry.count) != Ok(1) {
            missed.push(lang);
        }
    }
    assert!(missed.is_empty(), "{missed:?}");
}

#[test]
fn no_credit_for_missing_or_contradictory_operand_observations() {
    let dir = Fixture::new("boolean_inputs");
    let suite = r#"[["01",0]]"#;
    let code = "def classify(a, b):\n    if a and b:\n        return 1\n    return 0\n";
    dir.write("src/data.py", code);
    dir.write("tests/data.json", suite);
    let mut data = sample();
    data["suite"] = json!("tests/data.json");
    data["comparison_suite"] = json!("boolean-pairs-v1");
    data["calls"][0]["test"] = json!("case-0");
    data["calls"][0]["steps"] = json!([[0, 0], [1, 2], [2, 6]]);
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["source"] = json!(hex(code.as_bytes()));
        data[side]["input"]["suite"] = json!(hex(suite.as_bytes()));
        data[side]["tests"][0]["id"] = json!("case-0");
        data[side]["tests"][0]["observed"] = json!(hex(b"0"));
    }
    let report = |case: &Value, row: &str| {
        let record = Record::read(&case.to_string(), dir.root(), REV);
        super::facts(&record, row, "report")
    };
    for row in ["condition-coverage", "mcdc-unique-cause", "mcdc-masking"] {
        assert!(report(&data, row).is_ok(), "{row}");
        for (field, wrong) in [
            ("/calls/0/steps/1/1", json!(1)),
            ("/count", json!(4)),
            ("/calls/0/steps/2/0", json!(1)),
            ("/calls/0/test", json!("case-1")),
            ("/complete", json!(false)),
            ("/original/input/revision", json!("0".repeat(40))),
            ("/copy/input/source", json!(hex(b"stale"))),
            ("/recorded/input/suite", json!(hex(b"other"))),
            ("/recorded/finished", json!(false)),
            ("/copy/tests/0/passed", json!(false)),
            ("/original/tests/0/calls", json!(2)),
            ("/comparison_suite", json!("integer-pairs-v1")),
        ] {
            let mut bad = data.clone();
            *bad.pointer_mut(field).unwrap() = wrong;
            assert!(report(&bad, row).is_err(), "{field} in {row}");
        }
        let mut bad = data.clone();
        bad["count"] = json!(4);
        bad["calls"][0]["steps"] = json!([[0, 0], [1, 1], [2, 4], [3, 6]]);
        assert!(
            report(&bad, row).is_err(),
            "{row} accepted an evaluation that never ran"
        );
    }
}

#[test]
fn a_valid_unrelated_walk_has_a_location_even_without_an_integer_suite() {
    let report = read(&sample());
    for row in ["mcdc-unique-cause", "mcdc-masking"] {
        let facts = super::facts(&report, row, "report").unwrap();
        assert_eq!(facts[0].unit.as_deref(), Some("unsupported"));
        assert_eq!(facts[0].path.as_deref(), Some("src/data.py"));
    }
}

#[test]
fn transition_reports_need_an_ordered_test_with_actual_replies() {
    use crate::adapters::{ADAPTERS, Request, Room};
    let dir = Fixture::new("requests_between_states");
    let row = "state-transition-coverage";
    let examples: toml::Value = toml::from_str(include_str!(
        "../../../../fixtures/measures/counted_copy/state-transition-coverage/cases.toml"
    ))
    .unwrap();
    let files = &examples["any"]["lookalike"]["files"];
    for path in ["src/data.py", "tests/data.json"] {
        dir.write(path, files[path].as_str().unwrap());
    }
    let report = dir.root().join("steps.states.json");
    let req = Request {
        format: 1,
        id: "requests".into(),
        tree: "0".repeat(40),
        folder: dir.root().display().to_string(),
        adapter: "counted_copy".into(),
        items: std::collections::BTreeMap::from([(
            row.to_owned(),
            vec![format!("report:{}", report.display())],
        )]),
        rows: vec![row.into()],
        ..Request::default()
    };
    let room = Room::open(dir.root()).unwrap();
    let adapter = ADAPTERS.iter().find(|a| a.name() == req.adapter).unwrap();
    let check = |data: &Value| {
        dir.write("steps.states.json", &data.to_string());
        let evidence = adapter.run(&req, &room).unwrap().checked(&req, &[]);
        evidence.left_out.is_empty() && !evidence.facts.is_empty()
    };
    let data: Value = serde_json::from_str(files["run.counted.json"].as_str().unwrap()).unwrap();
    assert!(check(&data));
    for (field, wrong) in [
        ("/calls/0/steps/0/1", json!(1)),
        ("/calls/1/steps/1/1", json!(0)),
        ("/calls/2/steps/2/1", json!(1)),
        ("/calls/3/closed", json!(false)),
        ("/calls/1/id", json!(0)),
        ("/comparison_suite", json!("boolean-pairs-v1")),
        ("/count", json!(9)),
        ("/complete", json!(false)),
        ("/function", json!("other")),
        ("/line", json!(2)),
        ("/copy/exit", json!(1)),
        ("/recorded/finished", json!(false)),
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(field).unwrap() = wrong;
        assert!(!check(&bad), "{field}");
    }
    let mut swapped = data.clone();
    swapped["calls"].as_array_mut().unwrap().swap(1, 2);
    assert!(!check(&swapped));
    let mut wrong = data;
    for side in ["original", "copy", "recorded"] {
        wrong[side]["tests"][0]["observed"] = json!(hex(b"0000"));
    }
    assert!(!check(&wrong));
}
