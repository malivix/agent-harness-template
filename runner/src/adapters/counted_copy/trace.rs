//! Validate an owner's recording before crediting a single path.
mod comparisons;
mod decision;
pub(super) mod fallback;
pub(super) mod growth;
mod source;
pub(super) mod states;
use crate::engine::answer::Reason;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug)]
pub(super) struct Record {
    pub(super) path: String,
    suite: String,
    build: String,
    target: String,
    pub(super) function: String,
    pub(super) line: u32,
    pub(super) decision: Result<Option<decision::Decision>, Reason>,
    pub(super) ledger: Result<comparisons::ledger::Ledger, Reason>,
    pub(super) comparisons: Result<Vec<comparisons::Observation>, Reason>,
    pub(super) loops: Result<Vec<super::loops::Trips>, Reason>,
    pub(super) data: Result<[(u32, u32); 3], Reason>,
    pub(super) linear: Result<(u32, u32), Reason>,
    pub(super) prime: Result<[(u32, u32); 2], Reason>,
    pub(super) basis: Result<(u32, u32), Reason>,
    pub(super) paths: Result<Segments, Reason>,
}

#[derive(Debug)]
pub(super) struct Segments {
    pub(super) total: u64,
    pub(super) visited: Vec<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    comparison_suite: Option<String>,
    format: u32,
    path: String,
    suite: String,
    function: String,
    line: u32,
    original: Run,
    copy: Run,
    recorded: Run,
    calls: Vec<Call>,
    count: usize,
    complete: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    input: Inputs,
    exit: i32,
    finished: bool,
    tests: Vec<Test>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Inputs {
    revision: String,
    source: String,
    suite: String,
    build: String,
    target: String,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Test {
    id: String,
    passed: bool,
    observed: String,
    calls: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    test: String,
    id: usize,
    steps: Vec<(usize, usize)>,
    closed: bool,
}

fn digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

impl Run {
    fn checked(&self) -> Result<HashMap<&str, &Test>, Reason> {
        if self.exit != 0 || !self.finished || self.tests.is_empty() {
            return Err(Reason::ToolFailed);
        }
        let mut tests = HashMap::new();
        for test in &self.tests {
            if !test.passed
                || !digest(&test.observed)
                || test.id.trim().is_empty()
                || tests.insert(test.id.as_str(), test).is_some()
            {
                return Err(Reason::ToolFailed);
            }
        }
        Ok(tests)
    }
}

struct Examples {
    report: Report,
    data: Vec<u8>,
    bytes: Vec<u8>,
    walks: Vec<Vec<usize>>,
}

impl Examples {
    fn read(path: &Path, root: &Path, revision: &str, protocol: &str) -> Result<Self, Reason> {
        let text = super::text_of(path)?;
        if text.len() > 8 << 20 || revision.is_empty() {
            return Err(Reason::UnknownForm);
        }
        let report: Report = serde_json::from_str(&text).map_err(|_error| Reason::UnknownForm)?;
        if report.comparison_suite.as_deref() != Some(protocol) || report.calls.len() > 256 {
            return Err(Reason::UnknownForm);
        }
        let walks = report.check(revision)?;
        let inputs = &report.original.input;
        let data = source::verified(root, &report.suite, &inputs.suite)?;
        let bytes = source::verified(root, &report.path, &inputs.source)?;
        Ok(Self {
            report,
            data,
            bytes,
            walks,
        })
    }
}

impl Report {
    fn check(&self, revision: &str) -> Result<Vec<Vec<usize>>, Reason> {
        if self.format != 1 {
            return Err(Reason::UnknownForm);
        }
        if !self.complete || self.calls.is_empty() {
            return Err(Reason::ReportCut);
        }
        let inputs = &self.original.input;
        if inputs != &self.copy.input
            || inputs != &self.recorded.input
            || inputs.revision != revision
            || inputs.target.trim().is_empty()
            || !digest(&inputs.build)
        {
            return Err(Reason::OtherTree);
        }
        let expected = self.original.checked()?;
        if self.copy.checked()? != expected || self.recorded.checked()? != expected {
            return Err(Reason::ToolFailed);
        }
        let mut seen = HashSet::new();
        let mut steps = 0;
        let mut walks = Vec::new();
        for call in &self.calls {
            let test = expected
                .get(call.test.as_str())
                .ok_or(Reason::UnknownForm)?;
            if !call.closed || call.steps.is_empty() {
                return Err(Reason::ReportCut);
            }
            if call.id >= test.calls || !seen.insert((&call.test, call.id)) {
                return Err(Reason::UnknownForm);
            }
            let mut walk = Vec::with_capacity(call.steps.len());
            for (at, &(seq, edge)) in call.steps.iter().enumerate() {
                if seq != at {
                    return Err(Reason::ReportCut);
                }
                walk.push(edge);
            }
            steps += walk.len();
            walks.push(walk);
        }
        let count = expected
            .values()
            .try_fold(0_usize, |n, t| n.checked_add(t.calls));
        if count != Some(walks.len()) || steps != self.count {
            return Err(Reason::ReportCut);
        }
        Ok(walks)
    }
}

impl Record {
    pub(super) fn previous(&self, text: &str, root: &Path, revision: &str) -> Result<u32, Reason> {
        if !crate::git::is_object_id(revision) || text.len() > 8 << 20 {
            return Err(Reason::OtherTree);
        }
        let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
        let walks = data.check(revision)?;
        let inputs = &data.original.input;
        if data.function != self.function
            || data.path != self.path
            || data.suite != self.suite
            || inputs.build != self.build
            || inputs.target != self.target
        {
            return Err(Reason::OtherTree);
        }
        // Only ask Git for the same two local paths already validated at the head.
        let previous = |path: &str, hash: &str| {
            let bytes = crate::git::show(root, revision, path)
                .map_err(|_error| Reason::Unreadable)?
                .ok_or(Reason::NoBaseReport)?
                .into_bytes();
            if bytes.len() > crate::engine::Limits::FILE_BYTES {
                return Err(Reason::TooLarge);
            }
            if crate::sha256::hex(&bytes) != hash {
                return Err(Reason::OtherTree);
            }
            Ok(bytes)
        };
        let code = previous(&self.path, &inputs.source)?;
        let suite = previous(&self.suite, &inputs.suite)?;
        Ok(source::observe(data, code, &walks, &suite)?.ledger?.count)
    }

    pub(super) fn read(text: &str, root: &Path, revision: &str) -> Result<Self, Reason> {
        let data: Report = serde_json::from_str(text).map_err(|e| {
            if e.is_eof() {
                Reason::ReportCut
            } else {
                Reason::UnknownForm
            }
        })?;
        let walks = data.check(revision)?;
        let inputs = &data.original.input;
        if data.suite == data.path {
            return Err(Reason::UnknownForm);
        }
        let suite = source::verified(root, &data.suite, &inputs.suite)?;
        let code = source::verified(root, &data.path, &inputs.source)?;
        source::observe(data, code, &walks, &suite)
    }
}
