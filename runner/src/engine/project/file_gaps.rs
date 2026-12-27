//! The parts of a file that were not read.

use super::super::answer::{Gap, LineRange, Reason};
use super::super::facts::FileText;
use super::outline::Outline;
use super::token_facts::TokenFacts;

/// The most gaps that are kept for a file. What follows is one gap up to its end, so a file full
/// of bad bytes does not fill the memory.
const MOST: usize = 1_000;

/// The gaps of `file`, by line, and the rows of the functions that have one inside.
pub(in crate::engine) fn file_gaps(
    file: &FileText<'_>,
    facts: &TokenFacts,
    outline: &Outline,
) -> (Vec<Gap>, Vec<u32>) {
    let tokens = file.tokens;
    let mut found: Vec<(LineRange, Reason)> = Vec::new();
    let mut rows = Vec::new();
    let mut finder = outline.finder();
    let mut lines = tokens.line_reader();
    for gap in &tokens.gaps {
        let first = lines.at(gap.start);
        let last = lines.at(gap.end.saturating_sub(1).max(gap.start));
        found.push((LineRange { first, last }, gap.reason));
        // The bytes stand between two tokens. When those have one function, it is that one.
        let behind = tokens.start.partition_point(|&start| start < gap.end);
        let behind = u32::try_from(behind).unwrap_or(u32::MAX);
        let before = behind.checked_sub(1).and_then(|token| finder.row(token));
        if before.is_some() && before == finder.row(behind) {
            rows.extend(before);
        } else {
            // At the edge of a function nobody knows whose bytes these are.
            rows.extend(before);
            rows.extend(finder.row(behind));
        }
    }
    let line = |token: u32| facts.line.get(token as usize).copied();
    let last_line = line(u32::try_from(facts.line.len().saturating_sub(1)).unwrap_or(0));
    for gap in &file.tree.gaps {
        let last = gap.span.last as usize;
        let range = LineRange {
            first: line(gap.span.first).or(last_line).unwrap_or(1),
            last: if last < facts.line.len() {
                facts.last_line(tokens, last)
            } else {
                last_line.unwrap_or(1)
            },
        };
        found.push((range, gap.reason));
        rows.extend(finder.row(gap.span.first));
        rows.extend(finder.row(gap.span.last));
    }
    found.sort_unstable();
    rows.sort_unstable();
    rows.dedup();
    let gaps = joined(found, facts.lines.all);
    let gaps = gaps.into_iter().map(|(range, reason)| Gap {
        lines: Some(range),
        ..Gap::file(&file.file.path, reason)
    });
    (gaps.collect(), rows)
}

/// Gaps with one reason that touch or follow each other are one.
fn joined(found: Vec<(LineRange, Reason)>, lines: u32) -> Vec<(LineRange, Reason)> {
    let mut kept: Vec<(LineRange, Reason)> = Vec::new();
    for (range, reason) in found {
        let is_full = kept.len() == MOST;
        match kept.last_mut() {
            Some((last, why)) if *why == reason && range.first <= last.last.saturating_add(1) => {
                last.last = last.last.max(range.last);
            }
            Some((last, _)) if is_full => {
                last.last = lines.max(last.last);
                break;
            }
            _ => kept.push((range, reason)),
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_gaps_become_one_up_to_the_end() {
        let gaps = |step: u32| {
            let lines = (0..5_000).map(|line| LineRange::one(line * step + 1));
            joined(
                lines.map(|line| (line, Reason::UnknownForm)).collect(),
                9_999,
            )
        };
        assert_eq!(gaps(1).len(), 1);
        let apart = gaps(2);
        assert_eq!(apart.len(), MOST);
        assert_eq!(apart[MOST - 1].0.last, 9_999);
        assert_eq!(apart[0].0, LineRange::one(1));
    }
}
