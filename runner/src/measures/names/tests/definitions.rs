//! Exact arithmetic for the definitions a changed function asks the reader to open.

use crate::engine::answer::{Amount, Bound, Outcome};
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;
use std::fmt::Write;

const ROW: &str = "definitions-to-open";

fn tokens(source: &str) -> u64 {
    let report = judged(ROW, &[("lib.rs", source)], Some(&[]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    let (own, _) = rows
        .iter()
        .find(|(own, _)| own.place.name.as_deref() == Some("run"))
        .unwrap();
    assert_eq!(own.sides.head.bound, Bound::Exact);
    let Amount::Count(count) = own.sides.head.amount else {
        panic!("{own:?}")
    };
    count
}

#[test]
fn the_function_and_each_named_signature_count_once() {
    // Six tokens for the empty function, four per call, four for one signature.
    assert_eq!(tokens("fn run() {}"), 6);
    assert_eq!(
        tokens("fn idle() {} fn run() { idle(); idle(); }"),
        6 + 8 + 4
    );
    assert_eq!(tokens("fn run() { run(); }"), 6 + 4);
}

#[test]
fn an_error_path_counts_the_body_instead_of_the_signature_alone() {
    let plain = tokens("fn check() {} fn run() { check(); }");
    let full = tokens("fn check() { read()?; } fn read() {} fn run() { check(); }");
    // Braces and read ( ) ? ;. The transitive callee is beyond this question.
    assert_eq!(full, plain + 7);
}

#[test]
fn changing_another_type_changes_the_size_of_the_read() {
    let old = [("lib.rs", "struct Tag; fn run(tag: Tag) {}")];
    let new = [("lib.rs", "struct Tag { slot: u32 } fn run(tag: Tag) {}")];
    let report = judged(ROW, &new, Some(&old));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert_eq!(rows.len(), 1);
    let own = &rows[0].0;
    assert_eq!(own.sides.head.amount, Amount::Count(9 + 7));
}

#[test]
fn a_doubtful_receiver_discloses_the_share_and_never_chooses_a_body() {
    let text = "class Key:\n    def renew(self): pass\ndef run(other): other.renew()\n";
    let report = judged(ROW, &[("bits.py", text)], Some(&[]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    let (own, _) = rows
        .iter()
        .find(|(own, _)| own.place.name.as_deref() == Some("run"))
        .unwrap();
    assert!(own.text.contains("1 of 1"), "{own:?}");
    assert_ne!(own.sides.head.bound, Bound::Exact);
}

#[test]
fn the_two_hundredth_function_allows_a_rank_but_one_less_only_a_value() {
    for (count, expected) in [(198, Crossing::TooFew), (199, Crossing::Beyond)] {
        let mut others = String::new();
        for i in 0..count {
            writeln!(others, "fn unit{i}() {{}}").unwrap();
        }
        let base = format!("{others}fn run() {{}}");
        let head = format!("{others}fn run() {{ unit0(); }}");
        let report = judged(ROW, &[("lib.rs", &head)], Some(&[("lib.rs", &base)]));
        assert_eq!(report.crossings, [expected], "{report:?}");
    }
}

#[test]
fn a_field_write_requires_the_body_but_local_initialization_does_not() {
    let count = |code: &str| {
        let report = judged(ROW, &[("lib.ts", code)], Some(&[]));
        let Outcome::Found { rows, .. } = report.outcome else {
            panic!("{report:?}")
        };
        let run = rows
            .iter()
            .find(|(own, _)| own.place.name.as_deref() == Some("run"))
            .unwrap();
        run.0.sides.head.amount
    };
    let empty = count("function set(obj) {} function run(obj) {set(obj);}");
    let local = count("function set(obj) {let n = 1;} function run(obj) {set(obj);}");
    let writes = count("function set(obj) {obj.key = 1;} function run(obj) {set(obj);}");
    assert_eq!(local, empty);
    assert_ne!(
        writes, empty,
        "a caller has to open the body to see the write"
    );
}

#[test]
fn a_missing_relative_import_cannot_give_an_exact_cost() {
    let code = "import {size} from './missing'; function run() { return size(); }";
    let report = judged(ROW, &[("read.ts", code)], Some(&[]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert_eq!(rows[0].0.sides.head.bound, Bound::AtLeast);
    assert!(rows[0].0.text.contains("1 of 1"));
}

#[test]
fn a_shared_method_name_does_not_visit_every_class_for_each_receiver() {
    crate::counted::assert_linear(350, |count| {
        let mut code = String::new();
        for n in 0..count {
            writeln!(
                code,
                "class Adapter{n}:\n    def renew(self): pass\ndef visit{n}(x): x.renew()"
            )
            .unwrap();
        }
        let report = judged(ROW, &[("items.py", &code)], Some(&[]));
        let Outcome::Found { rows, .. } = report.outcome else {
            panic!("{report:?}")
        };
        assert_eq!(rows.len(), 2 * count);
        let sample = rows
            .iter()
            .find(|(own, _)| own.place.name.as_deref() == Some("visit0"))
            .unwrap();
        assert!(sample.0.text.contains("1 of 1"));
    });
}

#[test]
fn enough_uncertain_functions_can_change_the_percentile() {
    let mut before = String::from("class Adapter:\n    def renew(self): pass\n");
    for i in 0..199 {
        writeln!(before, "def visit{i}(x): x.renew()").unwrap();
    }
    let head = format!("{before}def plan():\n    return [1,2,3,4,5,6,7,8,9]\n");
    let report = judged(ROW, &[("m.py", &head)], Some(&[("m.py", &before)]));
    assert_eq!(report.crossings, [Crossing::NotComparable], "{report:?}");
}

#[test]
fn the_old_cost_moves_with_the_function() {
    use crate::engine::answer::{BaseValue, PairKind};
    let text = "fn run() { let answer = 42; }";
    let report = judged(ROW, &[("new.rs", text)], Some(&[("old.rs", text)]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    let sides = &rows[0].0.sides;
    assert!(
        matches!(&sides.bases[..], [BaseValue::Known { value, pair:PairKind::Moved, path:Some(path) }] if *value == sides.head && path.ends_with("old.rs")),
        "{sides:?}"
    );
}

#[test]
fn a_library_call_needs_no_project_definition() {
    let code = "import math\ndef run(x): return math.sqrt(x)";
    let report = judged(ROW, &[("m.py", code)], Some(&[]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert_eq!(rows[0].0.sides.head.amount, Amount::Count(13));
    assert_eq!(rows[0].0.sides.head.bound, Bound::Exact);
}

#[test]
fn local_reassignment_does_not_make_a_caller_open_the_body() {
    let count = |body: &str| {
        let code = format!("let n = 0; function set(x) {{ {body} }} function run() {{set(0);}}");
        let report = judged(ROW, &[("m.ts", &code)], Some(&[]));
        let Outcome::Found { rows, .. } = report.outcome else {
            panic!("{report:?}")
        };
        rows.iter()
            .find(|(own, _)| own.place.name.as_deref() == Some("run"))
            .unwrap()
            .0
            .sides
            .head
            .amount
    };
    assert_eq!(count("let n = 1; n += 2;"), count(""));
    assert_eq!(count("x = 2;"), count(""));
    assert_ne!(count("if (x) { let n = 1; } n = 2;"), count(""));
}

#[test]
fn twenty_five_types_in_fourteen_modules_each_count_once() {
    let mut files = vec![String::new(); 14];
    let mut imports = String::new();
    let mut params = Vec::new();
    for i in 0..25 {
        let index = i % 14;
        writeln!(files[index], "class Tag{i}: pass").unwrap();
        writeln!(imports, "from unit{index} import Tag{i}").unwrap();
        params.push(format!("arg{i}: Tag{i}"));
    }
    let code = format!("{imports}def run({}): pass\n", params.join(", "));
    let paths: Vec<_> = (0..14).map(|i| format!("unit{i}.py")).collect();
    let mut all: Vec<_> = paths
        .iter()
        .zip(&files)
        .map(|(p, f)| (p.as_str(), f.as_str()))
        .collect();
    all.push(("view.py", &code));
    let report = judged(ROW, &all, Some(&[]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    // def run ( ... ) : pass. Four tokens for each parameter except the last comma.
    assert_eq!(rows[0].0.sides.head.amount, Amount::Count(6 + 99 + 25 * 4));
    assert_eq!(rows[0].0.sides.head.bound, Bound::Exact);
}

#[test]
fn twenty_five_standard_library_calls_count_only_the_caller() {
    let mut code = String::from("import math\ndef run(x):\n");
    for name in "cos sin tan cosh sinh tanh asin acos atan asinh acosh atanh log log2 log10 sqrt exp floor ceil trunc fabs degrees radians isfinite isnan".split_whitespace() {
        writeln!(code,"    math.{name}(x)").unwrap();
    }
    let report = judged(ROW, &[("m.py", &code)], Some(&[]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert_eq!(rows[0].0.sides.head.amount, Amount::Count(6 + 25 * 6));
    assert_eq!(rows[0].0.sides.head.bound, Bound::Exact);
}

#[test]
fn a_broken_imported_module_cannot_give_an_exact_cost() {
    let code = "import {size} from './util'; function run() { return size(); }";
    let report = judged(
        ROW,
        &[
            ("m.ts", code),
            ("util.ts", "export function size() { return 1; } /*"),
        ],
        Some(&[]),
    );
    let Outcome::Found { rows, .. } = &report.outcome else {
        panic!("{report:?}")
    };
    let own = rows
        .iter()
        .find(|(own, _)| own.place.name.as_deref() == Some("run"))
        .unwrap();
    assert_eq!(own.0.sides.head.bound, Bound::AtLeast, "{report:?}");
}

#[test]
fn an_unread_file_can_alter_the_percentile() {
    let mut before = String::new();
    for i in 0..200 {
        writeln!(before, "fn small{i}() {{}}").unwrap();
    }
    let head = format!("{before}fn run() {{ small1(); }}");
    let report = judged(
        ROW,
        &[("m.rs", &head), ("other.rs", "/*")],
        Some(&[("m.rs", &before)]),
    );
    assert_ne!(report.crossings, [Crossing::Beyond], "{report:?}");
}

#[test]
fn the_top_five_percent_only_matters_when_the_value_grows() {
    let mut others = String::new();
    for i in 0..199 {
        writeln!(others, "fn small{i}() {{}}").unwrap();
    }
    let head = format!("{others}fn run() {{ small1(); }}");
    for old in ["small2();", "small1(); small2();"] {
        let base = format!("{others}fn run() {{ {old} }}");
        let report = judged(ROW, &[("m.rs", &head)], Some(&[("m.rs", &base)]));
        assert_eq!(report.crossings, [Crossing::Within], "{report:?}");
    }
    let report = judged(ROW, &[("m.rs", &head)], None);
    assert!(matches!(report.outcome, Outcome::Unknown { .. }));
}
