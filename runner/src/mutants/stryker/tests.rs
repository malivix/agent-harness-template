//! A script stands in for Stryker. It shows what we ask and how we read an answer in the form of
//! `mutation-testing-elements`. It does not show that Stryker takes the settings.

use std::time::{Duration, Instant};

use super::super::{Ask, Clock, MutantReport, ReportScope, run as run_all};
use super::why;
use crate::engine::{Limits, sources};
use crate::fixture::Fixture;

const REPORT: &str = r#"{"schemaVersion":"1.0","thresholds":{"high":80,"low":60},"files":{"src/a.ts":{"language":"typescript","source":"","mutants":[
{"id":"1","mutatorName":"BlockStatement","replacement":"{}","location":{"start":{"line":1,"column":44},"end":{"line":3,"column":2}},"status":"Killed","killedBy":["7"],"coveredBy":["7"]},
{"id":"2","mutatorName":"EqualityOperator","replacement":"size > 10","location":{"start":{"line":2,"column":10},"end":{"line":2,"column":20}},"status":"Survived","coveredBy":["7"]},
{"id":"3","mutatorName":"EqualityOperator","replacement":"size < 10","location":{"start":{"line":2,"column":10},"end":{"line":2,"column":20}},"status":"Killed","killedBy":["7"],"coveredBy":["7"]},
{"id":"4","mutatorName":"EqualityOperator","replacement":"age <= 7","location":{"start":{"line":5,"column":10},"end":{"line":5,"column":17}},"status":"Killed","killedBy":["8"],"coveredBy":["8"]}
]}},"testFiles":{"src/a.test.ts":{"tests":[{"id":"7","name":"is large"},{"id":"8","name":"is young"}]}}}"#;

fn project(name: &str) -> Fixture {
    let fixture = Fixture::outside_home(name);
    fixture.git_init();
    fixture.write("package.json", "{}");
    fixture.write(".gitignore", "node_modules\n");
    fixture.write("src/a.ts", "");
    fixture.commit("feat: start");
    fixture.write(
        "src/a.ts",
        "export function isLarge(size: number): boolean {\n  return size >= 10;\n}\n\
         export function isYoung(age: number): boolean {\n  return age < 7;\n}\n",
    );
    fixture
}

fn tried(fixture: &Fixture, name: &str) -> Result<MutantReport, super::Refusal> {
    let set = sources(fixture.root(), Some("main"), &Limits::gate()).unwrap();
    let rooms = Fixture::outside_home(&format!("{name}_rooms"));
    run_all(&Ask {
        sources: &set,
        scope: ReportScope::Change,
        clock: Clock::new(Instant::now(), Some(Duration::from_secs(60))),
        rooms: Some(rooms.root()),
    })
}

#[test]
fn without_stryker_nothing_is_claimed() {
    let fixture = project("mutants_no_stryker");
    let refusal = tried(&fixture, "mutants_no_stryker").unwrap_err();
    let is_known = ["Stryker is not installed", "sandbox"];
    assert!(
        is_known.iter().any(|word| refusal.why.contains(word)),
        "{refusal:?}"
    );
}

#[test]
fn a_report_of_stryker_answers_for_the_same_changes() {
    let fixture = project("mutants_stryker");
    fixture.write(
        "node_modules/@stryker-mutator/vitest-runner/package.json",
        "{}",
    );
    // Vite writes into `node_modules` when the project has a configuration. The script answers only when
    // it was asked for the line, and leaves what it was asked beside the answer.
    let script = format!(
        "#!/bin/sh\nmkdir node_modules/.vite-temp || exit 5\ngrep -q 'src/a.ts:2-2' \"$2\" || exit 3\ngrep -q '\"testRunner\":\"vitest\"' \"$2\" || exit 4\n\
         cat >\"$(dirname \"$2\")/stryker.json\" <<'END'\n{REPORT}\nEND\n"
    );
    fixture.write("node_modules/.bin/stryker", &script);
    let path = fixture.root().join("node_modules/.bin/stryker");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(path, mode).unwrap();
    let report = match tried(&fixture, "mutants_stryker") {
        Ok(report) => report,
        Err(refusal) => {
            assert!(refusal.why.contains("sandbox"), "{refusal:?}");
            return;
        }
    };
    let line = |own: &super::super::Mutant| {
        format!(
            "{} {}: {:?} {}",
            own.line,
            own.function,
            own.state,
            own.reached_by.join(" ")
        )
    };
    let said: Vec<String> = report.mutants.iter().map(line).collect();
    assert_eq!(
        said,
        [
            "1 isLarge: Noticed src/a.test.ts: is large",
            "2 isLarge: Survived src/a.test.ts: is large",
            "4 isYoung: NotTried ",
            "5 isYoung: Noticed src/a.test.ts: is young",
        ]
    );
}

#[test]
fn the_reason_of_a_failed_run_is_what_stopped_it() {
    let color = |line: &str| format!("\u{1b}[91m17:10:59 (7) ERROR {line}");
    let end = "Error: stop\n    at run (file:///a.js:65:27)\n\nNode.js v26.15.1\n";
    let tests = color("DryRunExecutor\u{1b}[39m One or more tests failed in the initial test run:");
    let text = format!("{tests}\n\ta > b\n\t\tnot awaited\n\n\tc\n\t\tno\n{end}");
    assert_eq!(why(&text), "these tests fail without a change: a > b, c");
    let other = color("Stryker\u{1b}[39m No tests were found");
    assert_eq!(
        why(&format!("{other}\n{end}")),
        "Stryker wrote no report: No tests were found"
    );
    assert_eq!(
        why("sh: node: not found\n"),
        "Stryker wrote no report: sh: node: not found"
    );
    assert_eq!(why(""), "Stryker wrote no report: it says nothing");
}
