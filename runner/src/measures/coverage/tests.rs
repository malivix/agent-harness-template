//! What a report means for a change. The reports are those that the tools write for such code.

use std::collections::BTreeMap;

use crate::adapters::{ADAPTERS, Evidence, LeftOut, Request, Room};
use crate::engine::answer::{Amount, BaseValue, Outcome, Reason};
use crate::fixture::Fixture;
use crate::measures::{Catalog, UNITS};
use crate::parsers::facts::{Beside, Case};

/// What a row says: its findings and its gaps.
type Said = (Vec<String>, Vec<String>);

fn evidence(fixture: &Fixture, row: &str, reports: &[(&str, &str)]) -> Evidence {
    let place = |(name, text): &(&str, &str)| {
        fixture.write(name, text);
        format!("report:{}", fixture.root().join(name).display())
    };
    let room = Room::open(fixture.root()).unwrap();
    let request = Request {
        format: 1,
        id: String::new(),
        adapter: "coverage".to_owned(),
        tree: String::new(),
        bases: vec![String::new()],
        changed: Vec::new(),
        rows: vec![row.to_owned()],
        items: BTreeMap::from([(row.to_owned(), reports.iter().map(place).collect())]),
        probes: Vec::new(),
        seed: 1,
        deadline_s: 60,
        folder: fixture.root().display().to_string(),
        label: String::new(),
    };
    let mut adapters = ADAPTERS.iter();
    let adapter = adapters.find(|own| own.name() == "coverage").unwrap();
    adapter.run(&request, &room).unwrap().checked(&request, &[])
}

fn judge(name: &str, row: &str, case: &Case, reports: &[(&str, &str)]) -> Said {
    let fixture = Fixture::new(&format!("coverage_unit_{name}"));
    case.write(fixture.root()).unwrap();
    let evidence = evidence(&fixture, row, reports);
    judge_with(row, case, &evidence)
}

fn outcome(row: &str, case: &Case, evidence: &Evidence) -> Outcome {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(row).unwrap();
    let mut units = UNITS.iter();
    let entry = units.find(|entry| entry.unit.name() == row.unit).unwrap();
    let beside = Beside {
        evidence: Some(evidence),
        ..Beside::NOTHING
    };
    case.judge(row, entry.unit, beside).unwrap().outcome
}

fn judge_with(row: &str, case: &Case, evidence: &Evidence) -> Said {
    let gap = |gap: &crate::engine::answer::Gap| {
        let lines = gap
            .lines
            .map_or_else(String::new, |own| format!(":{}", own.first));
        format!("{}{lines} {}", gap.path.display(), gap.reason.text())
    };
    match outcome(row, case, evidence) {
        Outcome::Found { rows, open, .. } => {
            let found = rows.iter().map(|(own, _)| {
                let lines = own.place.lines.unwrap();
                let name = own.place.name.as_deref().unwrap_or("-");
                format!("{}-{} {name}", lines.first, lines.last)
            });
            (found.collect(), open.iter().map(gap).collect())
        }
        Outcome::Unknown { open, .. } => (Vec::new(), open.iter().map(gap).collect()),
        Outcome::Clear { .. } | Outcome::Unchanged { .. } => (vec!["clear".to_owned()], Vec::new()),
        Outcome::NoneNew { open, .. } => (
            vec!["nothing new".to_owned()],
            open.iter().map(gap).collect(),
        ),
        Outcome::NotHere => (vec!["not here".to_owned()], Vec::new()),
    }
}

/// All of `path` is new.
fn new_file(path: &str, text: &str) -> Case {
    Case {
        files: BTreeMap::from([(path.to_owned(), text.to_owned())]),
        base: Some(BTreeMap::new()),
        ..Case::default()
    }
}

fn report(path: &str, records: &str) -> String {
    format!("SF:{path}\n{}\nend_of_record\n", records.replace(' ', "\n"))
}

const SCRIPT: &str = "\
export function pay(sum: number): number {
  if (sum < 0) {
    throw new Error(\"below zero\");
  }
  if (sum > 100) throw new Error(\"too much\");
  return sum + 1;
}

export function never(a: number): number {
  // Twice.
  return a * 2;
}

export const half = (a: number): number => a / 2;
";

/// V8 gives every line a count, also empty ones, and a line that starts well ran.
const SCRIPT_REPORT: &str = "FN:1,pay FN:9,never FN:14,half FNDA:2,pay FNDA:0,never FNDA:0,half \
    BRDA:2,2,0,1 BRDA:5,3,0,0 BRDA:5,4,0,1 DA:1,1 DA:2,2 DA:3,1 DA:4,1 DA:5,2 DA:6,1 DA:7,2 DA:8,1 \
    DA:9,1 DA:10,0 DA:11,0 DA:12,0 DA:13,1 DA:14,1";

fn script(row: &str) -> Said {
    let case = new_file("src/pay.ts", SCRIPT);
    let report = report("src/pay.ts", SCRIPT_REPORT);
    judge(&format!("script_{row}"), row, &case, &[("a.info", &report)])
}

#[test]
fn a_function_on_one_line_did_not_run_because_its_line_did() {
    let (found, open) = script("line-coverage");
    assert_eq!(found, ["11-11 never", "14-14 half"]);
    assert_eq!(open, [""; 0]);
    assert_eq!(script("function-coverage").0, ["9-9 never", "14-14 half"]);
}

#[test]
fn an_error_behind_a_decision_on_one_line_is_unknown() {
    let (found, open) = script("error-paths-tested");
    assert_eq!(found, [""; 0]);
    assert_eq!(open, ["src/pay.ts:5 a part was not read"]);
    assert_eq!(script("branch-coverage").0, ["5-5 pay"]);
}

#[test]
fn without_a_word_about_a_function_on_one_line_it_is_unknown() {
    let case = new_file("a.ts", "export const half = (a: number) => a / 2;\n");
    let report = report("a.ts", "DA:1,1");
    for row in ["line-coverage", "function-coverage"] {
        let (found, open) = judge(&format!("half_{row}"), row, &case, &[("a.info", &report)]);
        assert_eq!(found, [""; 0], "{row}");
        assert_eq!(open, ["a.ts:1 nothing was reported about it"], "{row}");
    }
}

/// `coverage.py` names only the first line of a statement.
#[test]
fn a_changed_line_inside_of_a_long_statement_is_judged_with_it() {
    let text = "def pay(sum):\n    if sum:\n        return 1\n    return call(\n        sum,\n        \
                rate=2,\n    )\n";
    let mut case = new_file("pay.py", text);
    case.base = Some(BTreeMap::from([(
        "pay.py".to_owned(),
        text.replace("rate=2", "rate=1"),
    )]));
    let ask = |name: &str, last: &str| {
        let report = report("pay.py", &format!("DA:1,1 DA:2,1 DA:3,1 {last}"));
        judge(name, "line-coverage", &case, &[("a.info", &report)]).0
    };
    assert_eq!(ask("long_dead", "DA:4,0"), ["6-6 pay"]);
    assert_eq!(ask("long_ran", "DA:4,1"), ["clear"]);
}

#[test]
fn a_function_that_no_report_knows_is_unknown_in_each_row() {
    let text = "pub fn known() -> u8 {\n    1\n}\n\npub fn other(a: u8) -> Result<u8, u8> {\n    \
                if a > 1 {\n        return Err(a);\n    }\n    Ok(1)\n}\n";
    let case = new_file("src/a.rs", text);
    let report = report("src/a.rs", "DA:1,1 DA:2,1 DA:3,1");
    for row in [
        "line-coverage",
        "function-coverage",
        "crap",
        "branch-coverage",
    ] {
        let (_, open) = judge(&format!("other_{row}"), row, &case, &[("a.info", &report)]);
        assert_eq!(open, ["src/a.rs:5 nothing was reported about it"], "{row}");
    }
}

#[test]
fn a_file_that_no_report_knows_is_unknown_when_it_can_run() {
    let report = report("src/b.py", "DA:1,1");
    let ask = |name: &str, path: &str, text: &str| {
        let case = new_file(path, text);
        judge(name, "line-coverage", &case, &[("a.info", &report)])
    };
    let gap = |path: &str| {
        (
            Vec::new(),
            vec![format!("{path} nothing was reported about it")],
        )
    };
    assert_eq!(ask("no_1", "src/a.py", "LIMIT = f()\n"), gap("src/a.py"));
    assert_eq!(ask("no_2", "a.rs", "fn f() {}\n"), gap("a.rs"));
    // Types alone cannot run, and nobody asks for the coverage of tests.
    let clear = (vec!["clear".to_owned()], Vec::new());
    assert_eq!(ask("no_3", "a.rs", "pub struct A;\n"), clear);
    assert_eq!(ask("no_4", "tests/a.py", "assert f()\n"), clear);
}

#[test]
fn one_missing_report_takes_the_findings_of_the_others_back() {
    let case = new_file("a.py", "def f():\n    return 1\n");
    let fixture = Fixture::new("coverage_unit_missing");
    case.write(fixture.root()).unwrap();
    let report = report("a.py", "DA:1,1 DA:2,0");
    let row = "line-coverage";
    let mut evidence = evidence(&fixture, row, &[("a.info", &report)]);
    assert_eq!(judge_with(row, &case, &evidence).0, ["2-2 f"]);
    let left = LeftOut::new(row, "report:b.info", Reason::ReportCut);
    evidence.left_out.push(left);
    let said = judge_with(row, &case, &evidence);
    assert_eq!(
        said,
        (Vec::new(), vec!["b.info the report is cut".to_owned()])
    );
}

#[test]
fn a_report_about_a_longer_file_is_about_another_one() {
    let case = new_file("a.py", "def f():\n    return 1\n");
    let report = report("a.py", "DA:1,1 DA:2,1 DA:9,1");
    let (_, open) = judge("longer", "line-coverage", &case, &[("a.info", &report)]);
    assert_eq!(open, ["a.py the report is about other files"]);
}

#[test]
fn error_paths_are_found_in_each_language() {
    let all_dead = |text: &str| {
        let line = |at: usize| format!("DA:{at},{}", u8::from(at == 1));
        let lines: Vec<String> = (1..=text.lines().count()).map(line).collect();
        lines.join(" ")
    };
    let rust = "pub fn f(a: R) -> R {\n    match a {\n        Ok(b) => g(b),\n        Err(e) => \
                {\n            log(e);\n        }\n    }\n}\npub fn g(a: u8) -> R {\n    \
                h()?;\n    Err(a)\n}\n";
    let go = "package a\nfunc F(a int) (int, error) {\n\tif a > 1 {\n\t\treturn 0, wrapErr(a)\n\t}\n\
              \tif a > 0 {\n\t\treturn 2, nil\n\t}\n\treturn g(a)\n}\n\
              func G(a int) int {\n\tif a > 1 {\n\t\treturn errno\n\t}\n\treturn 1\n}\n";
    let python = "def f(a):\n    try:\n        return a()\n    except OSError:\n        \
                  return None\n";
    for (path, text, wanted) in [
        ("a.rs", rust, vec!["5-5 f", "11-11 g"]),
        ("a.go", go, vec!["4-4 F"]),
        ("a.py", python, vec!["5-5 f"]),
    ] {
        let case = new_file(path, text);
        let report = report(path, &all_dead(text));
        let (found, open) = judge(
            &format!("errors_{path}"),
            "error-paths-tested",
            &case,
            &[("a.info", &report)],
        );
        // All lines are one stretch, so only the first ending of each function counts.
        assert_eq!(found, wanted, "{path}");
        // Its line ran, and nobody knows whether `?` ever left there.
        let doubt: &[&str] = if path == "a.rs" {
            &["a.rs:10 a part was not read"]
        } else {
            &[]
        };
        assert_eq!(open, doubt, "{path}");
    }
}

#[test]
fn a_pattern_makes_no_error() {
    let text = "pub fn f(a: R) -> u8 {\n    if let Err(e) = a {\n        return log(e);\n    }\n    \
                let Err(b) = a else {\n        return 1;\n    };\n    b\n}\n";
    let case = new_file("a.rs", text);
    let report = report("a.rs", "DA:1,1 DA:2,1 DA:3,1 DA:5,0 DA:6,0 DA:8,0");
    let said = judge(
        "pattern",
        "error-paths-tested",
        &case,
        &[("a.info", &report)],
    );
    assert_eq!(said.0, ["clear"]);
}

#[test]
fn an_answer_with_wrong_numbers_is_unknown() {
    let case = new_file("a.py", "def f():\n    return 1\n");
    let fixture = Fixture::new("coverage_unit_numbers");
    case.write(fixture.root()).unwrap();
    let report = report("a.py", "DA:1,1 DA:2,1");
    let row = "line-coverage";
    let good = evidence(&fixture, row, &[("a.info", &report)]);
    assert_eq!(judge_with(row, &case, &good).0, ["clear"]);
    for value in [-1.0, 0.5, 1e12, f64::NAN] {
        let mut wrong = good.clone();
        wrong.facts[0].value = value;
        let (found, open) = judge_with(row, &case, &wrong);
        assert_eq!(found, [""; 0], "{value}");
        assert_eq!(open, [" a form that the reader does not know"], "{value}");
    }
}

/// V8 writes one record for each block that ran less often than what is around it, and none for a
/// decision that went both ways.
#[test]
fn a_block_of_v8_that_never_ran_is_a_way_that_never_ran() {
    let text =
        "export function f(a: number) {\n  if (a < 0) {\n    return 1;\n  }\n  return 2;\n}\n";
    let case = new_file("a.ts", text);
    let ask = |name: &str, last: &str| {
        let report = report(
            "a.ts",
            &format!("FN:1,f FNDA:1,f BRDA:1,0,0,1 DA:1,1 {last}"),
        );
        judge(name, "branch-coverage", &case, &[("a.info", &report)])
    };
    let lines = "DA:2,1 DA:3,0 DA:4,1 DA:5,1";
    let one = ask("v8_block", &format!("BRDA:2,1,0,0 {lines}"));
    assert_eq!(one, (vec!["2-2 f".to_owned()], Vec::new()));
    // A decision that itself never ran is what another row says.
    let none = ask("v8_dead", "BRDA:2,1,0,- DA:2,0 DA:3,0 DA:4,0 DA:5,0");
    assert_eq!(none.0, ["clear"]);
}

#[test]
fn branches_of_one_function_do_not_speak_for_another() {
    let text = "export function one(a: number) {\n  return a ? 1 : 2;\n}\nexport function \
                two(a: number) {\n  return a ? 1 : 2;\n}\n";
    let case = new_file("a.ts", text);
    let report = report("a.ts", "DA:1,1 DA:2,1 BRDA:2,0,0,1 BRDA:2,0,1,1");
    let (_, open) = judge(
        "one_known",
        "branch-coverage",
        &case,
        &[("a.info", &report)],
    );
    assert_eq!(open, ["a.ts:4 nothing was reported about it"]);
}

/// `coverage.py` says that a function ran when its `def` ran, and it gives the line of the body.
#[test]
fn what_python_reports_say_about_functions_is_no_proof() {
    let text = "class A:\n    def open(self): return 1\n\n    def outer(self):\n        def \
                inner():\n            return 1\n        return 2\n";
    let case = new_file("a.py", text);
    let report = report(
        "a.py",
        "DA:1,1 DA:2,1 DA:4,1 DA:5,1 DA:6,0 DA:7,1 FN:2,2,A.open FNDA:1,A.open \
         FN:5,7,A.outer FNDA:1,A.outer",
    );
    let (found, open) = judge(
        "py_names",
        "function-coverage",
        &case,
        &[("a.info", &report)],
    );
    assert_eq!(found, [""; 0]);
    assert_eq!(open, ["a.py:2 nothing was reported about it"]);
}

/// A Go profile that was cut between two lines looks whole.
#[test]
fn a_function_that_a_report_knows_in_part_is_unknown() {
    let text = "package a\n\nfunc F(a int) int {\n\tif a > 1 {\n\t\treturn 1\n\t}\n\treturn 2\n}\n";
    let mut case = new_file("a.go", text);
    case.files
        .insert("go.mod".to_owned(), "module b.c/a\n\ngo 1.22\n".to_owned());
    let blocks = [
        "mode: set\nb.c/a/a.go:4.2,4.10 1 1\n",
        "b.c/a/a.go:5.3,6.1 1 1\n",
        "b.c/a/a.go:7.2,7.10 1 1\n",
    ];
    for row in ["line-coverage", "crap"] {
        let ask = |count: usize| {
            let profile = blocks[..count].concat();
            judge(
                &format!("part_{row}_{count}"),
                row,
                &case,
                &[("a.out", &profile)],
            )
        };
        for count in [1, 2] {
            let wanted = (
                Vec::new(),
                vec!["a.go:3 nothing was reported about it".to_owned()],
            );
            assert_eq!(ask(count), wanted, "{row} {count}");
        }
        assert_eq!(ask(3).1, [""; 0], "{row}");
    }
}

#[test]
fn an_error_that_shares_its_line_with_the_good_way_is_unknown() {
    let rust = "pub fn f(a: R) -> R {\n    let b = g(a)?;\n    if b {\n        bail!(\"no\");\n    \
                }\n    ensure!(b, \"no\");\n    Ok(b)\n}\n";
    let script = "export function f(a: () => Promise<number>) {\n  return a().catch(() => 1);\n}\n";
    let named = "package a\nfunc F(a int) (b int, err error) {\n\tif a > 1 {\n\t\terr = g()\n\t\t\
                 return\n\t}\n\treturn 1, nil\n}\n";
    let last = "package a\nfunc F(a int) error {\n\terr := g()\n\treturn err\n}\n";
    for (name, path, text, dead, found, open) in [
        (
            "rust",
            "a.rs",
            rust,
            4,
            vec!["4-4 f"],
            vec!["a.rs:2 a part was not read"],
        ),
        (
            "script",
            "a.ts",
            script,
            0,
            vec![],
            vec!["a.ts:2 a part was not read"],
        ),
        (
            "named",
            "a.go",
            named,
            0,
            vec![],
            vec!["a.go:5 a part was not read"],
        ),
        (
            "last",
            "a.go",
            last,
            0,
            vec![],
            vec!["a.go:4 a part was not read"],
        ),
    ] {
        let line = |at: usize| format!("DA:{at},{}", u8::from(at != dead));
        let lines: Vec<String> = (1..=text.lines().count()).map(line).collect();
        let report = report(path, &lines.join(" "));
        let said = judge(
            &format!("shared_{name}"),
            "error-paths-tested",
            &new_file(path, text),
            &[("a.info", &report)],
        );
        let own = |all: Vec<&str>| all.into_iter().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(said, (own(found), own(open)), "{name}");
    }
}

#[test]
fn a_go_error_without_a_telling_name_is_one() {
    let text = "package a\nfunc F(a int) (int, error) {\n\tif a > 1 {\n\t\treturn 0, io.EOF\n\t}\n\
                \treturn g(a), nil\n}\n";
    let report = report("a.go", "DA:2,1 DA:3,1 DA:4,0 DA:6,1");
    let case = new_file("a.go", text);
    let said = judge(
        "go_eof",
        "error-paths-tested",
        &case,
        &[("a.info", &report)],
    );
    assert_eq!(said, (vec!["4-4 F".to_owned()], Vec::new()));
}

/// The line of `def` runs when the file is read, so it is no part of what the tests ran.
#[test]
fn a_python_function_that_never_ran_has_the_score_of_no_coverage() {
    let ifs = "    if a:\n        a = 0\n".repeat(5);
    let text = format!("def f(a):\n{ifs}\n\ndef g(a): return a\n");
    let dead: Vec<String> = (2..12).map(|line| format!("DA:{line},0")).collect();
    let report = report("a.py", &format!("DA:1,1 DA:14,1 {}", dead.join(" ")));
    let case = new_file("a.py", &text);
    let fixture = Fixture::new("coverage_unit_crap");
    case.write(fixture.root()).unwrap();
    let evidence = evidence(&fixture, "crap", &[("a.info", &report)]);
    let (found, open) = judge_with("crap", &case, &evidence);
    assert_eq!(found, ["1-1 f"]);
    assert_eq!(open, ["a.py:14 nothing was reported about it"]);
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("crap").unwrap();
    let unit = UNITS
        .iter()
        .find(|own| own.unit.name() == row.unit)
        .unwrap();
    let beside = Beside {
        evidence: Some(&evidence),
        ..Beside::NOTHING
    };
    let Outcome::Found { rows, .. } = case.judge(row, unit.unit, beside).unwrap().outcome else {
        panic!("no value");
    };
    // 6 * 6 + 6.
    assert_eq!(rows[0].0.sides.head.amount, Amount::Number(42.0));
}

#[test]
fn a_line_that_can_run_without_its_error_is_no_proof() {
    let python = "def f(a):\n    match a:\n        case 1: raise ValueError\n    try:\n        \
                  a()\n    except OSError: raise ValueError\n";
    let script = "function f(a) {\n  switch (a) {\n    case 1: g(); throw a;\n  }\n}\n";
    let rust = "fn f(a: R) -> R {\n    a.or_else(|b| Err(b))\n}\n";
    let far = format!("fn f() -> R {{\n    g({}Err(1))\n}}\n", "1, ".repeat(600));
    let sure = "fn f(a: u8) -> R {\n    match a {\n        1 | 2 => Err(a),\n    }\n}\n";
    for (name, path, text, line) in [
        ("python", "a.py", python, Some(3)),
        ("script", "a.js", script, Some(3)),
        ("rust", "a.rs", rust, Some(2)),
        ("far", "a.rs", &far, Some(2)),
        ("sure", "a.rs", sure, None),
    ] {
        let lines: Vec<String> = (1..=text.lines().count())
            .map(|at| format!("DA:{at},1"))
            .collect();
        let report = report(path, &lines.join(" "));
        let case = new_file(path, text);
        let (_, open) = judge(
            &format!("line_{name}"),
            "error-paths-tested",
            &case,
            &[("a.info", &report)],
        );
        let wanted = line.map(|line| format!("{path}:{line} a part was not read"));
        assert_eq!(open, Vec::from_iter(wanted), "{name}");
    }
}

const TOP: &str = "\
import os

LIMIT = os.cpu_count()
if LIMIT > 3:
    raise ValueError(
        LIMIT,
    )
try:
    import fast
except ImportError:
    fast = None
";

/// Python runs this code when it loads the file, and no function holds it.
#[test]
fn code_outside_of_functions_is_judged_too() {
    let ask = |row: &str, name: &str, records: &str| {
        let case = new_file("a.py", TOP);
        let report = report("a.py", records);
        judge(
            &format!("top_{row}_{name}"),
            row,
            &case,
            &[("a.info", &report)],
        )
    };
    let gap = |line: u32, why: &str| (Vec::new(), vec![format!("a.py:{line} {why}")]);
    let silent = "nothing was reported about it";
    let short = "DA:1,1 DA:3,1";
    assert_eq!(ask("line-coverage", "short", short), gap(4, silent));
    assert_eq!(ask("branch-coverage", "short", short), gap(4, silent));
    let unread = gap(5, "a part was not read");
    assert_eq!(ask("error-paths-tested", "short", short), unread);
    let whole =
        "DA:1,1 DA:3,1 DA:4,1 DA:5,0 DA:8,1 DA:9,1 DA:10,0 DA:11,0 BRDA:4,0,0,1 BRDA:4,0,1,0";
    let found = |all: &[&str]| (all.iter().map(|&own| own.to_owned()).collect(), Vec::new());
    assert_eq!(
        ask("line-coverage", "whole", whole),
        found(&["5-6 -", "10-11 -"])
    );
    assert_eq!(ask("branch-coverage", "whole", whole), found(&["4-4 -"]));
    assert_eq!(
        ask("error-paths-tested", "whole", whole),
        found(&["5-5 -", "11-11 -"])
    );
    let ran = "DA:1,1 DA:3,1 DA:4,1 DA:5,1 DA:8,1 DA:9,1 DA:10,1 DA:11,1 BRDA:4,0,0,1 BRDA:4,0,1,1";
    for row in ["line-coverage", "branch-coverage", "error-paths-tested"] {
        assert_eq!(ask(row, "ran", ran), found(&["clear"]), "{row}");
    }
}

/// A handler without a name stands in a call, and a named function speaks for itself.
#[test]
fn a_function_without_a_name_is_code_outside_of_functions() {
    let text = "app.get(\"/\", () => {\n  if (app.off) {\n    throw new Error(\"off\");\n  }\n});\n\
                export function f() {\n  throw new Error(\"f\");\n}\n";
    let case = new_file("a.ts", text);
    let row = "error-paths-tested";
    let records = "DA:1,1 DA:2,1 DA:3,0 DA:4,0 DA:5,1 DA:6,1 DA:7,1 DA:8,1 FN:6,f FNDA:1,f";
    let report = report("a.ts", records);
    let said = judge("closure", row, &case, &[("a.info", &report)]);
    assert_eq!(said, (vec!["3-3 -".to_owned()], Vec::new()));
}

/// The function is known, and the new decision in it is not.
#[test]
fn a_decision_that_the_report_does_not_know_is_unknown() {
    let text = "def f(a):\n    if a:\n        a = 1\n    if a > 2:\n        a = 3\n    return a\n";
    let case = new_file("a.py", text);
    let report = report("a.py", "DA:1,1 DA:2,1 DA:3,1 BRDA:2,0,0,1 BRDA:2,0,1,1");
    let (_, open) = judge(
        "part_branch",
        "branch-coverage",
        &case,
        &[("a.info", &report)],
    );
    assert_eq!(open, ["a.py:1 nothing was reported about it"]);
}

/// A function with `count` decisions that ran in full.
fn long(count: u32, last: &str) -> String {
    let ways = (0..count).map(|at| format!("    if a == {at}:\n        return {at}\n"));
    let ways: Vec<String> = ways.collect();
    format!("def f(a):\n{}    return {last}\n", ways.concat())
}

fn crap(name: &str, case: &Case, report: &str) -> Outcome {
    let fixture = Fixture::new(&format!("coverage_unit_crap_{name}"));
    case.write(fixture.root()).unwrap();
    let evidence = evidence(&fixture, "crap", &[("a.info", report)]);
    outcome("crap", case, &evidence)
}

/// No report tells what the score was before, so only a new function got worse for sure.
#[test]
fn a_score_that_can_be_old_is_not_called_worse() {
    let lines: Vec<String> = (1..=68).map(|at| format!("DA:{at},1")).collect();
    let report = report("a.py", &lines.join(" "));
    let mut case = new_file("a.py", &long(33, "a + 1"));
    let base = |outcome: Outcome| {
        let Outcome::Found { rows, .. } = outcome else {
            panic!("{outcome:?}");
        };
        rows[0].0.sides.bases.clone()
    };
    assert_eq!(base(crap("new", &case, &report)), [BaseValue::Absent]);
    case.base = Some(BTreeMap::from([("a.py".to_owned(), long(33, "a"))]));
    let before = [BaseValue::Unknown(Reason::NoBaseReport)];
    assert_eq!(base(crap("old", &case, &report)), before);
}

#[test]
fn a_change_beside_all_functions_leaves_their_scores() {
    let mut case = new_file("a.py", "LIMIT = 2\n\n\ndef f():\n    return 1\n");
    let old = "LIMIT = 1\n\n\ndef f():\n    return 1\n";
    case.base = Some(BTreeMap::from([("a.py".to_owned(), old.to_owned())]));
    let report = report("a.py", "DA:1,1 DA:4,1 DA:5,1");
    let outcome = crap("beside", &case, &report);
    assert!(
        matches!(outcome, Outcome::Unchanged { others: 1, .. }),
        "{outcome:?}"
    );
}
