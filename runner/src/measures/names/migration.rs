//! A move is a repeated replacement in one commit, not a trend across unrelated edits.

use std::collections::{BTreeMap, HashMap};

use crate::engine::answer::{BaseMatch, Finding, LineRange, Place, Reason};
use crate::engine::facts::{Link, NameId, PathClass, RowRef, SourceLanguage, TokenKind, Tokens};
use crate::engine::{Fuel, Patch, Project, Work, tokens};
use crate::measures::{Answers, MeasureId, View, changed};

pub(super) const ROW: MeasureId = MeasureId("half-finished-move");

/// The changed part of a hunk may not be a whole statement. Count only
/// name-and-parenthesis pairs outside comments, literals and declarations.
fn names<'a>(
    language: SourceLanguage,
    text: &'a str,
    into: &mut Tokens,
) -> Result<Vec<&'a str>, Reason> {
    let bytes = text.as_bytes();
    tokens(language, bytes, &mut Fuel::for_text(bytes.len()), into)?;
    let mut names = Vec::new();
    for (at, kind) in (0u32..).zip(&into.kind) {
        if *kind != TokenKind::Name || into.text(at + 1, bytes) != b"(" {
            continue;
        }
        if at > 0
            && matches!(
                into.text(at - 1, bytes),
                b"fn" | b"def" | b"func" | b"function" | b"class"
            )
        {
            continue;
        }
        let name =
            std::str::from_utf8(into.text(at, bytes)).map_err(|_error| Reason::UnknownForm)?;
        names.push(name);
    }
    Ok(names)
}

type Key = (SourceLanguage, NameId);
type Pair = (SourceLanguage, String, String);

#[derive(Default)]
struct Moves {
    latest: BTreeMap<Pair, usize>,
    scratch: Tokens,
}

impl Moves {
    fn record(&mut self, work: &Work, at: usize, patch: &Patch) -> Result<(), Reason> {
        let mut counts = HashMap::<_, usize>::new();
        for (path, old, new) in patch {
            work.draw(1 + (old.len() + new.len()) as u64)?;
            let Some(lang) = SourceLanguage::of(path) else {
                continue;
            };
            let removed = names(lang, old, &mut self.scratch)?;
            let added = names(lang, new, &mut self.scratch)?;
            if removed.len() != added.len() {
                continue;
            }
            for (a, b) in removed.into_iter().zip(added) {
                if a == b {
                    continue;
                }
                let count = counts.entry((lang, a, b)).or_default();
                *count += 1;
                if *count == 3 {
                    let latest = self
                        .latest
                        .entry((lang, a.to_owned(), b.to_owned()))
                        .or_insert(at);
                    *latest = (*latest).min(at);
                }
            }
        }
        Ok(())
    }

    fn active(&self, head: &Project) -> HashMap<Key, &str> {
        let mut targets = HashMap::new();
        for ((lang, a, b), &at) in &self.latest {
            if self
                .latest
                .get(&(*lang, b.clone(), a.clone()))
                .is_some_and(|&other| other <= at)
            {
                continue;
            }
            if let Some(old) = head.find(a) {
                let best = targets.entry((*lang, old)).or_insert((at, b.as_str()));
                *best = (*best).min((at, b));
            }
        }
        targets
            .into_iter()
            .map(|(key, (_, to))| (key, to))
            .collect()
    }
}

/// Keep counts across all changed files so moving a call does not revive it.
fn calls(
    view: &View<'_>,
    side: &Project,
    mut take: impl FnMut(Key, RowRef, u32) -> Result<(), Reason>,
) -> Result<(), Reason> {
    for (file, record) in changed::changed(view, side) {
        if file.class != PathClass::Product {
            continue;
        }
        view.work().draw(1 + record.calls.len() as u64)?;
        for (row, call) in (0..).zip(&record.calls) {
            if let Some(&name) = call.callee.of(&record.callee_names).last() {
                take(
                    (record.language, name),
                    RowRef {
                        file: record.file,
                        row,
                    },
                    call.line,
                )?;
            }
        }
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    out.looked(ROW, 0);
    let bases = view.bases()?;
    let head = view.head();
    let mut moves = Moves::default();
    view.patches(&mut |at, patch| moves.record(view.work(), at, patch))?;
    let active = moves.active(head);
    let mut before = HashMap::<Key, usize>::new();
    for base in bases {
        let mut counts = HashMap::<Key, usize>::new();
        calls(view, base, |key, _, _| {
            let n = counts.entry(key).or_default();
            *n += 1;
            let count = before.entry(key).or_default();
            *count = (*count).max(*n);
            Ok(())
        })?;
    }
    let links = head.links(view.work())?;
    let mut candidates = Vec::new();
    calls(view, head, |key, site, line| {
        out.looked(ROW, 1);
        let Some(&to) = active.get(&key) else {
            return Ok(());
        };
        let file = view.sources().file(site.file).ok_or(Reason::PartUnread)?;
        let range = LineRange::one(line);
        if changed::change_of(view.sources(), &file.path)
            .is_some_and(|change| change.touches(range))
        {
            candidates.push((key, site, Place::lines(&file.path, range), to));
        } else if let Some(n) = before.get_mut(&key) {
            *n = n.saturating_sub(1);
        }
        Ok(())
    })?;
    for (key, site, place, to) in candidates {
        if let Some(n) = before.get_mut(&key).filter(|n| **n > 0) {
            *n -= 1;
            continue;
        }
        if !matches!(links.target(site), Link::Certain(_)) {
            out.unknown(ROW, place.gap(Reason::UnclearLink));
            continue;
        }
        let name = head.name(key.1);
        let mut finding = Finding::new(
            place.named(name),
            format!("new call of {name} after repeated moves to {to}"),
        );
        finding.at_base = vec![BaseMatch::NotThere; bases.len()];
        out.finding(ROW, finding);
    }
    // Only the links of additional calls can change this comparison. Every
    // old spelling already counted against the new calls, even if unresolved.
    if complete(view, head, bases)? {
        out.weighed(ROW);
    }
    Ok(())
}

fn complete(view: &View<'_>, head: &Project, bases: &[Project]) -> Result<bool, Reason> {
    if view.list_gaps().next().is_some()
        || !view.unread_files().is_empty()
        || !view.sources().modules.is_empty()
    {
        return Ok(false);
    }
    for side in std::iter::once(head).chain(bases) {
        view.work().draw(1 + side.records().len() as u64)?;
        if !side.settings().gaps.is_empty() || side.records().iter().any(|r| !r.gaps.is_empty()) {
            return Ok(false);
        }
        side.links(view.work())?;
    }
    Ok(true)
}
