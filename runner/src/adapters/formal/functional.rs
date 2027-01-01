//! A project step runs one functional proof twice, with the same settings.
//! The output is data. In particular the runner never runs a supplied replay.
use super::{EvidenceFact, Reason};
use serde::Deserialize;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    format: u32,
    name: String,
    language: String,
    path: String,
    tool: String,
    version: String,
    settings: String,
    bound: Option<u32>,
    unwinding_assertions: bool,
    head: Run,
    bases: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Run {
    revision: String,
    root: Option<String>,
    pub(super) line: u32,
    code: i32,
    output: String,
    finished: bool,
    replayed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ResultOf {
    Confirmed,
    Refuted,
    Empty,
    Limited,
}

impl ResultOf {
    fn alarm(self) -> f64 {
        f64::from(u8::from(matches!(self, Self::Refuted | Self::Empty)))
    }
}

impl Pair {
    fn verdict(&self, row: &str, run: &Run, expected: &str) -> Result<ResultOf, Reason> {
        if expected.is_empty() || run.revision != expected {
            return Err(Reason::OtherTree);
        }
        if !run.finished || run.line == 0 || run.output.is_empty() {
            return Err(Reason::ReportCut);
        }
        match (
            self.tool.as_str(),
            self.language.as_str(),
            self.version.as_str(),
        ) {
            ("crosshair", "python", "0.0.119")
                if row == "symbolic-paths-closed"
                    && Path::new(&self.path).extension().is_some_and(|s| s == "py") =>
            {
                self.crosshair(run)
            }
            ("kani", "rust", "0.69.0")
                if Path::new(&self.path).extension().is_some_and(|s| s == "rs") =>
            {
                Kani {
                    name: &self.name,
                    path: &self.path,
                    bound: self.bound,
                }
                .kani(row, run)
            }
            _ => Err(Reason::UnknownForm),
        }
    }

    fn crosshair(&self, run: &Run) -> Result<ResultOf, Reason> {
        let mut lines = run.output.lines();
        let line = lines.next().ok_or(Reason::ReportCut)?;
        if lines.next().is_some() {
            return Err(Reason::UnknownForm);
        }
        let (path, status) = line
            .split_once(&format!(":{}: ", run.line))
            .ok_or(Reason::UnknownForm)?;
        let relative = match run.root.as_deref() {
            None => path,
            Some(root) => {
                if !root.starts_with('/')
                    || root[1..]
                        .split('/')
                        .any(|part| matches!(part, "" | "." | ".."))
                {
                    return Err(Reason::UnknownForm);
                }
                path.strip_prefix(root)
                    .and_then(|tail| tail.strip_prefix('/'))
                    .ok_or(Reason::OtherTree)?
            }
        };
        if relative != self.path {
            return Err(Reason::OtherTree);
        }
        match (run.code, run.replayed) {
            (0, false) if status == "info: Confirmed over all paths." => Ok(ResultOf::Confirmed),
            (1, true)
                if status.starts_with(&format!("error: false when calling {}(", self.name))
                    && status.contains(") (which returns ")
                    && status.ends_with(')') =>
            {
                Ok(ResultOf::Refuted)
            }
            _ => Err(Reason::NotReported),
        }
    }
}
struct Kani<'a> {
    name: &'a str,
    path: &'a str,
    bound: Option<u32>,
}
impl Run {
    pub(super) fn refuted(&self, name: &str, path: &str, tree: &str) -> Result<bool, Reason> {
        if self.revision != tree {
            return Err(Reason::OtherTree);
        }
        if !self.finished || self.line == 0 {
            return Err(Reason::ReportCut);
        }
        let target = Kani {
            name,
            path,
            bound: None,
        };
        match target.kani("spec-mutant-coverage", self)? {
            ResultOf::Confirmed => Ok(false),
            ResultOf::Refuted => Ok(true),
            ResultOf::Empty | ResultOf::Limited => Err(Reason::NotReported),
        }
    }
}

impl Kani<'_> {
    fn kani(&self, row: &str, run: &Run) -> Result<ResultOf, Reason> {
        let output = &run.output;
        let name = self.name;
        if run.root.is_some()
            || !output.starts_with("Kani Rust Verifier 0.69.0 (standalone)\n")
            || output.matches("Checking harness ").count() != 1
            || !output.contains(&format!("Checking harness {name}...\n"))
            || output.matches("Complete -").count() != 1
            || output.matches("VERIFICATION:-").count() != 1
        {
            return Err(Reason::UnknownForm);
        }
        let failure = output
            .ends_with("Complete - 0 successfully verified harnesses, 1 failures, 1 total.\n")
            && output.contains("VERIFICATION:- FAILED\n")
            && run.code == 1;
        let success = output
            .ends_with("Complete - 1 successfully verified harnesses, 0 failures, 1 total.\n")
            && output.contains("VERIFICATION:- SUCCESSFUL\n")
            && run.code == 0
            && !run.replayed;
        if !failure && !success {
            return Err(Reason::ReportCut);
        }
        let (body, summary) = output
            .split_once("\nRESULTS:\n")
            .and_then(|(_, tail)| tail.split_once("\nSUMMARY:\n"))
            .ok_or(Reason::ReportCut)?;
        let mut counts = Counts::default();
        let site = format!("{}:{}:", self.path, run.line);
        let scope = format!(" in function {name}");
        let mut lines = body.lines();
        while let Some(line) = lines.next() {
            if line.is_empty() {
                continue;
            }
            counts.number += 1;
            let check = line
                .strip_prefix(&format!("Check {}: ", counts.number))
                .ok_or(Reason::UnknownForm)?;
            let mut field = |key: &str| {
                lines
                    .next()
                    .and_then(|s| s.trim().strip_prefix(key))
                    .ok_or(Reason::ReportCut)
            };
            let status = field("- Status: ")?;
            let description = field("- Description: ")?;
            let location = field("- Location: ")?;
            let target = location
                .strip_prefix(&site)
                .and_then(|s| s.strip_suffix(&scope))
                .and_then(|s| s.parse::<u32>().ok())
                .is_some_and(|n| n != 0);
            counts.add(
                self,
                row,
                run,
                Property {
                    check,
                    status,
                    description,
                    target,
                    location,
                },
            )?;
        }
        counts.finish(row, summary, run.code)
    }
}

#[derive(Clone, Copy)]
struct Property<'a> {
    check: &'a str,
    status: &'a str,
    description: &'a str,
    target: bool,
    location: &'a str,
}

#[derive(Default)]
struct Counts<'a> {
    number: usize,
    unreachable: usize,
    pending: usize,
    premise: Option<&'a str>,
    assertion: Option<&'a str>,
    failed: Option<ResultOf>,
}

impl<'a> Counts<'a> {
    fn add(
        &mut self,
        pair: &Kani<'_>,
        row: &str,
        run: &Run,
        property: Property<'a>,
    ) -> Result<(), Reason> {
        let Property {
            check,
            status,
            description,
            target,
            location,
        } = property;
        let name = pair.name;
        if check.contains(".cover.") {
            if !target
                || row != "vacuous-passes"
                || !check.starts_with(&format!("{name}.cover."))
                || description != "\"input reached\""
                || self.premise.replace(status).is_some()
            {
                return Err(Reason::UnknownForm);
            }
        } else {
            let declared = description.starts_with("\"assertion failed:")
                && check.starts_with(&format!("{name}.panic."))
                && location.ends_with(&format!(" in function {name}"))
                && location.starts_with(&format!("{}:", pair.path));
            if declared
                && (row == "vacuous-passes" || target)
                && self.assertion.replace(status).is_some()
            {
                return Err(Reason::UnknownForm);
            }
            match status {
                "SUCCESS" => {}
                "UNREACHABLE" => self.unreachable += 1,
                "UNDETERMINED" => self.pending += 1,
                "FAILURE" => {
                    if self.failed.is_some() {
                        return Err(Reason::UnknownForm);
                    }
                    self.failed = Some(
                        if check.starts_with(&format!("{name}.unwind."))
                            && description.starts_with("\"unwinding assertion loop ")
                            && pair.bound.is_some()
                            && !run.replayed
                        {
                            ResultOf::Limited
                        } else if target
                            && declared
                            && run.replayed
                            && run
                                .output
                                .contains(&format!("Concrete playback unit test for `{name}`:"))
                        {
                            ResultOf::Refuted
                        } else {
                            return Err(Reason::NotReported);
                        },
                    );
                }
                _ => return Err(Reason::UnknownForm),
            }
        }

        Ok(())
    }
    fn finish(self, row: &str, summary: &str, code: i32) -> Result<ResultOf, Reason> {
        let Self {
            number,
            unreachable,
            pending,
            premise,
            assertion,
            failed,
        } = self;
        let failure = code == 1;
        let checked = number - usize::from(premise.is_some());
        let mut total = format!(" ** {} of {checked} failed", usize::from(failure));
        if unreachable > 0 {
            write!(&mut total, " ({unreachable} unreachable)").map_err(|_| Reason::UnknownForm)?;
        }
        if pending > 0 {
            write!(&mut total, " ({pending} undetermined)").map_err(|_| Reason::UnknownForm)?;
        }
        let mut totals = summary.lines().filter(|l| l.starts_with(" ** "));
        let cover = match premise {
            Some("UNREACHABLE") => Some(" ** 0 of 1 cover properties satisfied (1 unreachable)"),
            Some("SATISFIED") => Some(" ** 1 of 1 cover properties satisfied"),
            None => None,
            _ => return Err(Reason::UnknownForm),
        };
        if assertion.is_none()
            || totals.next() != Some(total.as_str())
            || totals.next() != cover
            || totals.next().is_some()
        {
            return Err(Reason::ReportCut);
        }
        if failure && row != "vacuous-passes" {
            return failed
                .filter(|s| pending == 0 || *s == ResultOf::Limited)
                .ok_or(Reason::NotReported);
        }
        if failure || pending != 0 || failed.is_some() {
            return Err(Reason::NotReported);
        }
        match (row, premise) {
            ("vacuous-passes", Some("UNREACHABLE")) if assertion == Some("UNREACHABLE") => {
                Ok(ResultOf::Empty)
            }
            ("vacuous-passes", Some("SATISFIED")) if assertion == Some("SUCCESS") => {
                Ok(ResultOf::Confirmed)
            }
            ("vacuous-passes", _) => Err(Reason::NotReported),
            (_, None) if assertion == Some("SUCCESS") => Ok(ResultOf::Confirmed),
            _ => Err(Reason::NotReported),
        }
    }
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let pair: Pair = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    let bounded = row == "bounded-proof";
    if pair.format != 1
        || !super::valid_target(&pair.name, &pair.path)
        || pair.settings.len() != 64
        || !pair.settings.bytes().all(|b| b.is_ascii_hexdigit())
        || bounded != pair.bound.is_some()
        || bounded != pair.unwinding_assertions
        || pair.bound == Some(0)
    {
        return Err(Reason::UnknownForm);
    }
    let ([base], [old]) = (bases, pair.bases.as_slice()) else {
        return Err(Reason::NoBaseReport);
    };
    let now = pair.verdict(row, &pair.head, tree)?;
    let then = pair.verdict(row, old, base)?;
    let message = match now {
        ResultOf::Empty => "The proof passed without reaching its premise",
        ResultOf::Refuted => "A concrete input repeated the failed assertion",
        ResultOf::Confirmed | ResultOf::Limited => "",
    };
    let verdict = EvidenceFact {
        row: row.into(),
        item: item.into(),
        path: Some(pair.path),
        name: Some(pair.name),
        line: Some(pair.head.line),
        value: now.alarm(),
        base: (then != ResultOf::Limited).then(|| then.alarm()),
        unit: None,
        tries: None,
        text: Some(message.into()),
    };
    let mut result = Vec::new();
    if let Some(k) = pair.bound {
        let mut bound = verdict.clone();
        let label = match now {
            ResultOf::Limited => "incomplete",
            ResultOf::Confirmed => "completed",
            ResultOf::Refuted => "refuted",
            ResultOf::Empty => return Err(Reason::UnknownForm),
        };
        bound.unit = Some(label.into());
        bound.value = f64::from(k);
        bound.base = verdict.base.map(|_| bound.value);
        result.push(bound);
    }
    result.push(verdict);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    const RAW: &str = "Kani Rust Verifier 0.69.0 (standalone)
Checking harness sum...
RESULTS:
Check 1: sum.cover.1
 - Status: UNREACHABLE
 - Description: \"input reached\"
 - Location: sum.rs:4:5 in function sum
Check 2: sum.panic.1
 - Status: UNREACHABLE
 - Description: \"assertion failed: x == y\"
 - Location: sum.rs:5:5 in function sum
SUMMARY:
 ** 0 of 1 failed (1 unreachable)
 ** 0 of 1 cover properties satisfied (1 unreachable)
VERIFICATION:- SUCCESSFUL
Complete - 1 successfully verified harnesses, 0 failures, 1 total.
";

    #[test]
    fn only_a_complete_proof_can_be_vacuous() {
        let run = serde_json::json!({"revision":"x","line":4,"code":0,"finished":true,
            "replayed":false,"output":RAW});
        let mut form = serde_json::json!({"format":1,"name":"sum","path":"sum.rs",
            "language":"rust","tool":"kani","version":"0.69.0","settings":"a".repeat(64),
            "unwinding_assertions":false,"head":run,"bases":[run]});
        let check = |v: &serde_json::Value| {
            read(
                "vacuous-passes",
                &v.to_string(),
                "proof",
                "x",
                &["x".into()],
            )
        };
        assert_eq!(check(&form).unwrap()[0].value, 1.0);
        for bad in [
            RAW.replace("0 of 1 failed", "0 of 2 failed"),
            RAW.replace("0 of 1 cover", "1 of 1 cover"),
            RAW.replace("sum.rs:4:", "sum.rs:5:"),
            RAW.replace("Check 2:", "Check 3:"),
            RAW.replace("UNREACHABLE", "UNDETERMINED"),
            RAW.replace("sum.panic.1", "other.panic.1"),
            RAW.replace("assertion failed:", "overflow:"),
            RAW.replace("SUMMARY:", ""),
            RAW.replace("Complete -", "Cut -"),
        ] {
            form["head"]["output"] = bad.into();
            check(&form).unwrap_err();
        }
    }

    #[test]
    fn crosshair_requires_the_declared_source_under_the_recorded_root() {
        let run = serde_json::json!({"revision":"x","line":4,"code":0,"finished":true,
            "replayed":false,"output":"sum.py:4: info: Confirmed over all paths."});
        let mut form = serde_json::json!({"format":1,"name":"sum","path":"sum.py",
            "language":"python","tool":"crosshair","version":"0.0.119","settings":"a".repeat(64),
            "unwinding_assertions":false,"head":run,"bases":[run]});
        let check = |v: &serde_json::Value| {
            read(
                "symbolic-paths-closed",
                &v.to_string(),
                "proof",
                "x",
                &["x".into()],
            )
        };
        for path in ["other/sum.py", "/root/sum.py", "/root/other/sum.py"] {
            form["head"]["output"] = format!("{path}:4: info: Confirmed over all paths.").into();
            check(&form).unwrap_err();
        }
        form["head"]["root"] = "/root".into();
        check(&form).unwrap_err();
        form["head"]["output"] = "/root/sum.py:4: info: Confirmed over all paths.".into();
        check(&form).unwrap();
        for root in ["root", "/", "/tmp/../root", "/root/", ""] {
            form["head"]["root"] = root.into();
            check(&form).unwrap_err();
        }
    }

    #[test]
    fn a_replayed_failure_requires_one_matching_target() {
        let run = serde_json::json!({"revision":"x","line":4,"code":0,"finished":true,
            "replayed":false,"output":"sum.py:4: info: Confirmed over all paths."});
        let mut form = serde_json::json!({"format":1,"name":"sum","path":"sum.py",
            "bound":null,"language":"python","tool":"crosshair","version":"0.0.119","settings":"a".repeat(64),
            "unwinding_assertions":false,"head":run,"bases":[run]});
        let check = |v: &serde_json::Value| {
            read(
                "symbolic-paths-closed",
                &v.to_string(),
                "proof",
                "x",
                &["x".into()],
            )
        };
        assert_eq!(check(&form).unwrap()[0].value, 0.0);
        form["head"]["code"] = 1.into();
        form["head"]["output"] =
            "sum.py:4: error: false when calling sum(1) (which returns 2)".into();
        check(&form).unwrap_err();
        form["head"]["replayed"] = true.into();
        assert_eq!(check(&form).unwrap()[0].value, 1.0);
        for (key, value) in [
            ("/name", "other".into()),
            ("/path", "else.py".into()),
            ("/head/line", 5.into()),
            ("/head/finished", false.into()),
            ("/head/code", 0.into()),
            ("/bases/0/revision", "old".into()),
            ("/bases", serde_json::json!([])),
            ("/bound", 1.into()),
            ("/unwinding_assertions", true.into()),
        ] {
            let mut bad = form.clone();
            *bad.pointer_mut(key).unwrap() = value;
            assert!(check(&bad).is_err(), "{key}");
        }
    }
}
