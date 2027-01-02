//! The language-neutral parsers that a `harness/gates.toml` step picks with `parser = "..."`
//! (design D-5). Each finding carries the step's `measure`, so every finding still needs a
//! quality row (HAR-10), and a step that examined nothing is still `UNKNOWN` (HAR-09).
//!
//! - `exit-code`: the run is the one item. A zero exit has no finding. A non-zero exit has one
//!   for each line that the optional `pattern` matches, as `lines` reads it; with none, it is
//!   one finding: the first line that starts with `error`, else the last non-empty line of
//!   stderr, then stdout.
//! - `junit`: the `JUnit` XML file at `report`, when the program of the step wrote it. The
//!   count of `testcase` elements that ran is `examined`. Each case with a failed
//!   attempt is one finding. A missing, old or cut report examined nothing.
//! - `sarif`: the SARIF 2.1 log at `report`, else on stdout. Each result is a finding at its
//!   first physical location. `examined` is the number of artifacts the log lists, else the
//!   number of results, and at least 1 for a valid log with a run. Output that is no SARIF log
//!   examined nothing.
//! - `lines`: each line of stdout and stderr that the `pattern` regex matches is a finding,
//!   placed by its named groups `path` and `line`, with the text of `msg`. The run is the one
//!   item when the program exited; a non-zero exit with no match is one finding, as
//!   `exit-code` gives it.
//! - `test-output`: `exit-code` that also reads how many tests ran ([`super::test_output`]).

use std::path::{Path, PathBuf};

use regex::Regex;

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;
use crate::parsers::test::{attribute, report_root, test_cases};
use crate::parsers::{evidence, new_report, relative, unread_note};
use crate::record::Finding;

/// The fix line of a generic finding.
pub(crate) const FIX: &str = "fix the problem the tool reports; the step log holds its full output";

/// The fix line of a failed test case.
pub(crate) const TEST_FIX: &str = "fix the test or the code; never delete the test";

fn config(context: &ParseContext<'_>, message: &str) -> HarnessError {
    HarnessError::Config {
        path: PathBuf::from("harness/gates.toml"),
        line: None,
        message: format!(
            "{message} (parser `{}`)",
            context.spec.parser.as_deref().unwrap_or_default()
        ),
    }
}

/// The measure of the step, which the loader made sure is set.
fn measure(context: &ParseContext<'_>) -> Result<String, HarnessError> {
    context
        .spec
        .measure
        .clone()
        .ok_or_else(|| config(context, "the step has no `measure`"))
}

pub(super) fn finding(
    qm: &str,
    path: Option<PathBuf>,
    line: Option<u32>,
    message: String,
) -> Finding {
    Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: qm.to_owned(),
        path,
        line,
        value: None,
        limit: None,
        message,
        fix: FIX.to_owned(),
    }
}

/// How the message of a finding starts that only repeats the exit code.
pub(crate) const EXITED: &str = "the program exited with ";

/// The finding of a non-zero exit with no other finding: the first `error` line, else the last
/// non-empty line of stderr, then of stdout. `None` for a zero exit.
fn exit_line_finding(output: &ProgramOutput, qm: &str) -> Option<Finding> {
    let code = output.status?;
    if code == 0 {
        return None;
    }
    let streams = [&output.stderr, &output.stdout].map(|stream| String::from_utf8_lossy(stream));
    let error = streams.iter().find_map(|text| {
        text.lines()
            .map(str::trim)
            .find(|line| line.to_ascii_lowercase().starts_with("error"))
            .map(str::to_owned)
    });
    let last = || {
        streams.iter().find_map(|text| {
            // The last line can be the last one of a private key.
            let last = crate::verify::logs::last_lines(text.trim_end(), 1);
            let last = last.first().map(|line| line.trim().to_owned());
            last.filter(|line| !line.is_empty())
        })
    };
    let text = error.or_else(last).unwrap_or_default();
    if text.is_empty() {
        let message = format!("{EXITED}{code} and printed nothing");
        let mut silent = finding(qm, None, None, message);
        "Review the command and its inputs. For a gate run, cite gate.json."
            .clone_into(&mut silent.fix);
        return Some(silent);
    }
    let message = format!("{EXITED}{code}: {text}");
    Some(finding(qm, None, None, message))
}

/// The `exit-code` parser.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when the step has no `measure`.
pub fn exit_code(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let qm = measure(context)?;
    if let Some((mut parsed, seen)) = evidence::findings(output, context, &qm) {
        if context.spec.pattern.is_some() {
            // Another program of the step can have failed beside the tests.
            let others = matches(output, context, &qm, &seen.read_lines)?;
            for other in others {
                if !parsed.findings.contains(&other) {
                    parsed.findings.push(other);
                }
            }
        }
        return Ok(parsed);
    }
    if context.spec.pattern.is_some() && output.status != Some(0) {
        let mut parsed = lines(output, context)?;
        // A test runner may name a failed test twice: as it runs, and in its summary.
        let mut once = Vec::new();
        for found in parsed.findings {
            if !once.contains(&found) {
                once.push(found);
            }
        }
        parsed.findings = once;
        return Ok(parsed);
    }
    Ok(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined: u64::from(output.status.is_some()),
        findings: exit_line_finding(output, &qm).into_iter().collect(),
        skipped: None,
        note: None,
    })
}

/// No usable XML. Keep any program exit diagnostic.
pub(crate) fn missing_junit(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let qm = measure(context)?;
    // `examined` stays 0: without a report the step has no result, whatever it printed.
    let seen = evidence::findings(output, context, &qm).map(|(parsed, _)| parsed.findings);
    Ok(CheckOutput {
        findings: seen.unwrap_or_else(|| exit_line_finding(output, &qm).into_iter().collect()),
        note: unread_note(output, context, context.spec.report.as_deref()),
        ..CheckOutput::default()
    })
}

/// The `junit` parser.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when the step has no `measure` or no `report`.
pub fn junit(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let qm = measure(context)?;
    let report = context
        .spec
        .report
        .as_deref()
        .ok_or_else(|| config(context, "the step has no `report`"))?;
    let parsed = new_report(context, report)?.and_then(|text| read_junit(&text, &qm, context));
    let Some(mut parsed) = parsed else {
        return missing_junit(output, context);
    };
    if parsed.findings.is_empty() {
        parsed.findings = match evidence::findings(output, context, &qm) {
            Some((seen, _)) => seen.findings,
            None => exit_line_finding(output, &qm).into_iter().collect(),
        };
    }
    Ok(parsed)
}

/// The count of cases that ran and the failed ones, of a whole `JUnit` report whose root is
/// `testsuites` or one `testsuite`. `None` for a cut or foreign report.
fn read_junit(text: &str, qm: &str, context: &ParseContext<'_>) -> Option<CheckOutput> {
    let (suite, rest) = report_root(text)?;
    let cases = test_cases(suite, rest)?;
    let examined = u64::try_from(cases.len()).ok()?;
    let findings = cases
        .into_iter()
        .filter(|case| case.failure.is_some())
        .map(|case| {
            let tag = case.tag;
            let [class, name] = super::test::case_identity(tag).map(Option::unwrap_or_default);
            let file = attribute(tag, "file").map(|file| relative(context.root, &file));
            let line = attribute(tag, "line").and_then(|line| line.parse().ok());
            let cause = evidence::cause_in(context, &class, (&case.said(), &case.words()));
            let test = evidence::FailedTest {
                // A test file that pytest cannot load has no class.
                name: format!("{class} {name}").trim_start().to_owned(),
                cause,
            };
            // The report can say where the test starts. The place of the error is nearer.
            let (file, line) = match (&test.cause.path, test.cause.line) {
                (Some(path), Some(number)) => (Some(path.clone()), Some(number)),
                _ => (file, line),
            };
            Finding {
                promoted_warning: false,
                test_id: evidence::test_id(&class, &name),
                columns: None,
                fix: TEST_FIX.to_owned(),
                ..finding(qm, file, line, test.message())
            }
        })
        .collect();
    Some(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined,
        findings,
        skipped: None,
        note: None,
    })
}

/// The `sarif` parser.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when the step has no `measure`.
pub fn sarif(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let qm = measure(context)?;
    let text = match context.spec.report.as_deref() {
        Some(report) => new_report(context, report)?,
        None => Some(String::from_utf8_lossy(&output.stdout).into_owned()),
    };
    let parsed = text.and_then(|text| read_sarif(&text, &qm, context.root));
    Ok(parsed.unwrap_or_else(|| CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined: 0,
        findings: exit_line_finding(output, &qm).into_iter().collect(),
        skipped: None,
        note: unread_note(output, context, context.spec.report.as_deref()),
    }))
}

/// The findings of a SARIF log, or `None` when the text is no SARIF log with a run.
fn read_sarif(text: &str, qm: &str, root: &Path) -> Option<CheckOutput> {
    let log: serde_json::Value = serde_json::from_str(text).ok()?;
    let runs = log.get("runs")?.as_array()?;
    if runs.is_empty() {
        return None;
    }
    let mut artifacts: u64 = 0;
    let mut stopped = false;
    let mut findings = Vec::new();
    for run in runs {
        let calls = run.get("invocations").and_then(serde_json::Value::as_array);
        let failed =
            |call: &serde_json::Value| call.get("executionSuccessful") == Some(&false.into());
        stopped |= calls.is_some_and(|calls| calls.iter().any(failed));
        let listed = run.get("artifacts").and_then(serde_json::Value::as_array);
        artifacts = artifacts.saturating_add(listed.map_or(0, |list| list.len() as u64));
        let results = run.get("results").and_then(serde_json::Value::as_array);
        for result in results.into_iter().flatten() {
            findings.push(sarif_finding(result, qm, root));
        }
    }
    if stopped && findings.is_empty() {
        return None;
    }
    let examined = artifacts.max(findings.len() as u64).max(1);
    Some(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined,
        findings,
        skipped: None,
        note: None,
    })
}

/// One SARIF result as a finding: its rule ID and message, at its first physical location.
fn sarif_finding(result: &serde_json::Value, qm: &str, root: &Path) -> Finding {
    let text = result
        .pointer("/message/text")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("a result with no message");
    let message = match result.get("ruleId").and_then(serde_json::Value::as_str) {
        Some(rule) => format!("{rule}: {text}"),
        None => text.to_owned(),
    };
    let location = result.pointer("/locations/0/physicalLocation");
    let path = location
        .and_then(|place| place.pointer("/artifactLocation/uri"))
        .and_then(serde_json::Value::as_str)
        .map(|uri| relative(root, uri.strip_prefix("file://").unwrap_or(uri)));
    let line = location
        .and_then(|place| place.pointer("/region/startLine"))
        .and_then(serde_json::Value::as_u64)
        .and_then(|line| u32::try_from(line).ok());
    let mut item = finding(qm, path, line, message);
    item.columns = location
        .and_then(|place| place.get("region"))
        .and_then(|region| {
            super::columns(region, ["startLine", "endLine", "startColumn", "endColumn"])
        });
    item
}

/// The `lines` parser.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when the step has no `measure`, no `pattern`, or a
/// pattern that does not compile.
pub fn lines(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let qm = measure(context)?;
    let mut findings = matches(output, context, &qm, &[])?;
    if findings.is_empty()
        && let Some(extra) = exit_line_finding(output, &qm)
    {
        findings.push(extra);
    }
    Ok(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined: u64::from(output.status.is_some()),
        findings,
        skipped: None,
        note: None,
    })
}

/// The lines that the `pattern` finds.
fn matches(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
    qm: &str,
    test_lines: &[String],
) -> Result<Vec<Finding>, HarnessError> {
    let pattern = context
        .spec
        .pattern
        .as_deref()
        .ok_or_else(|| config(context, "the step has no `pattern`"))?;
    let regex = Regex::new(pattern)
        .map_err(|error| config(context, &format!("`pattern` does not compile: {error}")))?;
    let read: std::collections::BTreeSet<_> = test_lines.iter().map(String::as_str).collect();
    let mut findings = Vec::new();
    for stream in [&output.stdout, &output.stderr] {
        for line in String::from_utf8_lossy(stream).lines() {
            let Some(found) = regex.captures(line) else {
                continue;
            };
            // A word in a test reason can also be the entire message of another program.
            if !read.is_empty() && read.contains(super::test_output::without_colour(line).as_ref())
            {
                continue;
            }
            let message = found.name("msg").map_or_else(
                || line.trim().to_owned(),
                |text| text.as_str().trim().to_owned(),
            );
            let path = found
                .name("path")
                .map(|path| relative(context.root, path.as_str()));
            let number = found
                .name("line")
                .and_then(|number| number.as_str().parse().ok());
            let mut item = finding(qm, path, number, message);
            item.columns = line_column(line, &found).map(|column| (column, column));
            findings.push(item);
        }
    }
    Ok(findings)
}

/// Older patterns consume the column without a capture. Only read digits
/// between the line and message, never a number from the message itself.
fn line_column(line: &str, found: &regex::Captures<'_>) -> Option<u32> {
    let number = found.name("line")?;
    let explicit = found.name("column").or_else(|| found.name("col"));
    let value = if let Some(column) = explicit {
        column.as_str()
    } else {
        let until = found.name("msg").map_or(line.len(), |msg| msg.start());
        let tail = line.get(number.end()..until)?.strip_prefix([':', ','])?;
        let end = tail
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(tail.len());
        tail.get(..end)?
    };
    value.parse().ok().filter(|n| *n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::gates::ParseSpec;
    use crate::fixture::Fixture;
    use crate::parsers::sample;

    fn spec(parser: &str, report: Option<&str>, pattern: Option<&str>) -> ParseSpec {
        ParseSpec {
            parser: Some(parser.to_owned()),
            measure: Some("QM-38".to_owned()),
            report: report.map(str::to_owned),
            reports: Vec::new(),
            nextest: None,
            pattern: pattern.map(str::to_owned),
        }
    }

    fn context<'a>(root: &'a Path, spec: &'a ParseSpec) -> ParseContext<'a> {
        ParseContext {
            spec,
            ..sample::context(root)
        }
    }

    /// The `pattern` of an `exit-code` step names the failures of a run that failed. In one
    /// that passed, a line that looks like a failure is only output.
    #[test]
    fn exit_code_reads_its_pattern_on_failure_only() {
        let spec = spec("exit-code", None, Some(r"^\s*(?:✖|FAIL)\s+(?P<msg>.+)$"));
        let ctx = context(Path::new("/r"), &spec);
        let out = "✖ add\n  ✖ add\nnpm error\n".as_bytes();
        let failed = exit_code(&sample::output(1, out, b""), &ctx).unwrap();
        let messages: Vec<&str> = failed
            .findings
            .iter()
            .map(|finding| finding.message.as_str())
            .collect();
        assert_eq!(messages, ["add"]);
        let passed = exit_code(&sample::output(0, out, b""), &ctx).unwrap();
        assert_eq!((passed.examined, passed.findings.len()), (1, 0));
        let other = exit_code(&sample::output(2, b"boom\n", b""), &ctx).unwrap();
        assert_eq!(other.findings.len(), 1);
    }

    #[test]
    fn exit_code_passes_on_zero_and_names_the_error_line() {
        let spec = spec("exit-code", None, None);
        let ctx = context(Path::new("/r"), &spec);
        let ok = exit_code(&sample::output(0, b"fine\n", b""), &ctx).unwrap();
        assert_eq!((ok.examined, ok.findings.len()), (1, 0));
        let bad = exit_code(
            &sample::output(1, b"x\n", b"warn\nError: boom\nend\n"),
            &ctx,
        )
        .unwrap();
        assert_eq!(bad.findings.len(), 1);
        assert_eq!(bad.findings[0].qm, "QM-38");
        assert_eq!(
            bad.findings[0].message,
            "the program exited with 1: Error: boom"
        );
        let quiet = exit_code(&sample::output(2, b"", b"  \nlast words\n"), &ctx).unwrap();
        assert_eq!(
            quiet.findings[0].message,
            "the program exited with 2: last words"
        );
        let signal = ProgramOutput {
            status: None,
            ..ProgramOutput::default()
        };
        assert_eq!(exit_code(&signal, &ctx).unwrap().examined, 0);
    }

    /// A program that was stopped can end in the middle of a key.
    #[test]
    fn exit_code_does_not_name_a_line_of_a_key() {
        let spec = spec("exit-code", None, None);
        let ctx = context(Path::new("/r"), &spec);
        let line = "MC4CAQAwBQYDK2VwBCIEIJ8qk3vYx0sTn5bWm2LrPzQeUaHdMC4CAQAwBQYDK2Vw";
        let text = format!("-----BEGIN {} KEY-----\n{line}\n{line}\n", "PRIVATE");
        let bad = exit_code(&sample::output(1, text.as_bytes(), b""), &ctx).unwrap();
        assert_eq!(
            bad.findings[0].message,
            "the program exited with 1: [hidden: private key]"
        );
    }

    #[test]
    fn exit_code_without_measure_is_a_config_error() {
        let spec = ParseSpec {
            parser: Some("exit-code".to_owned()),
            ..ParseSpec::default()
        };
        let ctx = context(Path::new("/r"), &spec);
        let error = exit_code(&sample::output(0, b"", b""), &ctx).unwrap_err();
        assert!(error.to_string().contains("no `measure`"), "{error}");
    }

    const PYTEST: &str = r#"<?xml version="1.0" encoding="utf-8"?><testsuites name="pytest tests"><testsuite name="pytest" errors="0" failures="1" skipped="1" tests="3" timestamp="2026-12-05T21:00:00.000000+01:00"><testcase classname="test_a" name="test_ok" time="0.001" /><testcase classname="test_a" name="test_bad" file="test_a.py" line="7" time="0.001"><failure message="assert 1 == 2">assert 1 == 2</failure></testcase><testcase classname="test_a" name="test_skip" time="0.0"><skipped message="no">no</skipped></testcase></testsuite></testsuites>"#;

    #[test]
    fn junit_rejects_a_clean_result_with_an_unresolved_suite_summary() {
        let case = "<testcase name='ok'/>";
        for field in [
            "failures='1'",
            "errors = \"2\"",
            "failures='0' failures='1'",
            "errors='0' errors='0'",
            "errors='&#49;'",
            "failures='&#x31;'",
            "errors='&amp;#48;'",
            "failures='&#+48;'",
            "errors='&#x+30;'",
            "errors='many'",
            "failures='18446744073709551616'",
        ] {
            for xml in [
                format!("<testsuite {field}>{case}</testsuite>"),
                format!("<testsuites {field}><testsuite>{case}</testsuite></testsuites>"),
                format!("<testsuites><testsuite {field}>{case}</testsuite></testsuites>"),
                format!("<testsuite>{case}<testsuite {field}/></testsuite>"),
            ] {
                let result =
                    read_junit(&xml, "QM-38", &sample::context(Path::new("."))).unwrap_or_default();
                assert_eq!(result.examined, 0, "{xml}");
                assert!(result.findings.is_empty(), "{xml}");
            }
        }
    }

    /// Google's C++ test library lists a disabled test as `notrun`. An error of a suite belongs to no case.
    #[test]
    fn junit_counts_no_test_that_did_not_run() {
        for xml in [
            "<testsuite><testcase name='a' status=\"notrun\"/></testsuite>",
            "<testsuite><testcase name='a'/><error message='collect'/></testsuite>",
        ] {
            let result =
                read_junit(xml, "QM-38", &sample::context(Path::new("."))).unwrap_or_default();
            assert_eq!(result.examined, 0, "{xml}");
        }
    }

    #[test]
    fn junit_decodes_zero_counts_once() {
        let xml = "<testsuites failures='&#48;'><testsuite errors='&#x30;'>\
            <testcase name='ok'/></testsuite></testsuites>";
        let result = read_junit(xml, "QM-38", &sample::context(Path::new("."))).unwrap_or_default();
        assert_eq!(result.examined, 1);
        assert_eq!(result.findings, []);
    }

    #[test]
    fn junit_checks_only_suite_counters_and_keeps_real_failures() {
        let xml = r#"<testsuites errors="0"><testsuite failures = '0' name='errors="4"'>
            <!-- <testsuite errors="1"/> -->
            <system-out><![CDATA[<testsuite errors="1"/>]]></system-out>
            <testcase name="first" classname="calc"/>
            <testcase name="second" classname="calc"><skipped/></testcase>
            </testsuite></testsuites>"#;
        let clean = read_junit(xml, "QM-38", &sample::context(Path::new("."))).unwrap();
        assert_eq!(clean.examined, 1);
        assert_eq!(clean.findings, []);
        let broken = xml
            .replace("failures = '0'", "failures = '2'")
            .replace("<skipped/>", "<flakyError/>");
        let failed = read_junit(&broken, "QM-38", &sample::context(Path::new("."))).unwrap();
        assert_eq!(failed.findings.len(), 1);
        assert_eq!(failed.findings[0].message, "test calc second failed");
    }

    #[test]
    fn junit_keeps_the_exit_error_when_a_summary_lost_a_case_failure() {
        let fixture = Fixture::new("junit_summary_exit");
        let spec = spec("junit", Some("results.xml"), None);
        fixture.write(
            "results.xml",
            "<testsuite errors='1'><testcase name='ok'/></testsuite>",
        );
        let result = junit(
            &sample::output(7, b"", b"error: export stopped"),
            &context(fixture.root(), &spec),
        )
        .unwrap();
        assert_eq!(result.examined, 0);
        assert_eq!(result.findings.len(), 1);
        assert_eq!(
            result.findings[0].message,
            "the program exited with 7: error: export stopped"
        );
    }

    #[test]
    fn junit_rejects_an_appended_report() {
        let first = r#"<testsuite><testcase name="ok"/></testsuite>"#;
        let second = r#"<testsuite><testcase name="bad"><failure/></testcase></testsuite>"#;
        for tail in [
            second,
            "<testsuite",
            "data",
            r#"<?xml version="1.0"?>"#,
            "<?XmL?>",
            "<!--unfinished",
            "<![CDATA[bad]]>",
        ] {
            assert!(
                read_junit(
                    &format!("{first}{tail}"),
                    "QM-38",
                    &sample::context(Path::new("."))
                )
                .is_none(),
                "{tail}"
            );
        }
        let xml =
            format!("{first}  <!-- <failure/> -->\n<?test ok?><?xml-stylesheet href='style.xsl'?>");
        let result = read_junit(&xml, "QM-38", &sample::context(Path::new("."))).unwrap();
        assert_eq!(result.examined, 1);
        assert_eq!(result.findings, []);
    }

    #[test]
    fn junit_keeps_failed_attempts_after_a_zero_exit() {
        let fixture = Fixture::new("junit_attempts");
        let spec = spec("junit", Some("results.xml"), None);
        let context = context(fixture.root(), &spec);
        for body in [
            "<flakyFailure/>",
            "<flakyError/><system-out><![CDATA[<testsuites/>]]></system-out>",
            "<flakyError message='first'/>",
            "<rerunFailure/>",
            "<rerunError/>",
            "<error/><rerunFailure/><rerunError/>",
            "<system-out><![CDATA[</testcase>]]></system-out><flakyError/>",
        ] {
            let xml = format!(
                "<testsuite><testcase name='ok'/><testcase name=\"total\" classname=\"Order\">{body}</testcase></testsuite>"
            );
            fixture.write("results.xml", &xml);
            let result = junit(&sample::output(0, b"", b""), &context).unwrap();
            assert_eq!(result.examined, 2, "{body}");
            assert_eq!(result.findings.len(), 1, "{body}");
            assert_eq!(result.findings[0].message, "test Order total failed");
        }
    }

    #[test]
    fn junit_ignores_retry_text_in_passing_output() {
        let fixture = Fixture::new("junit_output");
        let spec = spec("junit", Some("results.xml"), None);
        let context = context(fixture.root(), &spec);
        fixture.write("results.xml", r#"<testsuite><testcase name="ok">
            <flakyFailureCount/><system-out><![CDATA[<flakyError/><testcase name='example'/>]]></system-out>
            <!-- <rerunFailure/> --><system-err>&lt;failure/&gt;</system-err>
            </testcase></testsuite>"#);
        let result = junit(&sample::output(0, b"", b""), &context).unwrap();
        assert_eq!(result.examined, 1);
        assert!(result.findings.is_empty(), "{result:?}");
    }

    #[test]
    fn junit_counts_cases_that_ran_and_finds_failures() {
        let fixture = Fixture::new("generic_junit_counts");
        let spec = spec("junit", Some("out/junit.xml"), None);
        let ctx = context(fixture.root(), &spec);
        let missing = junit(&sample::output(0, b"", b""), &ctx).unwrap();
        assert_eq!(missing.examined, 0);
        fixture.write("out/junit.xml", PYTEST);
        let found = junit(&sample::output(1, b"", b""), &ctx).unwrap();
        assert_eq!(found.examined, 2);
        assert_eq!(found.findings.len(), 1);
        assert_eq!(
            found.findings[0].message,
            "test test_a test_bad failed: assert 1 == 2"
        );
        assert_eq!(found.findings[0].path, Some(PathBuf::from("test_a.py")));
        assert_eq!(found.findings[0].line, Some(7));
        fixture.write(
            "out/junit.xml",
            &sample::cut(PYTEST.as_bytes())
                .iter()
                .map(|b| char::from(*b))
                .collect::<String>(),
        );
        assert_eq!(
            junit(&sample::output(0, b"", b""), &ctx).unwrap().examined,
            0
        );
    }

    #[test]
    fn junit_ignores_a_report_older_than_the_step() {
        let fixture = Fixture::new("generic_junit_old");
        fixture.write("junit.xml", PYTEST);
        let spec = spec("junit", Some("junit.xml"), None);
        let old = crate::parsers::OldReport::before_start(fixture.root(), "junit.xml");
        let ctx = ParseContext {
            old: old.as_ref(),
            ..context(fixture.root(), &spec)
        };
        assert_eq!(
            junit(&sample::output(0, b"", b""), &ctx).unwrap().examined,
            0
        );
    }

    const SARIF: &str = r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"ruff"}},"artifacts":[{"location":{"uri":"a.py"}},{"location":{"uri":"b.py"}},{"location":{"uri":"c.py"}}],"results":[{"ruleId":"F401","message":{"text":"`os` imported but unused"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"a.py"},"region":{"startLine":1}}}]}]}]}"#;

    #[test]
    fn sarif_reads_results_from_stdout_or_the_report() {
        let fixture = Fixture::new("generic_sarif");
        let spec_out = spec("sarif", None, None);
        let ctx = context(fixture.root(), &spec_out);
        let found = sarif(&sample::output(1, SARIF.as_bytes(), b""), &ctx).unwrap();
        assert_eq!(found.examined, 3);
        assert_eq!(found.findings.len(), 1);
        assert_eq!(found.findings[0].message, "F401: `os` imported but unused");
        assert_eq!(found.findings[0].path, Some(PathBuf::from("a.py")));
        assert_eq!(found.findings[0].line, Some(1));
        let ranged = SARIF.replace(
            r#""startLine":1"#,
            r#""startLine":1,"startColumn":2,"endColumn":7"#,
        );
        let marked = sarif(&sample::output(1, ranged.as_bytes(), b""), &ctx).unwrap();
        let problem = crate::verify::render::problem_of("lint", &marked.findings[0]);
        assert_eq!(problem.place.unwrap().columns, Some((2, 6)));
        let clean = r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x"}},"results":[]}]}"#;
        let ok = sarif(&sample::output(0, clean.as_bytes(), b""), &ctx).unwrap();
        assert_eq!((ok.examined, ok.findings.len()), (1, 0));
        let stopped = clean.replace(
            "\"results\"",
            "\"invocations\":[{\"executionSuccessful\":false}],\"results\"",
        );
        let none = sarif(&sample::output(0, stopped.as_bytes(), b""), &ctx).unwrap();
        assert_eq!((none.examined, none.findings.len()), (0, 0));
        let junk = sarif(&sample::output(2, b"not json", b"Error: crashed"), &ctx).unwrap();
        assert_eq!(junk.examined, 0);
        let spec_file = spec("sarif", Some("r.sarif"), None);
        fixture.write("r.sarif", SARIF);
        let from_file = context(fixture.root(), &spec_file);
        assert_eq!(
            sarif(&sample::output(1, b"", b""), &from_file)
                .unwrap()
                .findings
                .len(),
            1
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_report_is_not_read_through_a_tracked_link_out_of_the_project() {
        let outside = Fixture::new("generic_report_outside");
        outside.write("r.sarif", SARIF);
        let fixture = Fixture::new("generic_report_link");
        fixture.git_init();
        let link = fixture.root().join("r.sarif");
        std::os::unix::fs::symlink(outside.root().join("r.sarif"), link).unwrap();
        let spec = spec("sarif", Some("r.sarif"), None);
        let read = || {
            let ctx = context(fixture.root(), &spec);
            sarif(&sample::output(1, b"", b""), &ctx)
        };
        // A link that git does not track is the person's own.
        assert_eq!(read().unwrap().findings.len(), 1);
        fixture.git(&["add", "--force", "r.sarif"]);
        assert!(read().unwrap_err().to_string().contains("leads out"));
    }

    #[test]
    fn line_columns_are_positive_and_never_come_from_the_message() {
        let pattern = regex::Regex::new(r"^(?P<line>\d+)(?:[:,]\d+)?: (?P<msg>.*)$").unwrap();
        for (text, expect) in [
            ("1,7: bad", Some(7)),
            ("1:0: bad", None),
            ("1: 42 errors", None),
            ("1:4294967296: bad", None),
        ] {
            assert_eq!(
                line_column(text, &pattern.captures(text).unwrap()),
                expect,
                "{text}"
            );
        }
        let named = regex::Regex::new(r"^(?P<line>\d+) at (?P<column>\d+)").unwrap();
        let text = "8 at 16";
        assert_eq!(line_column(text, &named.captures(text).unwrap()), Some(16));
    }

    #[test]
    fn lines_matches_named_groups() {
        let pattern = r"^(?P<path>[^:]+):(?P<line>\d+):\d+: (?P<msg>.+)$";
        let spec = spec("lines", None, Some(pattern));
        let ctx = context(Path::new("/r"), &spec);
        let out = b"src/a.py:3:1: E501 line too long\nFound 1 error.\n";
        let found = lines(&sample::output(1, out, b""), &ctx).unwrap();
        assert_eq!(found.examined, 1);
        assert_eq!(found.findings.len(), 1);
        assert_eq!(found.findings[0].path, Some(PathBuf::from("src/a.py")));
        assert_eq!(found.findings[0].line, Some(3));
        assert_eq!(found.findings[0].message, "E501 line too long");
        let problem = crate::verify::render::problem_of("lint", &found.findings[0]);
        assert_eq!(problem.place.unwrap().columns, Some((1, 1)));
        let clean = lines(&sample::output(0, b"All checks passed!\n", b""), &ctx).unwrap();
        assert_eq!((clean.examined, clean.findings.len()), (1, 0));
        let crashed = lines(&sample::output(2, b"", b"panic\n"), &ctx).unwrap();
        assert_eq!(crashed.findings.len(), 1);
    }
}
