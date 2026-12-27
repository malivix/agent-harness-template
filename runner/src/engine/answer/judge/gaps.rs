//! Finds out fast whether a gap touches a place.

use std::path::Path;
use std::sync::Arc;

use super::super::{BaseCoverage, Gap, LineRange, SideCoverage};

/// Gaps in the order of path and line, so that a question costs one search, however many gaps one
/// file has.
pub(super) struct SortedGaps<'a> {
    gaps: Vec<&'a Gap>,
    /// For each gap the last line that it or a gap before it in the same file reaches.
    reach: Vec<u32>,
}

impl<'a> SortedGaps<'a> {
    pub(super) fn new(gaps: &'a [Gap]) -> Self {
        let mut sorted: Vec<&Gap> = gaps.iter().collect();
        sorted.sort_unstable();
        let mut reach: Vec<u32> = Vec::with_capacity(sorted.len());
        for (index, gap) in sorted.iter().enumerate() {
            // A gap without lines is the whole file, and it sorts before the others.
            let own = gap.lines.map_or(u32::MAX, |lines| lines.last);
            let before = match index.checked_sub(1) {
                Some(before) if sorted[before].path == gap.path => reach[before],
                _ => 0,
            };
            reach.push(own.max(before));
        }
        Self {
            gaps: sorted,
            reach,
        }
    }

    /// True when a gap can hide a part of what stands at these lines of `path`.
    pub(super) fn touch(&self, path: Option<&Arc<Path>>, lines: Option<LineRange>) -> bool {
        let Some(first) = self.gaps.first() else {
            return false;
        };
        let Some(path) = path else {
            return true;
        };
        // A gap without a path sorts first and touches everything.
        if first.touches(path, lines) {
            return true;
        }
        let (from, to) = lines.map_or((0, u32::MAX), |lines| (lines.first, lines.last));
        let start = self.gaps.partition_point(|gap| gap.path < *path);
        let end = self.gaps.partition_point(|gap| {
            gap.path < *path || (gap.path == *path && gap.lines.is_none_or(|own| own.first <= to))
        });
        // The gaps from `start` to `end` begin early enough. One of them must reach far enough.
        start < end && self.reach[end - 1] >= from
    }
}

/// One merge base with its gaps in order.
pub(super) struct SideGaps<'a> {
    pub(super) side: &'a SideCoverage,
    pub(super) gaps: SortedGaps<'a>,
}

impl<'a> SideGaps<'a> {
    pub(super) fn of(bases: &'a BaseCoverage) -> Vec<Self> {
        match bases {
            BaseCoverage::NotNeeded | BaseCoverage::Unknown(_) => Vec::new(),
            BaseCoverage::Known(sides) => sides
                .iter()
                .map(|side| Self {
                    side,
                    gaps: SortedGaps::new(side.gaps()),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::Reason;
    use super::*;

    /// Every set of up to three small gaps in two files, against looking at each gap.
    #[test]
    fn it_says_the_same_as_a_look_at_each_gap() {
        let paths = ["", "a", "b"].map(|path| Arc::from(Path::new(path)));
        let mut choices = vec![None];
        let ranges = [(1, 1), (1, 4), (2, 3), (4, 4)];
        let ranges = ranges.map(|(first, last)| LineRange { first, last });
        for path in &paths {
            for lines in ranges.into_iter().map(Some).chain([None]) {
                choices.push(Some(Gap {
                    lines,
                    ..Gap::file(path, Reason::UnknownForm)
                }));
            }
        }
        let count = choices.len();
        for case in 0..count * count * count {
            let picked = [case % count, case / count % count, case / count / count];
            let gaps: Vec<Gap> = picked
                .iter()
                .filter_map(|&at| choices[at].clone())
                .collect();
            let sorted = SortedGaps::new(&gaps);
            for path in &paths[1..] {
                for lines in ranges.into_iter().map(Some).chain([None]) {
                    let slow = gaps.iter().any(|gap| gap.touches(path, lines));
                    assert_eq!(sorted.touch(Some(path), lines), slow, "{gaps:?} {lines:?}");
                }
            }
            assert_eq!(sorted.touch(None, None), !gaps.is_empty());
        }
    }
}
