//! Reads SARIF 2.1, the common form of linters.

mod guards;

use std::path::Path;

use serde_json::Value;

use super::{Fact, Seen};
use crate::engine::answer::Reason;
use crate::parsers::relative;

/// The rules of formatters, by the names that tools give them.
const FORMAT: &[&str] = &[
    "unformatted",
    "format",
    "gofmt",
    "gofumpt",
    "goimports",
    "gci",
    "prettier/prettier",
    "rustfmt",
];

/// Stores that nobody reads, constant conditions and operations without effect.
const USELESS: &[&str] = &[
    "unused_assignments",
    "path_statements",
    "clippy::no_effect",
    "clippy::unnecessary_operation",
    "clippy::erasing_op",
    "clippy::identity_op",
    "clippy::overly_complex_bool_expr",
    "clippy::absurd_extreme_comparisons",
    "clippy::self_assignment",
    "F841",
    "B015",
    "B018",
    "PLR0124",
    "PLR0133",
    "PLW0127",
    "no-useless-assignment",
    "no-constant-condition",
    "no-constant-binary-expression",
    "no-unused-expressions",
    "no-self-assign",
    "no-self-compare",
    "@typescript-eslint/no-unused-expressions",
    "@typescript-eslint/no-unnecessary-condition",
    "ineffassign",
    "wastedassign",
    "SA4000",
    "SA4006",
    "SA4018",
    "SA4022",
];

/// Missing cases and dead arms.
const CASES: &[&str] = &[
    "E0004",
    "unreachable_patterns",
    "@typescript-eslint/switch-exhaustiveness-check",
    "exhaustive",
    "exhaustive-match",
    "reportMatchNotExhaustive",
];

/// Compilers whose rules above are on unless somebody turns them off.
const ALWAYS_ON: &[&str] = &["rustc", "clippy"];

/// What a file can be for a tool without being examined.
const NOT_EXAMINED: &[&str] = &[
    "toolSpecifiedConfiguration",
    "responseFile",
    "resultFile",
    "standardStream",
    "driver",
    "extension",
];

/// The rules that count for a row. `None` for all of them.
fn rules_of(row: &str) -> Result<Option<&'static [&'static str]>, Reason> {
    match row {
        "type-and-lint-findings" => Ok(None),
        "formatter-differences" => Ok(Some(FORMAT)),
        "useless-operations" => Ok(Some(USELESS)),
        "match-exhaustiveness" => Ok(Some(CASES)),
        _ => Err(Reason::NotBuilt),
    }
}

/// The findings of `row` in a log.
///
/// A run without a finding is no proof by itself. It must name a file that it looked at: in its
/// list of files or in a result of another rule. That the tool ended well says nothing, because it
/// also does so when a wrong pattern gives it no file. A log can hold the runs of several tools,
/// and each needs its own proof. A row with rules of its own asks only the runs that had one of
/// them on, and there must be such a run.
pub(super) fn read(row: &str, text: &str) -> Result<Seen, Reason> {
    let log: Value = serde_json::from_str(text).map_err(|error| {
        if error.is_eof() {
            Reason::ReportCut
        } else {
            Reason::UnknownForm
        }
    })?;
    let runs = log.get("runs").and_then(Value::as_array);
    let runs = runs.filter(|runs| !runs.is_empty());
    if row == "lock-across-wait" {
        return guards::read(runs.ok_or(Reason::UnknownForm)?);
    }
    let rules = rules_of(row)?;
    let mut seen = Seen::default();
    let mut is_asked = false;
    for run in runs.ok_or(Reason::UnknownForm)? {
        // Null stands for results that could not be had.
        let results = run.get("results").and_then(Value::as_array);
        let results = results.ok_or(Reason::ToolFailed)?;
        let before = seen.facts.len();
        for result in results.iter().filter(|result| is_open(result)) {
            let rule = rule_of(result, run);
            let words = text_at(result, "/message/text").unwrap_or_default();
            if rules.is_none_or(|rules| rules.contains(&rule) || is_never(rules, rule, words)) {
                seen.facts.push(fact(result, rule, words));
            }
        }
        let has_finding = seen.facts.len() > before;
        if has_finding || has_rule(run, rules) {
            is_asked = true;
            if !has_finding && !names_file(run) {
                seen.fault.get_or_insert(Reason::NothingShown);
            }
        }
        if list(run, "/invocations")
            .any(|call| call.get("executionSuccessful") == Some(&Value::Bool(false)))
        {
            seen.fault = Some(Reason::ToolFailed);
        }
    }
    if !is_asked {
        seen.fault.get_or_insert(Reason::NothingShown);
    }
    Ok(seen)
}

fn list<'a>(value: &'a Value, at: &str) -> impl Iterator<Item = &'a Value> {
    value
        .pointer(at)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn text_at<'a>(value: &'a Value, at: &str) -> Option<&'a str> {
    value.pointer(at).and_then(Value::as_str)
}

/// Neither passed, nor gone since the last log, nor accepted in the code.
fn is_open(result: &Value) -> bool {
    let kind = text_at(result, "/kind");
    let mut accepted = list(result, "/suppressions")
        .filter(|own| own.get("status").is_none_or(|status| status == "accepted"));
    !matches!(kind, Some("pass" | "notApplicable" | "informational"))
        && !is_gone(result)
        && accepted.next().is_none()
}

fn rule_of<'a>(result: &'a Value, run: &'a Value) -> &'a str {
    let named = text_at(result, "/ruleId").or_else(|| text_at(result, "/rule/id"));
    let numbered = || {
        let index = result.get("ruleIndex")?.as_u64()?;
        text_at(run, &format!("/tool/driver/rules/{index}/id"))
    };
    named.or_else(numbered).unwrap_or("unnamed rule")
}

/// TypeScript has no rule of its own for a case that is missing: the rest does not fit `never`.
fn is_never(rules: &[&str], rule: &str, words: &str) -> bool {
    rules == CASES && matches!(rule, "TS2322" | "TS2345") && words.contains("type 'never'")
}

/// True when one of the wanted rules was on.
fn has_rule(run: &Value, rules: Option<&[&str]>) -> bool {
    let tool = text_at(run, "/tool/driver/name").unwrap_or_default();
    let mut on = list(run, "/tool/driver/rules")
        .chain(list(run, "/tool/extensions").flat_map(|own| list(own, "/rules")))
        .filter_map(|rule| text_at(rule, "/id"));
    rules.is_none_or(|rules| {
        ALWAYS_ON.contains(&tool) && rules != FORMAT || on.any(|id| rules.contains(&id))
    })
}

/// True when a run names a file that it looked at.
fn names_file(run: &Value) -> bool {
    let is_examined = |file: &&Value| {
        let mut roles = list(file, "/roles").filter_map(Value::as_str).peekable();
        roles.peek().is_none() || roles.any(|role| !NOT_EXAMINED.contains(&role))
    };
    let files = list(run, "/artifacts").filter(is_examined);
    let files = files.filter_map(|own| text_at(own, "/location/uri"));
    let results = list(run, "/results").filter(|own| !is_gone(own));
    let mut names = files.chain(results.filter_map(uri_of));
    names.any(|uri| !uri.is_empty())
}

/// True for a finding of an earlier run that this one did not have.
fn is_gone(result: &Value) -> bool {
    text_at(result, "/baselineState") == Some("absent")
}

/// The file of a result.
fn uri_of(result: &Value) -> Option<&str> {
    text_at(result, "/locations/0/physicalLocation/artifactLocation/uri")
}

fn fact(result: &Value, rule: &str, words: &str) -> Fact {
    let place = result.pointer("/locations/0/physicalLocation");
    let root = std::env::current_dir().unwrap_or_default();
    let path = uri_of(result).map(|uri| {
        let own = relative(&root, uri.strip_prefix("file://").unwrap_or(uri));
        own.strip_prefix(Path::new("."))
            .unwrap_or(&own)
            .to_string_lossy()
            .into_owned()
    });
    let line = place
        .and_then(|place| place.pointer("/region/startLine"))
        .and_then(Value::as_u64);
    Fact {
        // The words can hold a line, a number or a name that changes.
        name: rule.to_owned(),
        words: words.lines().next().unwrap_or_default().to_owned(),
        path,
        line: line.and_then(|line| u32::try_from(line).ok()),
        value: 1.0,
        ..Fact::default()
    }
}
