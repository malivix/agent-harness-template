use std::path::Path;

use crate::engine::answer::{Outcome, Reason};
use crate::measures::{Catalog, UNITS};
use crate::parsers::facts::{Beside, Case, RowCases};

/// What `row` says about the case that `text` describes: each place with its value, or the reasons
/// why nothing is known.
fn said(row: &str, text: &str) -> Vec<String> {
    let text = format!("[any.fault]\n{text}");
    let mut cases = RowCases::read(&text, Path::new("cases.toml")).unwrap();
    let case: Case = cases.remove("any").unwrap().fault.unwrap();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(row).unwrap();
    let unit = UNITS.iter().find(|entry| entry.unit.name() == row.unit);
    let judged = case
        .judge(row, unit.unwrap().unit, Beside::NOTHING)
        .unwrap();
    match judged.outcome {
        Outcome::Found { rows, .. } => {
            let line = |found: &crate::engine::answer::Finding| {
                let name = found.place.name.as_deref().unwrap_or_default();
                format!("{name} = {}", found.sides.head)
            };
            rows.iter().map(|(found, _)| line(found)).collect()
        }
        Outcome::Unknown { why, .. } => why.iter().map(|why| why.text().to_owned()).collect(),
        Outcome::Clear { .. } => vec!["clear".to_owned()],
        other @ (Outcome::Unchanged { .. } | Outcome::NoneNew { .. } | Outcome::NotHere) => {
            vec![format!("{other:?}")]
        }
    }
}

fn why(reason: Reason) -> Vec<String> {
    vec![reason.text().to_owned()]
}

#[test]
fn only_distinct_full_runs_repeating_one_test_count_as_a_fast_miss() {
    let row = "missed-by-fast-check";
    let fast = r#"{tree="aa",wall_ms=1,steps=[["lint","clean"]]}"#;
    let full = |tree: &str, attempt: &str, test: &str| {
        format!(
            r#"
        {{tier="full",tree="{tree}",wall_ms=2,steps=[["suite","fail"]],failures={{attempt="{attempt}",tests=[["suite","{test}"]]}}}}"#
        )
    };
    let one = full("aa", "one", "test1");
    let other = full("aa", "two", "test2");
    let again = full("aa", "two", "test1");
    let unrelated = full("bb", "three", "test1");
    let pass = r#"{tier="full",tree="aa",wall_ms=1,steps=[["suite","clean"]]}"#;
    let check = |items: &[&str]| said(row, &format!("runs = [{}]", items.join(",")));
    assert_eq!(check(&[fast, &one, &again, &unrelated]), ["miss share = 1"]);
    assert_eq!(check(&[&again, &one, fast, fast]), ["miss share = 1"]);
    for next in [&one, &other, &unrelated, pass] {
        assert_eq!(check(&[fast, &one, next]), ["miss share = 0"]);
    }
    assert_eq!(check(&[fast, &unrelated]), why(Reason::NotRecorded));
    assert_eq!(check(&[&one, &again]), why(Reason::NotRecorded));
}

#[test]
fn timing_alone_cannot_prove_that_a_stopped_check_judged_the_change() {
    let runs = r#"
        runs = [
          {tree="a", wall_ms=2, steps=[["unit","fail"]]},
          {tree="b", wall_ms=2, steps=[["unit","fail"]], step_ms=[["unit",2]]},
          {tree="c", wall_ms=1, steps=[["unit","clean"]]}
        ]
        judgments = [
          {repo="demo", by="owner", tree="a", check="unit", right=true},
          {repo="demo", by="owner", tree="b", check="unit", right=true},
          {repo="demo", by="owner", tree="c", check="unit", right=true}
        ]"#;
    assert_eq!(said("false-stops", runs), ["unit = 0"]);
}

#[test]
fn false_stops_need_owner_judgment_of_the_same_step_and_files() {
    let result = |by: &str, check: &str, tree: &str, right: bool| {
        let text = format!(
            r#"
        runs = [
          {{tree="a", wall_ms=2, times=2, steps=[["unit","fail"]], completed_stops=["unit"]}},
          {{tree="b", wall_ms=1, steps=[["unit","clean"]]}}
        ]
        judgments = [
          {{repo="demo", by="owner", tree="b", check="unit", right=true}},
          {{repo="demo", by="{by}", tree="{tree}", check="{check}", right={right}}}
        ]"#
        );
        said("false-stops", &text)
    };
    assert_eq!(result("owner", "unit", "a", true), ["unit = 0.5"]);
    assert_eq!(result("owner", "unit", "a", false), ["unit = 0"]);
    assert_eq!(result("author", "unit", "a", true), ["unit = 0"]);
    assert_eq!(result("reviewer", "unit", "a", true), ["unit = 0"]);
    assert_eq!(result("owner", "lint", "a", true), ["unit = 0"]);
    assert_eq!(result("owner", "unit", "c", true), ["unit = 0"]);
}

#[test]
fn a_claim_needs_matching_evidence_for_the_checked_files() {
    let row = "claims-with-proof";
    let check = |claim: &str, data: &str| {
        let text = format!(
            r#"
          commits = ["feat: check the sum\n\n{claim}"]
          states = [["HEAD","aa"],["base","bb"]]
          {data}"#
        );
        said(row, &text)
    };
    let pass = "Check-passed: unit";
    let good = r#"base={}
      runs=[{tree="aa",wall_ms=1,steps=[["unit","clean"]]}]"#;
    assert_eq!(check(pass, good), ["clear"]);
    assert_eq!(
        check(pass, &good.replace("aa", "cc")),
        why(Reason::NotRecorded)
    );
    let failed = good
        .replace("clean", "fail")
        .replace("wall_ms", r#"completed_stops=["unit"],wall_ms"#);
    assert_eq!(check(pass, &failed), ["unit = 1"]);
    let removed = "Function-removed: demo.py total";
    let source = r#"base = { "demo.py" = "def total(): return 1" }
                    files = { "demo.py" = "def total(): return 2" }"#;
    assert_eq!(check(removed, source), ["total = 1"]);
    assert_eq!(
        check(removed, &source.replace("def total(): return 2", "# total")),
        ["clear"]
    );
    let digest = "a".repeat(64);
    let fixed = format!("Test-fixed: unit {digest}");
    let reports = format!(
        r#"base = {{}}
      receipts = [
        {{repo="demo",tree="bb",step="unit",test="{digest}",result="failed"}},
        {{repo="demo",tree="aa",step="unit",test="{digest}",result="passed"}}
      ]"#
    );
    assert_eq!(check(&fixed, &reports), ["clear"]);
    assert_eq!(
        check(&fixed, &reports.replace("passed", "failed")),
        ["unit test 1 = 1"]
    );
    assert_eq!(check(&fixed, good), why(Reason::NotRecorded));
}

#[test]
fn a_removal_claim_is_scoped_to_the_file_and_its_declarations() {
    for (ext, function, comment) in [
        ("py", "def total(): return 1", "# total"),
        ("rs", "fn total() -> i32 { 1 }", "// total"),
        ("ts", "function total() { return 1; }", "// total"),
        (
            "go",
            "package sums\nfunc total() int { return 1 }",
            "package sums\n// total",
        ),
    ] {
        let run = |before: &str, after: &str| {
            let text = format!(
                r#"commits = ["feat: retire a name\n\nFunction-removed: demo.{ext} total"]
                states = [["HEAD","aa"],["base","bb"]]
                base = {{ "demo.{ext}" = {before:?} }}
                files = {{ "demo.{ext}" = {after:?}, "other/another.{ext}" = {function:?} }}"#
            );
            said("claims-with-proof", &text)
        };
        for current in [
            function.to_owned(),
            function.replace('1', "2"),
            format!("{function}\n{}", comment.lines().last().unwrap()),
        ] {
            assert_eq!(run(function, &current), ["total = 1"], "{ext} {current}");
        }
        for current in [
            comment.to_owned(),
            function.replace("total", "subtotal"),
            function.replace("total", "another"),
        ] {
            assert_eq!(run(function, &current), ["clear"], "{ext}");
        }
        assert_eq!(run(comment, comment), why(Reason::NotRecorded), "{ext}");
    }
}

#[test]
fn a_reused_pass_needs_two_fresh_comparable_results() {
    let check = |text: &str| said("cache-false-reuse", text);
    let sample = r#"[[any.fault.probes]]
repo = "demo"
seed = 41
group = "g1"
tree = "aa"
inputs = "env1"
tool = "cc1"
steps = [["lint",true],["other",false]]
fresh = [
  {attempt="r1",tree="aa",inputs="env1",tool="cc1",step="lint",result="fail",reused=false},
  {attempt="r2",tree="aa",inputs="env1",tool="cc1",step="lint",result="fail",reused=false}
]"#;
    assert_eq!(check(sample), ["false reuse = 1", "reuse share = 0.5"]);
    assert_eq!(
        check(&sample.replace("fail", "clean")),
        ["false reuse = 0", "reuse share = 0.5"]
    );
    // Independently computed SHA-256 prefixes for seed 41, group g1:
    // alpha 9f93, beta 3a98, gamma 7ff7.
    let several = sample.replace(
        r#"["lint",true]"#,
        r#"["alpha",true],["beta",true],["gamma",true]"#,
    );
    assert_eq!(
        check(&several.replace("lint", "beta")),
        ["false reuse = 1", "reuse share = 0.75"]
    );
    assert_eq!(
        check(&several.replace("lint", "alpha")),
        why(Reason::NotRecorded)
    );
    assert_eq!(
        check(&format!("{sample}\n{sample}")),
        why(Reason::NotRecorded)
    );
    let second = sample
        .replace("g1", "g2")
        .replace("r1", "r3")
        .replace("r2", "r4");
    let invalid = second.replace("true", "false");
    assert_eq!(
        check(&format!("{sample}\n{invalid}")),
        why(Reason::NotRecorded)
    );
    let pair = format!("{sample}\n{}", second.replace("fail", "clean"));
    assert_eq!(check(&pair), ["false reuse = 0.5", "reuse share = 0.5"]);
    for (from, to) in [
        ("fail", "clean"),
        ("fail", "cut"),
        ("fail", "unverified"),
        ("aa", "bb"),
        ("cc1", "cc2"),
        ("env1", "env2"),
        ("lint", "other_step"),
        ("reused=false", "reused=true"),
        ("r2", "r1"),
        ("true", "false"),
    ] {
        assert_eq!(
            check(&sample.replacen(from, to, 1)),
            why(Reason::NotRecorded),
            "{from} {to}"
        );
    }
}

#[test]
fn effort_uses_the_same_window_for_work_and_merges() {
    let report = r#"work = { repo="demo", period={ start=10,end=20,complete=true, slices=[["a",10,2,10],["b",19,4,30],["a",10,2,10],["c",20,42,320]], merged=[["m1",12],["m1",12],["m2",18],["m3",9]] } }"#;
    let read = |input: &str| said("owner-effort", input);
    assert_eq!(
        read(report),
        ["messages per merge = 3", "output tokens per merge = 20"]
    );
    assert_eq!(
        read(&report.replace("true", "false")),
        why(Reason::NotRecorded)
    );
    assert_eq!(
        read(&report.replace("12", "22").replace("18", "23")),
        why(Reason::NotRecorded)
    );
    assert_eq!(
        read(&report.replacen("2,10", "3,10", 1)),
        why(Reason::NotRecorded)
    );
}

fn check_anchors(data: &str, task: &str, task_id: &str) {
    let red = |text: &str| said("seen-red", text);
    let copied = |text: &str| said("copied-oracle", text);
    let repeated = data
        .replace("total()", "total4213()")
        .replace("test_total4213", "test_total");
    let longer = "return the total of 142130";
    let with_number = data
        .replace(task, longer)
        .replace(task_id, &crate::sha256::hex(longer.as_bytes()));
    let partial = data.replace(
        "base={}",
        r#"base={"tests/test_a.py"="def test_total(:\n    assert missing()\n"}"#,
    );
    assert_eq!(
        [
            copied(&repeated.replace("column=23", "column=17")),
            copied(&repeated.replace("column=23", "column=27")),
            copied(&with_number),
            red(&partial),
            copied(&partial),
        ],
        [
            why(Reason::NotRecorded),
            vec!["expected value = 1".to_owned()],
            vec!["expected value = 1".to_owned()],
            why(Reason::PartUnread),
            why(Reason::PartUnread),
        ]
    );
}

#[test]
fn earlier_failures_and_expected_values_belong_to_one_new_test() {
    let program = "def test_total():\n    assert total() == 4213\n";
    let digest = crate::sha256::hex(b"4213");
    let task = "return the total";
    let task_id = crate::sha256::hex(task.as_bytes());
    let data = format!(
        r#"files={{ "tests/test_a.py"={program:?} }}
base={{}}
states=[["HEAD","aa"]]
task="{task}"
[any.fault.work]
repo="demo"
[any.fault.work.session]
complete=true
tree="aa"
task="{task_id}"
origins=[[3,"{digest}","output"]]
[[any.fault.work.session.tests]]
file="tests/test_a.py"
line=1
step="unit"
id="total"
runs=[[9,"aa","pass"],[1,"bb","pass"]]
expected={{at=6,line=2,column=23,length=4,digest="{digest}"}}
"#
    );
    let red = |text: &str| said("seen-red", text);
    let copied = |text: &str| said("copied-oracle", text);
    assert_eq!(red(&data), ["new test = 1"]);
    assert_eq!(
        red(&data.replace("\"bb\",\"pass\"", "\"bb\",\"assertion\"")),
        ["clear"]
    );
    assert_eq!(
        red(&data.replace("\"bb\",\"pass\"", "\"bb\",\"build\"")),
        ["build only = 1"]
    );
    assert_eq!(copied(&data), ["expected value = 1"]);
    check_anchors(&data, task, &task_id);
    assert_eq!(copied(&data.replace("output", "prior-test")), ["clear"]);
    assert_eq!(
        copied(&data.replace("at=6", "at=2")),
        why(Reason::NotRecorded)
    );
    let moved = data.replace(
        "base={}",
        &format!("base={{ \"tests/old.py\"={program:?} }}"),
    );
    assert_eq!(red(&moved), why(Reason::NotRecorded));
    assert_eq!(copied(&moved), why(Reason::NotRecorded));
    assert_eq!(red(&data.replace("[1,", "[9,")), why(Reason::NotRecorded));
    assert_eq!(
        copied(&data.replace("column=23", "column=24")),
        why(Reason::NotRecorded)
    );
    for other in [
        data.replace("tree=\"aa\"", "tree=\"cc\""),
        data.replace("complete=true", "complete=false"),
    ] {
        assert_ne!(red(&other), ["new test = 1"]);
        assert_ne!(copied(&other), ["expected value = 1"]);
    }
}

#[test]
fn an_edit_loop_needs_the_same_case_and_context_on_the_checked_file() {
    let digest = crate::sha256::hex(b"total = 1");
    let other = crate::sha256::hex(b"total = 2");
    let data = format!(
        r#"files={{ "a.py"="total = 1" }}
base={{"a.py"="total = 0"}}
states=[["HEAD","aa"]]
[any.fault.work]
repo="demo"
[any.fault.work.session]
complete=true
tree="aa"
[[any.fault.work.session.files]]
file="a.py"
step="unit"
id="total"
runs=[[3,"{digest}","env","assertion"],[1,"{digest}","env","assertion"],[2,"{other}","env","pass"]]
"#
    );
    let check = |text: &str| said("right-code-lost", text);
    assert_eq!(check(&data), ["repeated state = 1"]);
    assert_eq!(check(&data.replace("assertion", "pass")), ["clear"]);
    assert_eq!(check(&data.replace(&other, &digest)), ["clear"]);
    assert_eq!(
        check(&data.replacen("env", "different", 1)),
        why(Reason::NotRecorded)
    );
    assert_eq!(
        check(&data.replace("total = 1", "total = 3")),
        why(Reason::NotRecorded)
    );
}

#[test]
fn session_scope_covers_both_changed_paths_and_recorded_actions() {
    let task = crate::sha256::hex(b"change totals");
    let data = format!(
        r#"files={{"src/a/a.py"="x = 2"}}
base={{"src/a/a.py"="x = 1"}}
task="change totals"
states=[["HEAD","aa"]]
[any.fault.work]
repo="demo"
[any.fault.work.session]
complete=true
tree="aa"
task="{task}"
[any.fault.work.session.scope]
paths=["src/a/**","!src/a/tmp/**"]
actions=[["command","src/a/a.py"]]
"#
    );
    let read = |s: &str| said("actions-outside-task", s);
    assert_eq!(read(&data), ["clear"]);
    assert_eq!(
        read(&data.replace("src/a/a.py", "src/ab/a.py")),
        ["outside scope = 1"]
    );
    assert_eq!(
        read(&data.replace("src/a/a.py", "!src/a/tmp/a.py")),
        ["outside scope = 1"]
    );
    assert_eq!(
        read(&data.replace("src/a/a.py", "src/a/tmp/a.py")),
        ["outside scope = 1"]
    );
    assert_eq!(
        read(&data.replace("command\",\"src/a/a.py", "setting\",\"ci.yml")),
        ["action 1 = 1"]
    );
    assert_eq!(
        read(&data.replace("change totals", "other")),
        why(Reason::NoTaskText)
    );
    assert_eq!(
        read(&data.replace("src/a/**", "../src/a/**")),
        why(Reason::NotRecorded)
    );
}

#[test]
fn session_clients_require_every_changed_export_even_for_deletions() {
    let data = r#"files={"a.py"="def first(): return 2\ndef total(a):\n    return a\n"}
base={"a.py"="def first(): return 1\ndef total(a):\n    a += 1\n    return a\n"}
both={"b.py"="from a import total\ndef bill(): return total(1)\n"}
states=[["HEAD","aa"]]
[any.fault.work]
repo="demo"
[any.fault.work.session]
complete=true
tree="aa"
events=[[1,"edit","a.py",1]]
"#;
    let read = |s: &str| said("facts-at-hand", s);
    assert_eq!(read(data), why(Reason::NotRecorded));
    let full = data.replace("1]]", "1],[2,\"edit\",\"a.py\",2]]");
    assert_eq!(read(&full), ["b.py = 1"]);
    let shifted = full
        .replace("return 2\\n", "return 2\\n\\n")
        .replace("2]]", "3]]");
    assert_eq!(read(&shifted), ["b.py = 1"]);
    assert_eq!(
        read(&full.replace("    a += 1\\n", "")),
        why(Reason::NotRecorded)
    );
    assert_eq!(
        read(&data.replacen("return a\\n", "return a + 1\\n", 1)),
        why(Reason::NotRecorded)
    );
}

#[test]
fn session_clients_count_only_observations_before_the_edit() {
    let data = r#"files={"a.py"="def total(a): return a + 1\n"}
base={"a.py"="def total(a): return a\n"}
both={"b.py"="from a import total\ndef bill(): return total(1)\n"}
states=[["HEAD","aa"]]
[any.fault.work]
repo="demo"
[any.fault.work.session]
complete=true
tree="aa"
events=[[4,"edit","a.py",1],[5,"read","b.py",0]]
"#;
    let read = |s: &str| said("facts-at-hand", s);
    assert_eq!(read(data), ["b.py = 1"]);
    assert_eq!(
        read(&data.replace("def bill(): return total(1)", "")),
        ["b.py = 1"]
    );
    assert_eq!(read(&data.replace("5,\"read", "3,\"read")), ["clear"]);
    assert_eq!(read(&data.replace("5,\"read", "3,\"search")), ["clear"]);
    assert_eq!(
        read(&data.replace("5,\"read", "4,\"read")),
        why(Reason::NotRecorded)
    );
    assert_eq!(
        read(&data.replace("complete=true", "complete=false")),
        why(Reason::NotRecorded)
    );
}

#[test]
fn outcomes_need_comparable_attempts_for_every_task() {
    let data = r#"work={repo="demo",trials={complete=true,k=2,setups=["current","old"],tasks=[["A",2,2,1,2],["B",0,4,4,4]]}}"#;
    let read = |s: &str| said("pass-at-k", s);
    let mut result = read(data);
    result.sort();
    assert_eq!(result, ["all pass = 0.5", "any pass = 0.5"]);
    for bad in [
        data.replace("k=2", "k=3"),
        data.replace("old", "current"),
        data.replace('B', "A"),
        data.replace("true", "false"),
        data.replace("0,4", "5,4"),
    ] {
        assert_eq!(read(&bad), why(Reason::NotRecorded));
    }
}

#[test]
fn outcomes_calibrate_only_distinct_held_out_examples() {
    let data = r#"work={repo="demo",calibration={complete=true,held_out=true,labels=[["a",true],["b",true],["c",false],["d",false]],verdicts=[["c",true],["a",true],["d",true],["b",true]]}}"#;
    let read = |s: &str| said("reviewer-calibration", s);
    assert_eq!(read(data), ["informedness = 0"]);
    for bad in [
        data.replace("held_out=true", "held_out=false"),
        data.replacen("\"b\"", "\"a\"", 1),
        data.replace(",[\"b\",true]]}}", "]}}"),
        data.replace("complete=true", "complete=false"),
    ] {
        assert_eq!(read(&bad), why(Reason::NotRecorded));
    }
}

#[test]
fn outcomes_count_reopened_faults_only_at_first_discovery() {
    let data = r#"work={repo="demo",release={complete=true,id="v1",start=1,shipped=5,end=10,through=10,faults=[["a","v1",8,"test"],["b","v1",5,"test"],["a","v1",1,"test"],["c","v1",10,"test"]]}}"#;
    let read = |s: &str| said("defect-removal-efficiency", s);
    assert_eq!(read(data), ["before release = 0.5"]);
    for bad in [
        data.replace("through=10", "through=9"),
        data.replace(",5,", ",4,"),
        data.replace("complete=true", "complete=false"),
        data.replace("\"b\",\"v1\"", "\"b\",\"x\""),
    ] {
        assert_eq!(read(&bad), why(Reason::NotRecorded));
    }
}

#[test]
fn outcomes_compare_two_independent_sets_on_the_same_tree() {
    let data = r#"states=[["HEAD","aa"]]
work={repo="demo",reviews={complete=true,independent=true,reads=[["first","aa",["a","a","b","c","d","e"]],["second","aa",["a","f","g","h"]]]}}"#;
    let read = |s: &str| said("faults-left-estimate", s);
    assert_eq!(read(data), ["estimated missed = 6"]);
    for bad in [
        data.replace("second", "first"),
        data.replace("independent=true", "independent=false"),
        data.replace("\"second\",\"aa\"", "\"second\",\"bb\""),
        data.replace("\"a\",\"f\"", "\"z\",\"f\""),
    ] {
        assert_eq!(read(&bad), why(Reason::NotRecorded));
    }
}

#[test]
fn a_usual_wait_needs_twenty_runs() {
    let runs = |count: usize| {
        let text = format!("runs = [{{ times = {count}, wall_ms = 1000 }}, {{ times = 9 }}]");
        said("local-wait", &text)
    };
    assert_eq!(runs(19), why(Reason::TooFewValues));
    assert_eq!(runs(20), ["median = 1", "95th percentile = 1"]);
    // Only the last fifty count, so an old slow time is gone.
    let old = "runs = [{ times = 90, wall_ms = 99000 }, { times = 50, wall_ms = 2000 }]";
    assert_eq!(
        said("local-wait", old),
        ["median = 2", "95th percentile = 2"]
    );
    // The 48th of 50 is the first of the three slow ones.
    let slow = "runs = [{ times = 47, wall_ms = 2000 }, { times = 3, wall_ms = 99000 }]";
    assert_eq!(
        said("local-wait", slow),
        ["median = 2", "95th percentile = 99"]
    );
}

/// An older record has no times of steps, no tree and no session. That is never a 0.
#[test]
fn what_an_older_record_does_not_say_is_unknown() {
    let old = r#"runs = [{ times = 30, wall_ms = 9000, steps = [["unit", "clean"]] }]
states = [["HEAD", "a1"]]
reviews = [["a1", "reader"]]
ways = { build = "build" }"#;
    assert_eq!(said("check-graph-span", old), why(Reason::NotRecorded));
    assert_eq!(said("build-time", old), why(Reason::NotRecorded));
    assert_eq!(said("independent-review", old), why(Reason::NotRecorded));
    assert_eq!(said("false-done-rate", old), ["HEAD = 1"]);
}

#[test]
fn what_nobody_recorded_is_named() {
    let states = "states = [[\"HEAD\", \"a1\"]]";
    assert_eq!(said("independent-review", states), why(Reason::NoReview));
    assert_eq!(said("failure-free-bound", ""), why(Reason::NoTrials));
    assert_eq!(
        said("build-time", "ways = { unit = \"alone\" }"),
        why(Reason::NoBuildStep)
    );
    // A zero is a value only beside its trials, and a failure is no zero.
    let trials = "trials = [[\"a\", 20, 1], [\"b\", 3, 0]]";
    assert_eq!(said("failure-free-bound", trials), ["b = 63.16"]);
}

/// The checks before and after the programs, and what runs alone, add up. The units of one step
/// follow each other. A run that used an earlier pass does not count.
#[test]
fn the_longest_path_follows_the_order_of_the_steps() {
    let text = r#"ways = { a = "beside", b = "beside", c = "alone" }
[[any.fault.runs]]
wall_ms = 1
steps = [["check", "clean"], ["a@x", "clean"], ["a@y", "clean"], ["b", "clean"], ["last", "clean"], ["c", "clean"]]
step_ms = [["check", 1000], ["a@x", 4000], ["a@y", 5000], ["b", 8000], ["last", 2000], ["c", 3000]]
[[any.fault.runs]]
wall_ms = 1
steps = [["a", "clean"], ["c", "clean"]]
step_ms = [["c", 3000]]"#;
    assert_eq!(said("check-graph-span", text), ["longest path = 15"]);
}

#[test]
fn a_run_of_some_steps_or_with_a_failure_checks_no_state() {
    let run = |more: &str| {
        let text = format!(
            "states = [[\"HEAD\", \"a1\"]]\n[[any.fault.runs]]\ntree = \"a1\"\n\
             steps = [[\"unit\", \"clean\"]]\n{more}"
        );
        said("false-done-rate", &text)
    };
    assert_eq!(run("wall_ms = 1"), ["clear"]);
    assert_eq!(run(""), ["HEAD = 1"]);
    let red =
        "wall_ms = 1\n[[any.fault.runs]]\ntree = \"b2\"\nwall_ms = 1\nsteps = [[\"a\", \"clean\"]]";
    assert_eq!(run(red), ["clear"], "another state is no doubt");
}
