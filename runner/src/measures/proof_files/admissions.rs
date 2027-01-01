//! Compare written admissions only after matching every reported proof to its source.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use super::{Answers, Declaration, FileText, HONEST, NAME, Notes, Place, Reason, UNCERTAIN, View};
use crate::engine::Project;
use crate::engine::answer::{BaseMatch, Finding, LineRange};
use crate::engine::facts::FunctionMark;
use crate::sha256;

const SOURCE: u16 = 6;
const DECLARED: u16 = 7;
const ADMISSION: u16 = 8;
const IGNORED: u16 = 9;

pub(super) fn source(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    notes.add(SOURCE, 1, Some(&sha256::hex(file.text)), 0)
}

pub(super) fn read(
    file: &FileText<'_>,
    function: &FunctionMark,
    attr: Declaration,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let tokens = file.tokens;
    let token = |i| tokens.text(i, file.text);
    let line = |i: u32| tokens.line_of(tokens.start[i as usize]);
    let name = std::str::from_utf8(token(function.name)).map_err(|_error| Reason::NotText)?;
    let start = line(function.span.first);
    let ignored = attr == Declaration::Ignored;
    notes.add(DECLARED, start, Some(name), i64::from(ignored))?;
    if ignored {
        notes.add(IGNORED, start, Some("ignore"), 0)?;
    }
    // Hash length-delimited tokens, so moving a call or changing its spacing
    // leaves it intact. Never copy argument text into the profile.
    let mut budget = file.text.len().saturating_mul(4);
    let attrs = super::attributes(file, function.span.first).map(|(open, first)| {
        let mut i = open + 1;
        while i + 2 < first - 1 && token(i + 1) == b"::" {
            i += 2;
        }
        (i, Some(first - 1))
    });
    let body = (function.name + 1..function.span.last).map(|i| (i, None));
    for (i, attr_end) in attrs.chain(body) {
        let word = token(i);
        if !matches!(
            word,
            b"assume" | b"axiom" | b"sorry" | b"admit" | b"trusted"
        ) || token(i - 1) == b"fn"
        {
            continue;
        }
        let last = if let Some(end) = attr_end {
            end
        } else {
            let open = i + 1 + u32::from(token(i + 1) == b"!");
            if open >= function.span.last || !matches!(token(open), b"(" | b"[" | b"{") {
                continue;
            }
            tokens.mate[open as usize]
        };
        if last <= i || last >= function.span.last {
            return notes.add(UNCERTAIN, 1, None, 0);
        }
        let mut bytes = Vec::new();
        for j in i..=last {
            let text = token(j);
            let Some(left) = budget.checked_sub(text.len()) else {
                return notes.add(UNCERTAIN, 1, None, 0);
            };
            budget = left;
            bytes.extend_from_slice(&(text.len() as u64).to_le_bytes());
            bytes.extend_from_slice(text);
        }
        let label = std::str::from_utf8(word).map_err(|_error| Reason::NotText)?;
        let key = format!("{label} {}", sha256::hex(&bytes));
        notes.add(ADMISSION, line(i), Some(&key), 0)?;
    }
    Ok(())
}

type Proofs<'a> = BTreeMap<(&'a str, &'a str), (u32, &'a str, bool)>;

#[derive(Default)]
struct Inventory<'a> {
    proofs: Proofs<'a>,
    entries: Vec<Entry<'a>>,
}

struct Entry<'a> {
    path: &'a Arc<Path>,
    proof: &'a str,
    key: &'a str,
    line: u32,
}

fn inventory<'a>(view: &View<'_>, project: &'a Project) -> Result<Inventory<'a>, Reason> {
    let mut result = Inventory::default();
    for record in project.records() {
        let notes = record.notes_of(NAME);
        view.work().draw(1 + notes.len() as u64)?;
        let path = &project
            .sources()
            .file(record.file)
            .ok_or(Reason::PartUnread)?
            .path;
        let mut digest = None;
        let mut proof = None;
        for note in notes {
            let name = || {
                note.name
                    .map(|id| project.name(id))
                    .ok_or(Reason::PartUnread)
            };
            match note.kind {
                UNCERTAIN => return Err(Reason::UnknownForm),
                SOURCE => digest = Some(name()?),
                DECLARED => {
                    let key = (path.to_str().ok_or(Reason::NotText)?, name()?);
                    let value = (
                        note.line,
                        digest.ok_or(Reason::PartUnread)?,
                        note.value != 0,
                    );
                    if result.proofs.insert(key, value).is_some() {
                        return Err(Reason::UnclearLink);
                    }
                    proof = Some(key.1);
                }
                ADMISSION | IGNORED => result.entries.push(Entry {
                    path,
                    proof: proof.ok_or(Reason::PartUnread)?,
                    key: name()?,
                    line: note.line,
                }),
                _ => {}
            }
        }
    }
    Ok(result)
}

fn check_report(view: &View<'_>, head: &Inventory<'_>) -> Result<(), Reason> {
    let report = view.evidence(NAME.0)?;
    let Some([item]) = report.done.get(HONEST.0).map(Vec::as_slice) else {
        return Err(Reason::NotReported);
    };
    if !report.complete || report.left_out_of(HONEST.0).next().is_some() {
        return Err(Reason::NotReported);
    }
    view.work().draw(report.facts.len() as u64)?;
    let mut remaining = head.proofs.clone();
    for fact in report.facts_of(HONEST.0) {
        let pair = fact
            .path
            .as_deref()
            .zip(fact.name.as_deref())
            .ok_or(Reason::NotReported)?;
        let (line, hash, ignored) = remaining.remove(&pair).ok_or(Reason::UnclearLink)?;
        if fact.item != *item
            || fact.line != Some(line)
            || fact.unit.as_deref() != Some(hash)
            || fact.value.to_bits() != f64::from(u8::from(!ignored)).to_bits()
        {
            return Err(Reason::OtherTree);
        }
    }
    if !remaining.is_empty() {
        return Err(Reason::NotReported);
    }
    Ok(())
}

pub(super) fn compare(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    if !view.all_files_available() {
        return Err(Reason::PartUnread);
    }
    let head = inventory(view, view.head())?;
    if head.proofs.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    check_report(view, &head)?;
    let mut previous = Vec::new();
    for project in view.bases()? {
        let mut counts = HashMap::new();
        for old in inventory(view, project)?.entries {
            *counts
                .entry((old.path, old.proof, old.key))
                .or_insert(0_u64) += 1;
        }
        previous.push(counts);
    }
    if previous.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    out.looked(HONEST, head.proofs.len() as u64);
    for entry in head.entries {
        view.work().draw(previous.len() as u64)?;
        let key = (entry.path, entry.proof, entry.key);
        let mut old = false;
        for counts in &mut previous {
            if let Some(n) = counts.get_mut(&key).filter(|n| **n > 0) {
                *n -= 1;
                old = true;
            }
        }
        if old {
            continue;
        }
        let word = entry.key.split(' ').next().unwrap_or_default();
        let text = if word == "ignore" {
            "The proof is now ignored".to_owned()
        } else {
            format!("The proof adds {word}")
        };
        let place = Place::lines(entry.path, LineRange::one(entry.line)).named(entry.proof);
        let mut finding = Finding::new(place, text);
        finding.at_base = vec![BaseMatch::NotThere; previous.len()];
        out.finding(HONEST, finding);
    }
    Ok(())
}
