//! Reads the text of `cargo test --doc`, with both of its streams.

use std::path::Path;
use std::time::SystemTime;

use super::{Fact, Seen};
use crate::checks::{ParseContext, ProgramOutput};
use crate::config::gates::ParseSpec;
use crate::engine::answer::Reason;
use crate::parsers::doctest;

/// Before the examples of a package Cargo names it.
const PACKAGE: &str = "Doc-tests ";

/// Failed examples and those that are marked as not to be run.
///
/// The text has no end mark, and a cut after the last line of a package does not show. So the
/// packages are items, and the request says which ones there must be.
pub(super) fn read(text: &str) -> Result<Seen, Reason> {
    let output = ProgramOutput {
        signal: None,
        status: Some(0),
        stdout: text.as_bytes().to_vec(),
        stderr: Vec::new(),
    };
    let context = ParseContext {
        root: Path::new(""),
        folder: Path::new(""),
        started: SystemTime::UNIX_EPOCH,
        old: None,
        merge_base: None,
        spec: &ParseSpec::NONE,
        question: None,
    };
    // It checks that each package has its closing line with matching counts.
    let parsed = doctest::parse(&output, &context).map_err(|_error| Reason::ToolFailed)?;
    if parsed.examined == 0 && parsed.skipped.is_none() {
        return Err(Reason::ReportCut);
    }
    let mut seen = Seen {
        names: Some("package:"),
        ..Seen::default()
    };
    for line in text.lines() {
        if let Some(package) = line.trim_start().strip_prefix(PACKAGE) {
            // Its closing line takes the reason away.
            let item = format!("package:{}", package.trim());
            seen.items.push((item, Some(Reason::ReportCut)));
        } else if line.starts_with("test result:") {
            if let Some((_, fault)) = seen.items.last_mut() {
                *fault = None;
            }
        } else if let Some(fact) = example(line) {
            seen.facts.push(fact);
        }
    }
    Ok(seen)
}

/// `test src/lib.rs - total (line 7) ... FAILED`, and the same with `ignored`.
fn example(line: &str) -> Option<Fact> {
    let (name, end) = line.strip_prefix("test ")?.rsplit_once(" ... ")?;
    let what = match end.split(',').next()? {
        "FAILED" => "failed",
        "ignored" => "does not run",
        _ => return None,
    };
    let (path, rest) = name.split_once(" - ").unwrap_or((name, ""));
    let (item, number) = rest.split_once("(line ").unwrap_or((rest, ""));
    let item = item.trim();
    Some(Fact {
        // The line is no part of the name: it moves.
        name: format!("the example of `{item}` {what}"),
        path: Some(path.to_owned()),
        line: number
            .strip_suffix(')')
            .and_then(|number| number.parse().ok()),
        value: 1.0,
        ..Fact::default()
    })
}
