//! The row `near-copies`: a function of the change that has most of its words from another one.
//!
//! Only functions that share a run of the engine's search are compared. That finds a copy with a
//! few changed lines in time that grows with the change, and it misses short ones.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::code::{Code, Codes, unclear};
use super::growth::{Growth, WINDOW, at_base, windows};
use super::twins::{LEAST, Pair};
use super::{Open, file_gap, name_of};
use crate::engine::Project;
use crate::engine::answer::{
    Amount, BaseMatch, Finding, Gap, LineRange, Place, Reason, Sides, Value,
};
use crate::engine::facts::{ChangedFile, FileId, RowRef, SideSet};
use crate::measures::{Answers, MeasureId};

pub(super) const ROW: MeasureId = MeasureId("near-copies");

/// The lowest share, in percent, of equal words.
const EQUAL: usize = 80;

/// The function that is nearest to another one: where it is, equal words, and all words of the
/// longer one.
type Nearest = (RowRef, usize, usize);

/// What the row knows about the merge bases, and what it said.
struct Known<'a> {
    growth: Rc<[Growth]>,
    /// For each merge base the function there that each one of the head was.
    old: Vec<HashMap<RowRef, RowRef>>,
    /// The nearest functions of the files at a merge base that somebody asked for.
    nearest: BTreeMap<(usize, FileId), BTreeMap<u32, Nearest>>,
    bases: &'a [Project],
    /// Of two new functions each is near to the other. That is one thing to look at.
    said: BTreeSet<(RowRef, RowRef)>,
}

pub(super) fn answer(
    codes: &mut Codes<'_>,
    out: &mut Answers<'_>,
    open: &mut Open,
) -> Result<(), Gap> {
    let view = codes.view;
    let bases = view.bases().map_err(Gap::whole)?;
    let old = bases.iter().map(|base| {
        let pairs = base.pairs().iter();
        pairs.filter_map(|pair| pair.head.zip(pair.base)).collect()
    });
    let mut known = Known {
        growth: codes.growth().map_err(Gap::whole)?,
        old: old.collect(),
        nearest: BTreeMap::new(),
        bases,
        said: BTreeSet::new(),
    };
    open.extend(codes.hidden(view.head(), SideSet::HEAD));
    for changed in codes.changed_now(view.head()).map_err(Gap::whole)? {
        let answered = of_file(codes, changed, &mut known, (out, &mut *open));
        open.extend(
            answered
                .err()
                .map(|reason| file_gap(view, changed.0, reason)),
        );
    }
    Ok(())
}

fn of_file(
    codes: &mut Codes<'_>,
    (id, own): (FileId, &ChangedFile),
    known: &mut Known<'_>,
    (out, open): (&mut Answers<'_>, &mut Open),
) -> Result<(), Reason> {
    let head = codes.view.head();
    let nearest = nearest(codes, head, id)?;
    let code = codes.get(head, id)?;
    out.looked(ROW, code.functions.len() as u64);
    let copies = codes.copies(head, id)?;
    for &lines in copies.doubtful.iter().filter(|&&lines| own.touches(lines)) {
        // The nearest function may be at one of the places that nobody compared.
        let mut tokens = code.tokens[code.in_lines(lines)].iter();
        if tokens.any(|token| {
            token
                .function
                .is_some_and(|row| !nearest.contains_key(&row))
        }) {
            open.insert(Place::lines(&own.path, lines).gap(Reason::WorkLimit));
        }
    }
    for block in copies
        .blocks
        .iter()
        .filter(|block| own.touches(block.here.lines))
    {
        if codes.is_product(block.there.file) {
            let there = codes.get(head, block.there.file)?;
            open.extend(unclear(head, &code, block.here));
            open.extend(unclear(head, &there, block.there));
        }
    }
    for (row, near) in nearest {
        let here = RowRef { file: id, row };
        let (Some(function), Some(tokens)) = (head.function(here), code.functions.get(&row)) else {
            continue;
        };
        // An edit of a few lines can bring two old functions over the limit. That is no copy.
        let is_new = |at: &usize| own.touches(LineRange::one(code.tokens[*at].line));
        let is_copy = tokens.clone().filter(is_new).count() * 2 >= tokens.len();
        if !is_copy || !known.said.insert((here.min(near.0), here.max(near.0))) {
            continue;
        }
        let place = Place::lines(&own.path, function.lines).named(name_of(head, id, row));
        let mut finding = Finding::new(place.clone(), words(codes, head, near));
        let (part, whole) = (near.1 as u64, near.2 as u64);
        finding.sides = Sides::head(Value::exact(Amount::Share { part, whole }));
        finding.at_base = at_base(&known.growth, &shared(codes, (&code, row), near.0)?, &place);
        for (at, answer) in finding.at_base.iter_mut().enumerate() {
            if was_near(codes, known, (at, here))? {
                *answer = BaseMatch::There;
            }
        }
        out.finding(ROW, finding);
    }
    Ok(())
}

/// The windows of a function that the other one has too. One with an edit is new also in a
/// function that only moved. When the shared run goes beyond a short function, all that start in it.
fn shared(codes: &mut Codes<'_>, here: (&Code, u32), there: RowRef) -> Result<Vec<u64>, Reason> {
    let head = codes.view.head();
    let other = codes.get(head, there.file)?;
    let tokens = |code: &Code, row| code.functions.get(&row).cloned().unwrap_or_default();
    let its = windows(head, &other, &tokens(&other, there.row));
    let its: HashSet<u64> = its.into_iter().collect();
    let own = tokens(here.0, here.1);
    let mut both = windows(head, here.0, &own);
    both.retain(|hash| its.contains(hash));
    if both.is_empty() {
        both = windows(head, here.0, &(own.start..own.end + WINDOW));
    }
    Ok(both)
}

/// The function stood in the product at this merge base and was already that near to another one.
fn was_near(
    codes: &mut Codes<'_>,
    known: &mut Known<'_>,
    (at, here): (usize, RowRef),
) -> Result<bool, Reason> {
    let Some(&old) = known.old[at]
        .get(&here)
        .filter(|old| codes.is_product(old.file))
    else {
        return Ok(false);
    };
    if !known.nearest.contains_key(&(at, old.file)) {
        let found = nearest(codes, &known.bases[at], old.file)?;
        known.nearest.insert((at, old.file), found);
    }
    let found = known.nearest.get(&(at, old.file));
    Ok(found.is_some_and(|all| all.contains_key(&old.row)))
}

fn words(codes: &Codes<'_>, project: &Project, (there, ..): Nearest) -> String {
    let source = codes.view.sources().file(there.file);
    let path = source.map(|own| own.path.display().to_string());
    let line = project.function(there).map_or(0, |own| own.lines.first);
    let name = name_of(project, there.file, there.row);
    format!(
        "nearly the same words as {name} in {}:{line}",
        path.unwrap_or_default()
    )
}

/// For each function of `file` the nearest other one, when that is near enough.
fn nearest(
    codes: &mut Codes<'_>,
    project: &Project,
    file: FileId,
) -> Result<BTreeMap<u32, Nearest>, Reason> {
    let here = codes.get(project, file)?;
    let mut candidates = BTreeSet::new();
    for block in &codes.copies(project, file)?.blocks {
        if codes.is_product(block.there.file) {
            let there = codes.get(project, block.there.file)?;
            let pair = Pair {
                here: &here,
                there: &there,
            };
            let functions = pair.functions(block).into_iter();
            candidates.extend(functions.map(|(own, its)| (own, block.there.file, its)));
        }
    }
    let mut found: BTreeMap<u32, Nearest> = BTreeMap::new();
    for (own, other, its) in candidates {
        let there = codes.get(project, other)?;
        let (equal, all) = equal_words((&here, own), (&there, its));
        codes.view.work().draw(all as u64)?;
        let is_near = all >= LEAST && equal * 100 >= all * EQUAL;
        let is_nearer = |&(_, part, whole): &Nearest| equal * whole > part * all;
        if is_near && found.get(&own).is_none_or(is_nearer) {
            let row = RowRef {
                file: other,
                row: its,
            };
            found.insert(own, (row, equal, all));
        }
    }
    Ok(found)
}

/// How many words both functions have, in any order, and how many the longer one has.
fn equal_words(here: (&Code, u32), there: (&Code, u32)) -> (usize, usize) {
    let words = |(code, row): (&Code, u32)| code.functions.get(&row).cloned().unwrap_or_default();
    let (own, its) = (words(here), words(there));
    let all = own.len().max(its.len());
    if own.len().min(its.len()) * 100 < all * EQUAL {
        return (0, all);
    }
    let mut left: HashMap<&[u8], usize> = HashMap::new();
    for at in own {
        *left.entry(here.0.text(at)).or_default() += 1;
    }
    let mut equal = 0;
    for at in its {
        if let Some(count) = left.get_mut(there.0.text(at)).filter(|count| **count > 0) {
            *count -= 1;
            equal += 1;
        }
    }
    (equal, all)
}
