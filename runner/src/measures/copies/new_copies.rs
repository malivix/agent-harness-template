//! The row `new-copies`: code that the change wrote and that the project holds a second time.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use super::code::{Code, Codes, LINES, unclear};
use super::growth::{Growth, at_base, windows};
use super::twins::{Pair, Twin};
use super::{Open, file_gap, name_of};
use crate::engine::answer::{Finding, Gap, LineRange, Place, Reason, Sides, Value};
use crate::engine::facts::{ChangedFile, RowRef, SideSet};
use crate::engine::{CopyBlock, Work};
use crate::measures::{Answers, MeasureId};

pub(super) const ROW: MeasureId = MeasureId("new-copies");

/// How many old lines between two new ones count as new. Git keeps a line that both versions
/// share, such as `}`, when a copy replaces other code.
const GAP: u32 = 3;

pub(super) fn answer(
    codes: &mut Codes<'_>,
    out: &mut Answers<'_>,
    open: &mut Open,
) -> Result<(), Gap> {
    let view = codes.view;
    let head = view.head();
    let growth = codes.growth().map_err(Gap::whole)?;
    open.extend(codes.hidden(head, SideSet::HEAD));
    let changes = view.change().map_err(Gap::whole)?;
    let changed: HashMap<_, &ChangedFile> =
        changes.files.iter().map(|own| (&own.path, own)).collect();
    let asked = codes.changed_now(head).map_err(Gap::whole)?;
    out.looked(ROW, asked.len() as u64);
    // Of two new functions each repeats the other. That is one thing to look at.
    let mut said = BTreeSet::new();
    for (id, own) in asked {
        let copies = codes.copies(head, id).map_err(Gap::whole)?;
        for &lines in copies.doubtful.iter().filter(|&&lines| own.touches(lines)) {
            open.insert(Place::lines(&own.path, lines).gap(Reason::WorkLimit));
        }
        let mut listed: Vec<New> = Vec::new();
        for block in copies
            .blocks
            .iter()
            .filter(|block| own.touches(block.here.lines))
        {
            let other = view.sources().file(block.there.file);
            let other = other.and_then(|file| changed.get(&file.path)).copied();
            match add(codes, block, (own, other), &mut listed) {
                Ok(gaps) => open.extend(gaps),
                Err(reason) => _ = open.insert(file_gap(view, id, reason)),
            }
        }
        listed.retain(|new| {
            let [here, there] = new.functions;
            let is_first = !said.contains(&(there, here));
            if is_first {
                said.insert((here, there));
            }
            is_first
        });
        for new in one_each(listed, view.work()).map_err(Gap::whole)? {
            report(codes, own, &new, (&growth, out));
        }
    }
    Ok(())
}

/// A copy that the change wrote.
struct New {
    here: Rc<Code>,
    twin: Twin,
    /// The one that repeats and the one that is repeated.
    functions: [RowRef; 2],
    same: usize,
    lines: [LineRange; 2],
    /// Other places that hold it too.
    more: usize,
}

fn add(
    codes: &mut Codes<'_>,
    block: &CopyBlock,
    (own, other): (&ChangedFile, Option<&ChangedFile>),
    into: &mut Vec<New>,
) -> Result<Vec<Gap>, Reason> {
    if !codes.is_product(block.there.file) {
        return Ok(Vec::new());
    }
    let head = codes.view.head();
    let here = codes.get(head, block.here.file)?;
    let there = codes.get(head, block.there.file)?;
    // A gap counts only in a copy of old code. Else one edit in two old copies looks new.
    let is_edited = other.is_some_and(|other| other.touches(block.there.lines));
    let gap = if is_edited { 0 } else { GAP };
    let is_wanted = |at: usize| is_written(own, here.tokens[at].line, gap);
    let pair = Pair {
        here: &here,
        there: &there,
    };
    for twin in pair.twins(block, is_wanted) {
        let lines = [
            here.lines(twin.here, twin.length),
            there.lines(twin.there, twin.length),
        ];
        let is_long = lines[0].last - lines[0].first + 1 >= LINES;
        let function = here.tokens[twin.here].function.filter(|_| is_long);
        let Some(functions) = function.zip(there.tokens[twin.there].function) else {
            continue;
        };
        into.push(New {
            here: Rc::clone(&here),
            twin,
            functions: [(here.file, functions.0), (there.file, functions.1)]
                .map(|(file, row)| RowRef { file, row }),
            same: pair.same_names(&twin),
            lines,
            more: 0,
        });
    }
    let places = [(&here, block.here), (&there, block.there)];
    let unclear = places.map(|(code, place)| unclear(head, code, place));
    Ok(unclear.into_iter().flatten().collect())
}

/// The change wrote the line, or lines on both sides of it with at most `gap` old ones between.
fn is_written(file: &ChangedFile, line: u32, gap: u32) -> bool {
    let next = file.added.partition_point(|range| range.last < line);
    let after = file.added.get(next);
    if after.is_some_and(|range| range.first <= line) {
        return true;
    }
    let before = next.checked_sub(1).and_then(|at| file.added.get(at));
    before
        .zip(after)
        .is_some_and(|(one, two)| two.first - one.last - 1 <= gap)
}

/// Each written text once. Of two that share more than half, the one with more equal names stays.
fn one_each(mut all: Vec<New>, work: &Work) -> Result<Vec<New>, Reason> {
    all.sort_by_key(|own| {
        (
            std::cmp::Reverse(own.same),
            own.functions[1].file,
            own.twin.here,
        )
    });
    let mut kept: Vec<New> = Vec::new();
    for new in all {
        work.draw(kept.len() as u64 + 1)?;
        let shares = |own: &&mut New| {
            let start = own.twin.here.max(new.twin.here);
            let end = (own.twin.here + own.twin.length).min(new.twin.here + new.twin.length);
            end.saturating_sub(start) * 2 > new.twin.length
        };
        match kept.iter_mut().find(shares) {
            Some(own) => own.more += 1,
            None => kept.push(new),
        }
    }
    Ok(kept)
}

fn report(
    codes: &Codes<'_>,
    own: &ChangedFile,
    new: &New,
    (growth, out): (&[Growth], &mut Answers<'_>),
) {
    let head = codes.view.head();
    let tokens = new.twin.here..new.twin.here + new.twin.length;
    let [here, there] = new.lines;
    let [function, other] = new.functions;
    let function = name_of(head, function.file, function.row);
    let place = Place::lines(&own.path, here).named(function);
    let other = codes.view.sources().file(other.file);
    let path = other.map_or_else(String::new, |file| file.path.display().to_string());
    let more = if new.more == 0 {
        ""
    } else {
        ", also elsewhere"
    };
    let text = format!("repeats {path}:{}-{}{more}", there.first, there.last);
    let mut finding = Finding::new(place.clone(), text);
    finding.sides = Sides::head(Value::count(u64::from(here.last - here.first + 1)));
    finding.at_base = at_base(growth, &windows(head, &new.here, &tokens), &place);
    out.finding(ROW, finding);
}
