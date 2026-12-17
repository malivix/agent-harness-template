//! Exercise the scheduled command with a pinned local Lychee substitute.

use super::*;
use std::os::unix::fs::PermissionsExt;

const DATA: &str = r#"{"total":3,"errors":2,"timeouts":1,
"error_map":{"README.md":[{"url":"file:///private","span":{"line":3,"column":1},"status":{"code":404}},
{"url":"file:///private","span":{"line":1,"column":1},"status":{"code":404}}]},
"timeout_map":{"README.md":[{"span":{"line":2,"column":1}}]}}"#;

fn check(name: &str, data: &str, flags: &[&str]) -> (String, String) {
    let (head, report) = verify(name, data, flags);
    assert_eq!(report.code, ExitCode::Failed, "{:?}", report.lines);
    let text = report.lines.join("\n");
    assert!(text.contains("links-online: exited with 2"), "{text}");
    (head, text)
}

fn verify(name: &str, data: &str, flags: &[&str]) -> (String, crate::commands::Report) {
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
    fixture.write(
        "harness/quality.toml",
        include_str!("../../../../../harness/quality.toml"),
    );
    fixture.write(
        "harness/tools.toml",
        "[tool.lychee]\nversion = \"0.24.2\"\nsource = \"https://example.test/lychee\"\n",
    );
    fixture.write("fixture.json", data);
    let head = fixture.commit("pin lychee");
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
    let report = run_in(fixture.root(), &options, &environment, Instant::now()).unwrap();
    (head, report)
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
fn scheduled_locations_keep_repeated_errors_and_timeouts() {
    let (head, text) = check("private_scheduled_locations", DATA, CI);
    assert!(
        text.contains(&format!(
            "Link locations v1 {head} {} E4:1.1,3.1 T4:2.1",
            crate::sha256::hex(DATA.as_bytes())
        )),
        "{text}"
    );
    assert_redacted(&text);
    let (_, local) = check(
        "local_locations",
        DATA,
        &["scheduled", "--step", "links-online"],
    );
    assert!(local.contains("private plain output"), "{local}");
}

#[test]
fn scheduled_locations_reject_incomplete_or_untracked_reports() {
    for (index, data) in [
        DATA.replace("\"errors\":2", "\"errors\":1"),
        DATA.replace("README.md", "missing.md"),
        DATA.replace("\"line\":3", "\"line\":0"),
        DATA.replace("\"column\":1", "\"missing\":1"),
        DATA[..40].to_owned(),
    ]
    .iter()
    .enumerate()
    {
        let (_, text) = check(&format!("private_scheduled_bad_{index}"), data, CI);
        assert!(text.contains("Link locations unavailable"), "{text}");
        assert!(!text.contains("Link locations v1"), "{text}");
        assert_redacted(&text);
    }
}

#[test]
fn scheduled_locations_never_print_a_partial_list() {
    let repeated = vec![r#"{"span":{"line":1,"column":1}}"#; 1200].join(",");
    let data = format!(
        r#"{{"total":1200,"errors":1200,"timeouts":0,"error_map":{{"README.md":[{repeated}]}},"timeout_map":{{}}}}"#
    );
    let (_, text) = check("scheduled_large", &data, CI);
    assert!(
        text.contains("Link locations unavailable") && !text.contains("E4:"),
        "{text}"
    );
}

#[test]
fn scheduled_locations_survive_a_one_line_failure_budget() {
    let (_, text) = check("scheduled_budget", DATA, CI);
    assert!(
        text.lines().next().unwrap().contains("Link locations v1"),
        "{text}"
    );
    assert!(!text.contains("parser found no diagnostic"), "{text}");
}

#[test]
fn scheduled_locations_compact_only_when_plain_text_overflows() {
    // Each run of three has a repeated line and a repeated position.
    let mut entries = Vec::new();
    for index in (0..250).rev() {
        for column in [7, 7, 2] {
            entries.push(format!(
                r#"{{"span":{{"line":{},"column":{column}}}}}"#,
                index * 10 + 1
            ));
        }
    }
    let data = format!(
        r#"{{"total":751,"errors":750,"timeouts":1,"error_map":{{"README.md":[{}]}},"timeout_map":{{"README.md":[{{"span":{{"line":3,"column":7}}}}]}}}}"#,
        entries.join(",")
    );
    let (head, text) = check("compact_links", &data, CI);
    let payload = format!(
        "Link locations v2 {head} {} E4:1.2,0.7,0{} T4:3.7",
        crate::sha256::hex(data.as_bytes()),
        ",10.2,0.7,0".repeat(249)
    );
    let expected = format!("{payload} {}", crate::sha256::hex(payload.as_bytes()));
    assert!(text.lines().next().unwrap().ends_with(&expected), "{text}");
    assert_redacted(&text);
}

#[test]
fn scheduled_locations_name_the_local_decoder() {
    let (_, text) = check("link_decode_hint", DATA, CI);
    assert!(text.contains("link-locations < report.txt"), "{text}");
}

const TIMEOUTS: &str = r#"{"total":3,"errors":0,"timeouts":2,"error_map":{},
"timeout_map":{"README.md":[{"url":"file:///private","span":{"line":2,"column":1}},
{"url":"file:///private","span":{"line":1,"column":1}}]}}"#;

/// A timeout does not show a dead link. The run passes and the row keeps the positions.
#[test]
fn scheduled_timeouts_without_an_error_report_and_pass() {
    let (head, report) = verify("scheduled_timeouts_only", TIMEOUTS, CI);
    let text = report.lines.join("\n");
    assert_eq!(report.code, ExitCode::Success, "{text}");
    let row = format!(
        "REPORT    links-online: 2 timeouts, 0 errors. Link locations v1 {head} {} T4:1.1,2.1",
        crate::sha256::hex(TIMEOUTS.as_bytes())
    );
    assert!(text.contains(&row), "{text}");
    assert!(!text.contains("FAIL"), "{text}");
    assert_redacted(&text);
}

/// The control cases: one error, an invalid report, or a local run still fails.
#[test]
fn scheduled_timeouts_still_fail_with_an_error_or_an_unproven_report() {
    let with_error = TIMEOUTS.replace("\"errors\":0", "\"errors\":1").replace(
        "\"error_map\":{}",
        r#""error_map":{"README.md":[{"span":{"line":3,"column":1}}]}"#,
    );
    let (_, both) = check("scheduled_timeouts_and_error", &with_error, CI);
    assert!(both.contains("E4:3.1 T4:1.1,2.1"), "{both}");
    let miscounted = TIMEOUTS.replace("\"timeouts\":2", "\"timeouts\":3");
    let (_, unproven) = check("scheduled_timeouts_miscounted", &miscounted, CI);
    assert!(
        unproven.contains("Link locations unavailable"),
        "{unproven}"
    );
    let hidden = TIMEOUTS.replace(
        "\"error_map\":{}",
        r#""error_map":{"README.md":[{"span":{"line":3,"column":1}}]}"#,
    );
    let (_, unlisted) = check("scheduled_timeouts_hidden_error", &hidden, CI);
    assert!(
        unlisted.contains("Link locations unavailable"),
        "{unlisted}"
    );
    check(
        "local_timeouts_only",
        TIMEOUTS,
        &["scheduled", "--step", "links-online"],
    );
}
