//! Exercise the scheduled command with a pinned local Lychee substitute.

use super::*;
use std::os::unix::fs::PermissionsExt;

const DATA: &str = r#"{"total":3,"errors":2,"timeouts":1,
"error_map":{"README.md":[{"url":"file:///private","span":{"line":3,"column":1},"status":{"code":404}},
{"url":"file:///private","span":{"line":1,"column":1},"status":{"code":404}}]},
"timeout_map":{"README.md":[{"span":{"line":2,"column":1}}]}}"#;

fn check(name: &str, data: &str, flags: &[&str]) -> String {
    let report = verify(name, data, flags);
    assert_eq!(report.code, ExitCode::Failed, "{:?}", report.lines());
    let text = report.lines().join("\n");
    assert!(
        text.starts_with("error[links-online]: `lychee` ended with exit code 2"),
        "{text}"
    );
    text
}

const QUALITY: &str = include_str!("../../../../../harness/quality.toml");

fn verify(name: &str, data: &str, flags: &[&str]) -> crate::commands::Report {
    verify_with(name, data, flags, QUALITY)
}

fn verify_with(name: &str, data: &str, flags: &[&str], quality: &str) -> crate::commands::Report {
    let gates = r#"version = 1
[repo]
default_branch = "main"
[[scheduled]]
id = "links-online"
program = "lychee"
tool = "lychee"
args = ["--no-progress", "--accept", "100..=103,200..=299,403,429", "**/*.md"]
timeout_s = 30
parser = "exit-code"
measure = "QM-82"
"#;
    let fixture = crate_repository(name, gates);
    fixture.write("README.md", "[a](x)\n[b](y)\n[a](x)\n");
    fixture.write("harness/quality.toml", quality);
    fixture.write(
        "harness/tools.toml",
        "[tool.lychee]\nversion = \"0.24.2\"\nsource = \"https://example.test/lychee\"\n",
    );
    fixture.write("fixture.json", data);
    fixture.commit("pin lychee");
    fixture.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    fixture.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);
    let fake = crate::config::tools::binary_path(fixture.root(), "lychee");
    std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
    let script = r#"#!/bin/sh
if [ "$1" = --version ]; then echo 'lychee 0.24.2'; exit 0; fi
echo '::notice::private stderr' >&2
if [ "$1" = --format=json ]; then
  shift
  [ "$*" = '--no-progress --accept 100..=103,200..=299,403,429 **/*.md' ] || exit 9
  cat fixture.json
else
  echo 'private plain output'
fi
exit 2
"#;
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let pin = crate::commands::tools_install::record_path(fixture.root(), "lychee");
    std::fs::create_dir_all(pin.parent().unwrap()).unwrap();
    std::fs::write(pin, crate::hash::sha256_file(&fake).unwrap()).unwrap();
    let mut environment = vars(&[("GITHUB_EVENT_NAME", "schedule")]);
    environment.push(("PATH".into(), std::env::var_os("PATH").unwrap_or_default()));
    let options = parse_options(&args(flags)).unwrap();
    run_in(fixture.root(), &options, &environment, Instant::now())
        .unwrap()
        .report()
}

fn assert_redacted(text: &str) {
    for marker in [
        "file:///private",
        "private stderr",
        "private plain output",
        "::notice::",
    ] {
        assert!(!text.contains(marker), "{text}");
    }
}

const CI: &[&str] = &["scheduled", "--ci", "--step", "links-online"];

#[test]
fn scheduled_locations_print_each_position_and_no_private_text() {
    let text = check("private_scheduled_locations", DATA, CI);
    let rows: Vec<&str> = text.lines().collect();
    assert_eq!(
        rows[0],
        "error[links-online]: `lychee` ended with exit code 2: 1 timeout, 2 errors"
    );
    assert_eq!(
        rows[1..4],
        [
            "  | README.md:1:1",
            "  | README.md:3:1",
            "  | README.md:2:1 (timeout)"
        ]
    );
    assert!(rows[4].starts_with("  = note: full log: ") && rows[4].ends_with("links-online.log"));
    assert_redacted(&text);
    let local = check(
        "local_locations",
        DATA,
        &["scheduled", "--step", "links-online"],
    );
    assert!(local.contains("private plain output"), "{local}");
}

#[test]
fn scheduled_locations_reject_incomplete_reports() {
    for (index, data) in [
        DATA.replace("\"errors\":2", "\"errors\":1"),
        DATA.replace("\"total\":3", "\"total\":2"),
        DATA.replace("\"line\":3", "\"line\":0"),
        DATA.replace("\"column\":1", "\"missing\":1"),
        DATA[..40].to_owned(),
    ]
    .iter()
    .enumerate()
    {
        let text = check(&format!("private_scheduled_bad_{index}"), data, CI);
        assert!(
            text.contains("the places of the links are not known"),
            "{text}"
        );
        assert!(!text.contains("README.md:"), "{text}");
        assert_redacted(&text);
    }
}

/// A project can make the step a gate. Its row then comes from the one line that the parser reads.
#[test]
fn scheduled_locations_stay_in_the_row_of_a_gate() {
    let row = QUALITY.find("step = \"links-online\"").unwrap();
    let start = QUALITY[..row].rfind("[[row]]").unwrap();
    let gate = QUALITY[start..].replacen("stage = \"report\"", "stage = \"gate\"", 1);
    let quality = format!("{}{gate}", &QUALITY[..start]);
    let report = verify_with("scheduled_gate", DATA, CI, &quality);
    assert_eq!(report.code, ExitCode::Failed, "{:?}", report.lines());
    let text = report.lines().join("\n");
    assert!(
        text.contains("1 timeout, 2 errors; README.md:1:1; README.md:3:1; README.md:2:1 (timeout)"),
        "{text}"
    );
    assert_redacted(&text);
}

/// A long list keeps the counts and names the log, which the workflow uploads.
#[test]
fn scheduled_locations_count_what_they_leave_out() {
    let entries: Vec<String> = (1..=307)
        .map(|line| format!(r#"{{"span":{{"line":{line},"column":1}}}}"#))
        .collect();
    let data = format!(
        r#"{{"total":307,"errors":307,"timeouts":0,"error_map":{{"README.md":[{}]}},"timeout_map":{{}}}}"#,
        entries.join(",")
    );
    let text = check("scheduled_large", &data, CI);
    assert!(text.contains("0 timeouts, 307 errors"), "{text}");
    assert_eq!(text.matches("README.md:").count(), 20, "{text}");
    assert!(
        text.contains(
            "  | README.md:20:1\n  | ... 287 more; the log holds them\n  = note: full log: "
        ),
        "{text}"
    );
}

/// GitHub runs a console line that starts with `::` or holds `##[` as a command.
#[test]
fn scheduled_locations_print_no_workflow_command() {
    let name = r"::warning::a\n::notice::##[error]b.md";
    let text = check("scheduled_names", &DATA.replace("README.md", name), CI);
    assert!(text.contains("b.md:3:1"), "{text}");
    assert!(!text.contains("##["), "{text}");
    assert!(
        text.lines().all(|line| !line.trim().starts_with("::")),
        "{text}"
    );
}

const TIMEOUTS: &str = r#"{"total":3,"errors":0,"timeouts":2,"error_map":{},
"timeout_map":{"README.md":[{"url":"file:///private","span":{"line":2,"column":1}},
{"url":"file:///private","span":{"line":1,"column":1}}]}}"#;

/// A timeout does not show a dead link. The run passes and the row keeps the positions.
#[test]
fn scheduled_timeouts_without_an_error_report_and_pass() {
    let report = verify("scheduled_timeouts_only", TIMEOUTS, CI);
    let text = report.lines().join("\n");
    assert_eq!(report.code, ExitCode::Success, "{text}");
    assert!(
        text.starts_with("warning[links-online]: ") && text.contains(": 2 timeouts, 0 errors\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "  | README.md:1:1 (timeout)\n  | README.md:2:1 (timeout)\n  = note: full log: "
        ),
        "{text}"
    );
    assert!(!text.contains("error["), "{text}");
    assert_redacted(&text);
}

/// The control cases: one error, an invalid report, or a local run still fails.
#[test]
fn scheduled_timeouts_still_fail_with_an_error_or_an_unproven_report() {
    let with_error = TIMEOUTS.replace("\"errors\":0", "\"errors\":1").replace(
        "\"error_map\":{}",
        r#""error_map":{"README.md":[{"span":{"line":3,"column":1}}]}"#,
    );
    let both = check("scheduled_timeouts_and_error", &with_error, CI);
    assert!(
        both.contains(
            "  | README.md:3:1\n  | README.md:1:1 (timeout)\n  | README.md:2:1 (timeout)"
        ),
        "{both}"
    );
    let miscounted = TIMEOUTS.replace("\"timeouts\":2", "\"timeouts\":3");
    let unproven = check("scheduled_timeouts_miscounted", &miscounted, CI);
    assert!(
        unproven.contains("the places of the links are not known"),
        "{unproven}"
    );
    let hidden = TIMEOUTS.replace(
        "\"error_map\":{}",
        r#""error_map":{"README.md":[{"span":{"line":3,"column":1}}]}"#,
    );
    let unlisted = check("scheduled_timeouts_hidden_error", &hidden, CI);
    assert!(
        unlisted.contains("the places of the links are not known"),
        "{unlisted}"
    );
    check(
        "local_timeouts_only",
        TIMEOUTS,
        &["scheduled", "--step", "links-online"],
    );
}
