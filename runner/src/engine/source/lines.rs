//! Which lines two texts do not share.
//!
//! The ranges come from the texts and not from `git diff`, because an attribute such as `-diff`
//! turns its line numbers off.

use std::collections::HashMap;

use crate::engine::Fuel;
use crate::engine::answer::LineRange;

/// The most lines that may differ for an exact answer. The rows that lead back take
/// `EDITS * EDITS / 2` numbers, 8 MB.
const EDITS: i32 = 2_000;

/// Steps for the comparison of two texts: for each line, and for any two texts.
const STEPS: (u64, u64) = (16, 4_000_000);

/// So many bytes at the start decide whether a file is text, as in Git.
const TEXT_BYTES: usize = 8_000;

/// How the line of a Git LFS pointer starts. The file itself is elsewhere.
const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/";

/// The lines of each text that the other one does not have, rising.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Lines {
    pub(super) added: Vec<LineRange>,
    pub(super) removed: Vec<LineRange>,
}

/// True for bytes with lines: no zero byte near the start, and no pointer to other content.
pub(super) fn is_text(bytes: &[u8]) -> bool {
    !is_pointer(bytes) && !bytes[..bytes.len().min(TEXT_BYTES)].contains(&0)
}

/// True for the text that Git LFS puts in the place of a file.
pub(super) fn is_pointer(bytes: &[u8]) -> bool {
    bytes.starts_with(POINTER)
}

/// What a Git LFS pointer says behind `key` about the content that it stands for.
pub(super) fn pointed<'a>(pointer: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let mut lines = pointer.split(|byte| *byte == b'\n');
    let value = lines.find_map(|line| line.strip_prefix(key))?;
    Some(value.trim_ascii_end())
}

/// All lines of a text. Without a text the range has no end, so every place counts as changed:
/// what nobody compared must not read as untouched.
pub(super) fn all(text: Option<&[u8]>) -> Vec<LineRange> {
    let last = match text.filter(|text| is_text(text)) {
        Some(text) => number(split(text).count()),
        None => u32::MAX,
    };
    let range = LineRange { first: 1, last };
    (last > 0).then_some(range).into_iter().collect()
}

/// Compares two texts. `None` when all lines are the same. CR LF equals LF.
///
/// When the texts differ in too many places, each line that could be a changed one is given.
pub(super) fn compare(old: &[u8], new: &[u8]) -> Option<Lines> {
    if old == new {
        return None;
    }
    let mut numbers = HashMap::new();
    let old = numbered(old, &mut numbers);
    let new = numbered(new, &mut numbers);
    let same_start = equal(old.iter(), new.iter());
    let (old_rest, new_rest) = (&old[same_start..], &new[same_start..]);
    let same_end = equal(old_rest.iter().rev(), new_rest.iter().rev());
    let old_rest = &old_rest[..old_rest.len() - same_end];
    let new_rest = &new_rest[..new_rest.len() - same_end];
    if old_rest.is_empty() && new_rest.is_empty() {
        return None;
    }
    // A line that the other text does not have at all is changed. Without those lines the rest is
    // short, and its answer is as exact as before.
    let mut in_text = vec![0_u8; numbers.len()];
    for (text, side) in [(old_rest, 1), (new_rest, 2)] {
        for line in text {
            in_text[*line as usize] |= side;
        }
    }
    let shared = |text: &[u32]| -> Vec<(usize, u32)> {
        let lines = text.iter().copied().enumerate();
        lines
            .filter(|(_, line)| in_text[*line as usize] == 3)
            .collect()
    };
    let (old_shared, new_shared) = (shared(old_rest), shared(new_rest));
    let mut old_same = vec![false; old_rest.len()];
    let mut new_same = vec![false; new_rest.len()];
    for (old_place, new_place) in pairs(&old_shared, &new_shared) {
        old_same[old_shared[old_place].0] = true;
        new_same[new_shared[new_place].0] = true;
    }
    Some(Lines {
        added: ranges(&new_same, same_start),
        removed: ranges(&old_same, same_start),
    })
}

/// The lines without their ends. A last line without an end is not the same as one with it.
fn split(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split_inclusive(|byte| *byte == b'\n')
}

/// Each line as a number: the same one for equal lines.
fn numbered<'a>(text: &'a [u8], numbers: &mut HashMap<(&'a [u8], bool), u32>) -> Vec<u32> {
    let line = |line: &'a [u8]| {
        let key = match line.strip_suffix(b"\n") {
            Some(line) => (line.strip_suffix(b"\r").unwrap_or(line), true),
            None => (line, false),
        };
        let next = number(numbers.len());
        *numbers.entry(key).or_insert(next)
    };
    split(text).map(line).collect()
}

fn equal<'a>(old: impl Iterator<Item = &'a u32>, new: impl Iterator<Item = &'a u32>) -> usize {
    old.zip(new).take_while(|(old, new)| old == new).count()
}

/// A count of lines. A text has at most 8 MiB, so it fits.
fn number(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The places that are not the same, as lines that count from 1 after `before` others.
fn ranges(same: &[bool], before: usize) -> Vec<LineRange> {
    let mut ranges: Vec<LineRange> = Vec::new();
    let mut place = before;
    for part in same.chunk_by(|a, b| a == b) {
        if !part[0] {
            ranges.push(LineRange {
                first: number(place + 1),
                last: number(place + part.len()),
            });
        }
        place += part.len();
    }
    ranges
}

/// Pairs of equal lines, as many as possible, both sides rising: the algorithm of Myers. Empty
/// when it takes too many steps.
fn pairs(old: &[(usize, u32)], new: &[(usize, u32)]) -> Vec<(usize, usize)> {
    let lines = (old.len() + new.len()) as u64;
    let mut fuel = Fuel::new(lines.saturating_mul(STEPS.0).saturating_add(STEPS.1));
    let grid = Grid { old, new };
    grid.search(&mut fuel)
        .map_or_else(Vec::new, |rows| grid.way_back(&rows))
}

/// Paths through a grid of old lines (`x`) and new lines (`y`). A diagonal is `x - y`.
struct Grid<'a> {
    old: &'a [(usize, u32)],
    new: &'a [(usize, u32)],
}

/// For each number of edits the furthest `x` on each second diagonal, -1 where none is reached.
/// Row `d` has `d + 1` places and starts at `d * (d + 1) / 2`.
struct Rows(Vec<i32>);

impl Rows {
    fn at(&self, edits: i32, diagonal: i32) -> i32 {
        if edits < 0 || diagonal.abs() > edits {
            return -1;
        }
        let place = edits * (edits + 1) / 2 + i32::midpoint(diagonal, edits);
        usize::try_from(place)
            .ok()
            .and_then(|place| self.0.get(place))
            .map_or(-1, |x| *x)
    }
}

impl Grid<'_> {
    fn size(&self) -> (i32, i32) {
        let size = |lines: &[(usize, u32)]| i32::try_from(lines.len()).unwrap_or(i32::MAX);
        (size(self.old), size(self.new))
    }

    /// The best step onto `diagonal` with one edit more than `edits`: the `x` after it, and
    /// whether it took a new line. -1 when there is none.
    fn step(&self, rows: &Rows, edits: i32, diagonal: i32) -> (i32, bool) {
        let (width, height) = self.size();
        let (left, above) = (rows.at(edits, diagonal - 1), rows.at(edits, diagonal + 1));
        let over = if (0..width).contains(&left) {
            left + 1
        } else {
            -1
        };
        let down = if above >= 0 && above - diagonal <= height {
            above
        } else {
            -1
        };
        if down >= over {
            (down, true)
        } else {
            (over, false)
        }
    }

    /// How many equal lines follow after `x` old lines on `diagonal`.
    fn run(&self, x: i32, diagonal: i32) -> i32 {
        let rest = |lines: &'_ [(usize, u32)], from: i32| {
            usize::try_from(from).map_or(lines.len(), |from| from.min(lines.len()))
        };
        let old = &self.old[rest(self.old, x)..];
        let new = &self.new[rest(self.new, x - diagonal)..];
        let same = old.iter().zip(new).take_while(|(old, new)| old.1 == new.1);
        i32::try_from(same.count()).unwrap_or(0)
    }

    /// Goes on with one edit more at a time until the end is reached.
    fn search(&self, fuel: &mut Fuel) -> Option<Rows> {
        let (width, height) = self.size();
        let mut rows = Rows(Vec::new());
        for edits in 0..=EDITS {
            fuel.draw(u64::from(edits.unsigned_abs()) + 1).ok()?;
            for diagonal in (-edits..=edits).step_by(2) {
                let start = if edits == 0 {
                    0
                } else {
                    self.step(&rows, edits - 1, diagonal).0
                };
                if start < 0 {
                    rows.0.push(-1);
                    continue;
                }
                let run = self.run(start, diagonal);
                fuel.draw(u64::from(run.unsigned_abs())).ok()?;
                rows.0.push(start + run);
                if diagonal == width - height && start + run == width {
                    return Some(rows);
                }
            }
        }
        None
    }

    /// The equal lines on the way that [`Grid::search`] found, from its end to its start.
    fn way_back(&self, rows: &Rows) -> Vec<(usize, usize)> {
        let (mut x, height) = self.size();
        let mut diagonal = x - height;
        let mut edits = diagonal.abs();
        while edits <= EDITS && rows.at(edits, diagonal) != x {
            edits += 2;
        }
        let mut pairs = Vec::new();
        while edits >= 0 {
            let (start, is_down) = if edits == 0 {
                (0, false)
            } else {
                self.step(rows, edits - 1, diagonal)
            };
            for old in (start..x).rev() {
                pairs.extend(
                    usize::try_from(old)
                        .ok()
                        .zip(usize::try_from(old - diagonal).ok()),
                );
            }
            (x, diagonal) = if is_down {
                (start, diagonal + 1)
            } else {
                (start - 1, diagonal - 1)
            };
            edits -= 1;
        }
        pairs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Random;

    fn range(first: u32, last: u32) -> LineRange {
        LineRange { first, last }
    }

    #[test]
    fn the_lines_of_a_small_edit() {
        let old = b"a\nb\nc\nd\n";
        let found = compare(old, b"a\nx\ny\nc\nd\ne\n").unwrap();
        assert_eq!(found.added, [range(2, 3), range(6, 6)]);
        assert_eq!(found.removed, [range(2, 2)]);
        let gone = compare(old, b"").unwrap();
        assert_eq!((gone.added, gone.removed), (vec![], vec![range(1, 4)]));
        assert_eq!(compare(b"", b"a").unwrap().added, [range(1, 1)]);
    }

    #[test]
    fn a_windows_checkout_equals_the_copy_of_git() {
        assert_eq!(compare(b"a\nb\n", b"a\r\nb\r\n"), None);
        assert_eq!(compare(b"a\nb\n", b"a\nb\n"), None);
        let end = compare(b"a\nb\n", b"a\nb").unwrap();
        assert_eq!(
            (end.added, end.removed),
            (vec![range(2, 2)], vec![range(2, 2)])
        );
        let lone = compare(b"a\rb\n", b"a\nb\n");
        assert!(lone.is_some(), "a lone CR ends no line");
    }

    #[test]
    fn what_was_not_compared_counts_as_changed_everywhere() {
        assert_eq!(all(None), [range(1, u32::MAX)]);
        assert_eq!(all(Some(b"a\0b")), [range(1, u32::MAX)]);
        assert_eq!(
            all(Some(b"version https://git-lfs.github.com/spec/v1\n")),
            all(None)
        );
        assert_eq!(all(Some(b"a\nb")), [range(1, 2)]);
        assert_eq!(all(Some(b"")), []);
    }

    /// The most lines that two texts share, by the plain table.
    fn most(old: &[u8], new: &[u8]) -> usize {
        let mut table = vec![vec![0_usize; new.len() + 1]; old.len() + 1];
        for (x, a) in old.iter().enumerate() {
            for (y, b) in new.iter().enumerate() {
                table[x + 1][y + 1] = if a == b {
                    table[x][y] + 1
                } else {
                    table[x][y + 1].max(table[x + 1][y])
                };
            }
        }
        table[old.len()][new.len()]
    }

    fn kept(letters: &[u8], out: &[LineRange]) -> Vec<u8> {
        let is_out = |line: u32| {
            out.iter()
                .any(|range| (range.first..=range.last).contains(&line))
        };
        (1..)
            .zip(letters)
            .filter(|(line, _)| !is_out(*line))
            .map(|(_, letter)| *letter)
            .collect()
    }

    #[test]
    fn random_texts_share_as_many_lines_as_the_plain_table_finds() {
        let mut random = Random::new(7);
        for round in 0..20_000 {
            let kinds = 1 + round % 5;
            let mut text = || -> Vec<u8> {
                let length = random.below(13);
                (0..length)
                    .map(|_| b'a' + u8::try_from(random.below(kinds)).unwrap())
                    .collect()
            };
            let (old, new) = (text(), text());
            let as_lines = |letters: &[u8]| -> Vec<u8> {
                letters.iter().flat_map(|letter| [*letter, b'\n']).collect()
            };
            let lines = compare(&as_lines(&old), &as_lines(&new)).unwrap_or_default();
            let (old_kept, new_kept) = (kept(&old, &lines.removed), kept(&new, &lines.added));
            assert_eq!(old_kept, new_kept, "{old:?} {new:?}");
            assert_eq!(old_kept.len(), most(&old, &new), "{old:?} {new:?}");
        }
    }

    #[test]
    fn two_large_texts_without_order_end_soon_and_hide_nothing() {
        let mut random = Random::new(3);
        let mut text = || -> Vec<u8> {
            (0..200_000)
                .flat_map(|_| format!("{}\n", random.below(500)).into_bytes())
                .collect()
        };
        let lines = compare(&text(), &text()).unwrap();
        let sum: u32 = lines
            .added
            .iter()
            .map(|range| range.last - range.first + 1)
            .sum();
        assert!(sum > 190_000, "{sum}");
    }
}
