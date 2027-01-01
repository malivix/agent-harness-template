//! What the adapters for reports share: which files they read, and how a report of the merge base
//! joins the one of the head.
//!
//! An item is `report:<path>`. The ending says the form. The report of the same tool at the merge
//! base stands beside it with `.base` before the ending, such as `lint.base.sarif`. Without it
//! nothing is said about the base. Whether a report is from this run, only the runner says.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use super::super::{ChangedLines, Evidence, EvidenceFact, LeftOut, Request};
use crate::engine::answer::Reason;

/// How an item that is a report starts.
pub(in super::super) const REPORT: &str = "report:";

/// The largest report, in bytes.
const BYTES: u64 = 64 << 20;

/// The forms of reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Form {
    /// SARIF 2.1.
    Sarif,
    /// `JUnit` XML.
    Junit,
    /// One JSON object of a type checker.
    Json,
    /// One JSON object for each generated input, as Hypothesis writes them.
    Inputs,
    /// The text of `cargo test --doc`.
    Text,
    /// LCOV or the profile of `go test`. The text says which one.
    Coverage,
}

impl Form {
    pub(in super::super) fn of(path: &Path) -> Option<Self> {
        Some(match path.extension()?.to_str()? {
            "sarif" => Self::Sarif,
            "xml" => Self::Junit,
            "json" => Self::Json,
            "jsonl" => Self::Inputs,
            "txt" => Self::Text,
            "info" | "lcov" | "out" => Self::Coverage,
            _ => return None,
        })
    }
}

/// True when the adapter of `row` can read a report with the ending of `path`. A row is asked only
/// about those: a report in another form says nothing about it.
pub(crate) fn can_read(row: &str, path: &str) -> bool {
    if row == "type-and-lint-findings" && super::unused::tool(Path::new(path)).is_some() {
        return true;
    }
    let wanted: &[Form] = match row {
        "constraint-coverage" => return path.ends_with(".constraints.json"),
        "queries-off-schema" => return path.ends_with(".prepared.json"),
        "old-release-new-schema" => return path.ends_with(".compatibility.json"),
        "calls-per-item" => return path.ends_with(".item-calls.json"),
        "query-config-mutants" => return path.ends_with(".query-edits.json"),
        "business-rule-under-parallel" => return path.ends_with(".parallel.json"),
        "db-lock-order-cycles" => return path.ends_with(".lock-order.json"),
        "isolation-anomalies" => return path.ends_with(".isolation.json"),
        "replication-lag" => return path.ends_with(".replicas.json"),
        "restore-drill" => return path.ends_with(".restore.json"),
        "planner-q-error" | "pages-per-row" | "query-time" => {
            return path.ends_with(".pg-plans.json");
        }
        "allocations-per-operation" => return path.ends_with(".allocations.json"),
        "peak-memory" => return path.ends_with(".peak.json"),
        "numeric-error" => return path.ends_with(".numeric.json"),
        "paired-time-ratio" => return path.ends_with(".paired.json"),
        "speed-up-scaling" => return path.ends_with(".scaling.json"),
        "growth-exponent" => return path.ends_with(".exponent.json"),
        "work-count-change" => return path.ends_with(".work.json"),
        "event-loop-slow-steps" => return path.ends_with(".steps.json"),
        "schedules-explored" => return path.ends_with(".orders.json"),
        "sync-pair-coverage" => return path.ends_with(".handoffs.json"),
        "data-races" => return path.ends_with(".counters.json"),
        "lock-order-cycles" => return path.ends_with(".nesting.json"),
        "lock-contention" => return path.ends_with(".waits.json"),
        "runtime-monitor" => return path.ends_with(".events.json"),
        "honest-proof" => return path.ends_with(".proofs.json"),
        "spec-mutant-coverage" => return path.ends_with(".spec.json"),
        "contract-weakened" => return path.ends_with(".contract.json"),
        "symbolic-paths-closed" => return path.ends_with(".symbolic.json"),
        "bounded-proof" => return path.ends_with(".bounds.json"),
        "vacuous-passes" => return path.ends_with(".premise.json"),
        "solver-timeout-share" => return path.ends_with(".queries.json"),
        "proof-stability" => return path.ends_with(".repeats.json"),
        "model-states-explored" | "dead-model-actions" => return path.ends_with(".model.json"),
        "property-test-growth" => return path.ends_with(".growth.json"),
        "fallback-looks-like-answer" => return path.ends_with(".fallback.json"),
        "state-transition-coverage" => return path.ends_with(".states.json"),
        "path-coverage"
        | "basis-path-coverage"
        | "prime-path-coverage"
        | "lcsaj-coverage"
        | "data-flow-coverage"
        | "loop-coverage"
        | "boundary-coverage"
        | "cell-table"
        | "branch-distance"
        | "input-partition-coverage"
        | "open-path-ledger"
        | "condition-coverage"
        | "mcdc-unique-cause"
        | "mcdc-masking" => {
            return path.ends_with(".counted.json");
        }
        "type-coverage"
        | "live-mutants-changed-lines"
        | "emptied-functions"
        | "mutation-score"
        | "subsuming-mutation-score"
        | "compiler-equal-mutants"
        | "commit-relevant-mutants"
        | "pie-sensitivity"
        | "self-witness-share" => &[Form::Json],
        "broken-properties" | "generator-discard-share" | "generator-label-coverage" => {
            &[Form::Inputs]
        }
        "examples-that-run" => &[Form::Text],
        "test-pass-gate" | "test-time" | "requirement-test-links" | "threats-with-test" => {
            &[Form::Junit]
        }
        "line-coverage" | "error-paths-tested" | "function-coverage" | "branch-coverage"
        | "crap" => &[Form::Coverage],
        _ => &[Form::Sarif],
    };
    Form::of(Path::new(path)).is_some_and(|form| wanted.contains(&form))
}

/// Where the report of the merge base stands for the one at `path`.
pub(crate) fn base_of(path: &Path) -> PathBuf {
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    path.with_extension(format!("base.{ending}"))
}

/// The text of a report.
#[derive(Debug)]
pub(in super::super) struct Report {
    pub(in super::super) form: Form,
    pub(super) tool: Option<&'static str>,
    pub(in super::super) text: String,
}

/// One thing that a report says. The name, the unit and the path tell whether it is the same one
/// at the merge base; the line and the words can change.
#[derive(Clone, Debug, Default)]
pub(in super::super) struct Fact {
    pub(in super::super) name: String,
    pub(in super::super) unit: Option<&'static str>,
    pub(in super::super) path: Option<String>,
    pub(in super::super) line: Option<u32>,
    pub(in super::super) value: f64,
    /// What the tool said about it, for people.
    pub(in super::super) words: String,
}

/// What one report says for one row.
#[derive(Debug, Default)]
pub(in super::super) struct Seen {
    pub(in super::super) facts: Vec<Fact>,
    /// Why the report does not speak for all that it should. Its facts still count.
    pub(in super::super) fault: Option<Reason>,
    /// The start of the items that the report names itself, for a form that does not show where it
    /// was cut. The request must say which ones there are.
    pub(in super::super) names: Option<&'static str>,
    /// Those items, each with the reason when it is not complete.
    pub(in super::super) items: Vec<(String, Option<Reason>)>,
}

impl Seen {
    fn is_whole(&self) -> bool {
        self.fault.is_none() && self.items.iter().all(|(_, fault)| fault.is_none())
    }
}

/// Reads one report for one row.
type Read = fn(&str, &Report) -> Result<Seen, Reason>;

/// Answers `request` from the reports that it names, and from all reports in each probe.
pub(in super::super) fn answer(request: &Request, read: Read) -> Evidence {
    let mut evidence = Evidence::begin(request, "reports", env!("CARGO_PKG_VERSION"));
    for row in &request.rows {
        let mut answer = RowAnswer {
            row,
            evidence: &mut evidence,
        };
        answer.add(
            request.items.get(row).map_or(&[], Vec::as_slice),
            read,
            &request.changed,
        );
    }
    for probe in &request.probes {
        let folder = Path::new(&request.folder).join(&probe.folder);
        // Without a list the probe has no answer, which is not the same as nothing found.
        if let Some(facts) = probed(&probe.row, &probe.id, &folder, read) {
            evidence.probe_facts.insert(probe.id.clone(), facts);
        }
    }
    evidence
}

/// The facts of all reports in a probe, or `None` when one of them is not whole.
fn probed(row: &str, id: &str, folder: &Path, read: Read) -> Option<Vec<EvidenceFact>> {
    let mut facts = Vec::new();
    for path in reports_in(folder) {
        let (seen, base) = read_pair(row, &path, &[], read).ok()?;
        if !seen.is_whole() {
            return None;
        }
        facts.extend(joined(row, id, seen.facts, (base.as_ref(), &[])));
    }
    Some(facts)
}

/// The answer for one row while it grows.
struct RowAnswer<'a> {
    row: &'a str,
    evidence: &'a mut Evidence,
}

impl RowAnswer<'_> {
    fn add(&mut self, items: &[String], read: Read, changed: &[ChangedLines]) {
        let (mut named, mut start) = (BTreeMap::new(), None);
        let mut has_report = false;
        for item in items {
            let Some(path) = item.strip_prefix(REPORT) else {
                continue;
            };
            has_report = true;
            match read_pair(self.row, Path::new(path), changed, read) {
                Ok((seen, base)) => {
                    let facts = joined(self.row, item, seen.facts, (base.as_ref(), changed));
                    self.evidence.facts.extend(facts);
                    named.extend(seen.items);
                    start = start.or(seen.names);
                    self.end(item, seen.fault);
                }
                Err(reason) => self.end(item, Some(reason)),
            }
        }
        if !has_report {
            self.end(LeftOut::WHOLE_ROW, Some(Reason::ToolAbsent));
        }
        let asked = items.iter().filter(|item| !item.starts_with(REPORT));
        let asked: BTreeSet<&String> = asked.collect();
        for item in &asked {
            if !named.contains_key(*item) {
                self.end(item, Some(Reason::NotReported));
            }
        }
        if let Some(start) = start
            && !asked.iter().any(|item| item.starts_with(start))
        {
            self.end(&format!("{start}*"), Some(Reason::NothingDeclared));
        }
        for (item, fault) in named {
            if !asked.contains(&item) {
                let more = self.evidence.more_items.entry(self.row.to_owned());
                more.or_default().push(item.clone());
            }
            self.end(&item, fault);
        }
    }

    /// The item was looked at, or it is left out.
    fn end(&mut self, item: &str, fault: Option<Reason>) {
        if let Some(reason) = fault {
            let left = LeftOut::new(self.row, item, reason);
            self.evidence.left_out.push(left);
        } else {
            let done = self.evidence.done.entry(self.row.to_owned());
            done.or_default().push(item.to_owned());
        }
    }
}

/// The values at the merge base, by what makes a fact the same one.
type BaseValues = HashMap<Key, f64>;
type Key = (String, Option<&'static str>, Option<String>);

/// The report at `path` and the values of the one at the merge base.
fn read_pair(
    row: &str,
    path: &Path,
    changed: &[ChangedLines],
    read: Read,
) -> Result<(Seen, Option<BaseValues>), Reason> {
    let seen = read(row, &load(path)?)?;
    let base = load(&base_of(path)).and_then(|report| read(row, &report));
    // A path from the folder of another checkout fits no file of this one.
    let is_ours = |fact: &Fact| fact.path.as_deref().is_none_or(|own| !own.starts_with('/'));
    let base = match base {
        Ok(base) if base.is_whole() && base.facts.iter().all(is_ours) => {
            let mut values = BaseValues::new();
            for mut fact in base.facts {
                let mut moves = changed.iter();
                let moved =
                    moves.find(|file| file.old_path.is_some() && file.old_path == fact.path);
                if let Some(file) = moved {
                    fact.path = Some(file.path.clone());
                }
                *values.entry(key(&fact)).or_default() += fact.value;
            }
            Some(values)
        }
        // A base that is only known in part would make an old finding new.
        _ => None,
    };
    Ok((seen, base))
}

fn key(fact: &Fact) -> Key {
    (fact.name.clone(), fact.unit, fact.path.clone())
}

/// One fact for each thing that the report says, however often it says it. Those in the lines of
/// the change come first, then those in its files: the runner shows only a few.
///
/// Of several with one name the place in the change counts, because the others can be old.
fn joined(
    row: &str,
    item: &str,
    facts: Vec<Fact>,
    (base, changed): (Option<&BaseValues>, &[ChangedLines]),
) -> Vec<EvidenceFact> {
    let files: HashMap<&str, &ChangedLines> =
        changed.iter().map(|file| (&*file.path, file)).collect();
    let distance = |fact: &Fact| {
        let file = fact.path.as_deref().and_then(|path| files.get(path));
        let is_in = |line: u32| {
            file.is_some_and(|file| {
                let mut lines = file.lines.iter();
                lines.any(|(first, last)| (*first..=*last).contains(&line))
            })
        };
        match file {
            Some(_) if fact.line.is_some_and(is_in) => 0,
            Some(_) => 1,
            None => 2,
        }
    };
    let mut places: HashMap<Key, usize> = HashMap::new();
    let mut found: Vec<(u8, Fact)> = Vec::new();
    for mut fact in facts {
        let own = distance(&fact);
        match places.entry(key(&fact)) {
            Entry::Vacant(free) => {
                free.insert(found.len());
                found.push((own, fact));
            }
            Entry::Occupied(place) => {
                let (nearest, first) = &mut found[*place.get()];
                fact.value += first.value;
                if own < *nearest {
                    (*nearest, *first) = (own, fact);
                } else {
                    first.value = fact.value;
                }
            }
        }
    }
    found.sort_by_key(|(far, _)| *far);
    let fact = |(_, fact): (u8, Fact)| EvidenceFact {
        row: row.to_owned(),
        item: item.to_owned(),
        value: fact.value,
        base: base.map(|values| values.get(&key(&fact)).copied().unwrap_or_default()),
        path: fact.path,
        line: fact.line,
        unit: fact.unit.map(str::to_owned),
        tries: None,
        name: Some(fact.name),
        text: Some(fact.words).filter(|words| !words.is_empty()),
    };
    found.into_iter().map(fact).collect()
}

fn load(path: &Path) -> Result<Report, Reason> {
    let form = Form::of(path).ok_or(Reason::UnknownForm)?;
    let text = text_of(path)?;
    Ok(Report {
        form,
        text,
        tool: super::unused::tool(path),
    })
}

/// The text of a report.
///
/// # Errors
///
/// [`Reason::ToolAbsent`] when it is missing, else why it cannot be used.
pub(in super::super) fn text_of(path: &Path) -> Result<String, Reason> {
    // A link could lead out of the project.
    let meta = path.symlink_metadata().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            Reason::ToolAbsent
        } else {
            Reason::Unreadable
        }
    })?;
    if !meta.is_file() {
        return Err(Reason::Unreadable);
    }
    if meta.len() > BYTES {
        return Err(Reason::TooLarge);
    }
    let text = std::fs::read(path).map_err(|_error| Reason::Unreadable)?;
    String::from_utf8(text).map_err(|_error| Reason::NotText)
}

/// The reports of the head at the top of a probe, in the order of their names.
fn reports_in(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let paths = entries.map(|entry| entry.path());
    let is_head = |path: &PathBuf| {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        Form::of(path).is_some() && !stem.ends_with(".base")
    };
    let mut found: Vec<PathBuf> = paths.filter(is_head).collect();
    found.sort_unstable();
    found
}
