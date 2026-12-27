//! The row `copy-left-behind`: the change edits one of two copies, and the same lines still stand
//! in the other one. Two copies in one file stand before the same eyes, so they are not reported.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use super::code::{Code, Codes, unclear};
use super::edits::{Edit, edits, line_now, within};
use super::twins::{Pair, Twin};
use super::{Open, file_gap, name_of};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Reason, Sides, Value};
use crate::engine::facts::{ChangedFile, FileId, SideSet};
use crate::engine::{CopyBlock, Project};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("copy-left-behind");

/// How many lines around an edit have to be the same too, as in a patch. With fewer an edit fits
/// behind every `}`.
const CONTEXT: usize = 3;

/// A changed file at the first merge base and now.
struct Changed<'a> {
    file: &'a ChangedFile,
    old: FileId,
    new: FileId,
    edits: Vec<Edit>,
}

/// The first merge base, and the changed files by their old version.
#[derive(Clone, Copy)]
struct Before<'a> {
    base: &'a Project,
    changed: &'a BTreeMap<FileId, Changed<'a>>,
}

/// The places that still have the old text of one edited function: file, function and lines.
type Left = BTreeMap<(FileId, u32), LineRange>;

pub(super) fn answer(
    codes: &mut Codes<'_>,
    out: &mut Answers<'_>,
    open: &mut Open,
) -> Result<(), Gap> {
    let view = codes.view;
    // The lines of the change are those against the first one.
    let bases = view.bases().map_err(Gap::whole)?;
    let base = bases.first().ok_or(Gap::whole(Reason::NoMergeBase))?;
    open.extend(codes.hidden(base, SideSet::base(0)));
    let changed = &changed_files(view)?;
    let before = Before { base, changed };
    let asked = changed.values();
    let asked = asked.filter(|own| codes.is_product(own.old) && base.record(own.old).is_some());
    let asked: Vec<&Changed<'_>> = asked.collect();
    out.looked(ROW, asked.len() as u64);
    let files: Vec<FileId> = asked.iter().map(|own| own.old).collect();
    codes.search(base, &files).map_err(Gap::whole)?;
    // One place can be the copy of two edited functions. It is one thing to look at.
    let mut seen = HashSet::new();
    for own in asked {
        let copies = codes.copies(base, own.old).map_err(Gap::whole)?;
        match doubtful(codes, base, own, &copies.doubtful) {
            Ok(lines) => open.extend(lines.into_iter().map(|lines| {
                let place = Place::lines(&own.file.path, lines);
                place.gap(Reason::WorkLimit)
            })),
            Err(gap) => _ = open.insert(gap),
        }
        let mut left = BTreeMap::new();
        for block in &copies.blocks {
            let is_edited = !within(&own.edits, block.here.lines).is_empty();
            if is_edited && block.there.file != own.old && codes.is_product(block.there.file) {
                // A file that cannot be read hides only its own copies.
                let compared = compare(codes, before, (own, block), &mut left, open);
                open.extend(compared.err());
            }
        }
        for (function, (lines, mut places)) in left {
            places.retain(|&place, there| seen.insert((place, there.first)));
            report(codes, base, (own, function, lines, &places), out);
        }
    }
    Ok(())
}

/// Adds the functions of one block that miss an edit.
fn compare(
    codes: &mut Codes<'_>,
    before: Before<'_>,
    (own, block): (&Changed<'_>, &CopyBlock),
    left: &mut BTreeMap<u32, (LineRange, Left)>,
    open: &mut Open,
) -> Result<(), Gap> {
    let mut read = |file| {
        let code = codes.get(before.base, file);
        code.map_err(|reason| file_gap(codes.view, file, reason))
    };
    let (here, there) = (read(own.old)?, read(block.there.file)?);
    let sides = [(&*here, block.here), (&*there, block.there)];
    let gaps = sides.map(|(code, place)| unclear(before.base, code, place));
    open.extend(gaps.into_iter().flatten());
    let pair = Pair {
        here: &here,
        there: &there,
    };
    for twin in pair.twins(block, |_| true) {
        let function = here.tokens[twin.here].function;
        let Some(functions) = function.zip(there.tokens[twin.there].function) else {
            continue;
        };
        if let Some([edited, missed]) = missed(codes, before, (pair, &twin, functions), own)? {
            let (_, places) = left.entry(functions.0).or_insert((edited, Left::new()));
            places.entry((there.file, functions.1)).or_insert(missed);
        }
    }
    Ok(())
}

/// The lines with an edit of a function whose text stands at too many places to compare them all.
fn doubtful(
    codes: &mut Codes<'_>,
    base: &Project,
    changed: &Changed<'_>,
    all: &[LineRange],
) -> Result<Vec<LineRange>, Gap> {
    let mut found = all.to_vec();
    found.retain(|&lines| !within(&changed.edits, lines).is_empty());
    if found.is_empty() {
        return Ok(found);
    }
    let view = codes.view;
    let gap = |reason| file_gap(view, changed.new, reason);
    let old = codes.get(base, changed.old).map_err(gap)?;
    let now = codes.get(view.head(), changed.new).map_err(gap)?;
    let in_function = |edit: &Edit| {
        let token = old.tokens.get(positions(&old, &edit.old).start);
        token.is_some_and(|own| own.function.is_some())
    };
    found.retain(|&lines| {
        let mut edits = within(&changed.edits, lines).iter();
        edits.any(|edit| in_function(edit) && is_other_code((&old, &now), edit))
    });
    Ok(found)
}

/// The changed files that stand on both sides.
fn changed_files<'a>(view: &View<'a>) -> Result<BTreeMap<FileId, Changed<'a>>, Gap> {
    let files = &view.change().map_err(Gap::whole)?.files;
    let sources = &view.sources().files;
    let find = |path: &std::path::Path, side| {
        let start = sources.partition_point(|own| &*own.path < path);
        let mut same = sources[start..].iter().zip(start..);
        let found = same.find(|(own, _)| &*own.path != path || own.side.has(side));
        let (_, at) = found.filter(|(own, _)| &*own.path == path)?;
        u32::try_from(at).ok().map(FileId)
    };
    let both = files.iter().filter_map(|file| {
        let old = find(
            file.old_path.as_ref().unwrap_or(&file.path),
            SideSet::base(0),
        )?;
        let new = find(&file.path, SideSet::HEAD)?;
        let edits = edits(file);
        Some((
            old,
            Changed {
                file,
                old,
                new,
                edits,
            },
        ))
    });
    Ok(both.collect())
}

/// The first edit in this copy that fits the other one word by word and is not there: its lines
/// here at the base, and the lines there now.
fn missed(
    codes: &mut Codes<'_>,
    before: Before<'_>,
    (pair, twin, functions): (Pair<'_>, &Twin, (u32, u32)),
    changed: &Changed<'_>,
) -> Result<Option<[LineRange; 2]>, Gap> {
    let own = within(&changed.edits, pair.here.lines(twin.here, twin.length));
    if own.is_empty() {
        return Ok(None);
    }
    let removed = own.iter().map(|edit| positions(pair.here, &edit.old).len());
    // A copy that is mostly gone was replaced or moved, and not repaired.
    if removed.sum::<usize>() * 2 > twin.length {
        return Ok(None);
    }
    let gap = |reason| file_gap(codes.view, changed.new, reason);
    let now = codes.get(codes.view.head(), changed.new).map_err(gap)?;
    let names = [
        name_of(before.base, pair.here.file, functions.0).as_bytes(),
        name_of(before.base, pair.there.file, functions.1).as_bytes(),
    ];
    for edit in own {
        let Some(around) = around(pair.here, twin, edit) else {
            continue;
        };
        let edited = positions(pair.here, &edit.old);
        // Each copy has its own name, which stands in the lines around an edit at its start.
        let fits = |at: usize| {
            let there = twin.there + (at - twin.here);
            let both = [pair.here.text(at), pair.there.text(there)];
            both[0] == both[1] || (both == names && !edited.contains(&at))
        };
        if !is_other_code((pair.here, &now), edit)
            || leaves_function((pair.here, &now), edit)
            || !around.clone().all(fits)
        {
            continue;
        }
        let start = twin.there + (around.start - twin.here);
        if let Some(there) = lines_there(codes, before, pair.there, start..start + around.len())? {
            let here = pair.here.lines(around.start, around.len());
            return Ok(Some([here, there]));
        }
    }
    Ok(None)
}

fn positions(code: &Code, lines: &Range<u32>) -> Range<usize> {
    code.in_lines(LineRange {
        first: lines.start,
        last: lines.end.saturating_sub(1),
    })
}

/// The edited tokens with the lines around them, up to the ends of the function. `None` when they
/// leave the copy: the same edit does not fit there.
fn around(code: &Code, twin: &Twin, edit: &Edit) -> Option<Range<usize>> {
    let mut around = positions(code, &edit.old);
    let function = code.tokens.get(twin.here)?.function;
    let line = |at: usize| {
        let token = code.tokens.get(at)?;
        (token.function == function).then(|| code.in_lines(LineRange::one(token.line)))
    };
    for _ in 0..CONTEXT {
        let before = around.start.checked_sub(1).and_then(line);
        around.start = before.map_or(around.start, |own| own.start);
        around.end = line(around.end).map_or(around.end, |own| own.end);
    }
    let is_inside = around.start >= twin.here && around.end <= twin.here + twin.length;
    (is_inside && !around.is_empty()).then_some(around)
}

/// The new lines close more than they open: they end the function and start the next one. A diff
/// shows a new function behind this one that way.
fn leaves_function((old, new): (&Code, &Code), edit: &Edit) -> bool {
    if !positions(old, &edit.old).is_empty() {
        return false;
    }
    let mut open = 0_i64;
    positions(new, &edit.new).any(|at| {
        open += match new.text(at) {
            b"(" | b"[" | b"{" => 1,
            b")" | b"]" | b"}" => -1,
            _ => 0,
        };
        open < 0
    })
}

/// The edit changes a token and not only spaces or comments.
fn is_other_code((old, new): (&Code, &Code), edit: &Edit) -> bool {
    let (before, now) = (positions(old, &edit.old), positions(new, &edit.new));
    before.len() != now.len() || before.zip(now).any(|(a, b)| old.text(a) != new.text(b))
}

/// The lines where these tokens of the other copy stand now. `None` when they are gone or not the
/// same any more.
fn lines_there(
    codes: &mut Codes<'_>,
    before: Before<'_>,
    there: &Code,
    tokens: Range<usize>,
) -> Result<Option<LineRange>, Gap> {
    let view = codes.view;
    let lines = there.lines(tokens.start, tokens.len());
    let source = view.sources().file(there.file);
    if source.is_some_and(|own| own.side.has(SideSet::HEAD)) {
        return Ok(Some(lines));
    }
    let Some(changed) = before.changed.get(&there.file) else {
        return Ok(None);
    };
    let gap = |reason| file_gap(view, changed.new, reason);
    let now = codes.get(view.head(), changed.new).map_err(gap)?;
    let line_start = |code: &Code, line| code.in_lines(LineRange::one(line)).start;
    let before_it = tokens.start - line_start(there, lines.first);
    let start = line_start(&now, line_now(&changed.edits, lines.first)) + before_it;
    let is_same = (start..)
        .zip(tokens.clone())
        .all(|(new, old)| now.text(new) == there.text(old));
    Ok(is_same.then(|| now.lines(start, tokens.len())))
}

fn report(
    codes: &Codes<'_>,
    base: &Project,
    (changed, function, lines, places): (&Changed<'_>, u32, LineRange, &Left),
    out: &mut Answers<'_>,
) {
    let sources = codes.view.sources();
    let mut all = places.iter();
    let Some((&(file, its), &there)) = all.next() else {
        return;
    };
    let place = sources.file(file);
    let place = place.map_or_else(Place::project, |own| Place::lines(&own.path, there));
    let place = place.named(name_of(base, file, its));
    let more = all.len();
    let more = if more == 0 {
        String::new()
    } else {
        format!(", and {more} more places")
    };
    let text = format!(
        "still has the old lines that the change edits in its copy {} {} (old line {}){more}",
        changed.file.path.display(),
        name_of(base, changed.old, function),
        lines.first,
    );
    let mut finding = Finding::new(place.clone(), text);
    finding.sides = Sides::head(Value::count(places.len() as u64));
    let count = codes.view.bases().map_or(0, <[Project]>::len);
    // Against another merge base nobody compared the lines.
    let of_base = |at| {
        if at == 0 {
            BaseMatch::NotThere
        } else if sources
            .file(changed.new)
            .is_some_and(|own| own.side.has(SideSet::base(at)))
        {
            BaseMatch::There
        } else {
            BaseMatch::NotKnown(place.gap(Reason::TooManyBases))
        }
    };
    finding.at_base = (0..count).map(of_base).collect();
    out.finding(ROW, finding);
}
