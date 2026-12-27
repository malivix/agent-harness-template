//! Finds text that repeats itself within one window.

use super::super::project::copy_windows::WINDOW;

/// A table: the longest run around a window where each token equals the one `period` before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Table {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) period: usize,
}

impl Table {
    /// How far a place `from` tokens after a start must move to stand like one `to` tokens after.
    pub(super) fn shift(&self, from: usize, to: usize) -> usize {
        (to % self.period + self.period - from % self.period) % self.period
    }
}

/// The tables around some windows, by the start of the window.
pub(super) struct Tables(Vec<(usize, Table)>);

impl Tables {
    pub(super) fn at(&self, start: usize) -> Option<Table> {
        let found = self.0.binary_search_by_key(&start, |entry| entry.0);
        found.ok().map(|index| self.0[index].1)
    }
}

/// Finds the table around each of the windows at `starts`.
///
/// In a table many windows are equal, and which of them became the mark depends on what stands
/// before it. So two marks of equal tables can be shifted against each other.
pub(super) fn tables(kinds: &[u16], mut starts: Vec<usize>) -> Tables {
    starts.sort_unstable();
    starts.dedup();
    let mut found: Vec<(usize, Table)> = Vec::new();
    for start in starts {
        let last = found.last().map(|entry| entry.1);
        let known = last.filter(|table| start + WINDOW <= table.end);
        found.extend(
            known
                .or_else(|| table_at(kinds, start))
                .map(|table| (start, table)),
        );
    }
    Tables(found)
}

fn table_at(kinds: &[u16], start: usize) -> Option<Table> {
    let window = kinds.get(start..start + WINDOW)?;
    let is_equal = |at: Option<usize>| {
        at.and_then(|at| kinds.get(at..at + WINDOW))
            .is_some_and(|other| other == window)
    };
    let repeats =
        |&period: &usize| is_equal(start.checked_sub(period)) || is_equal(Some(start + period));
    let period = (1..=WINDOW).find(repeats)?;
    let before = kinds[..start]
        .iter()
        .rev()
        .zip(kinds[..start + period].iter().rev());
    let after = kinds[start..].iter().zip(&kinds[start + period..]);
    let equal = |pair: &(&u16, &u16)| pair.0 == pair.1;
    Some(Table {
        start: start - before.take_while(equal).count(),
        end: start + period + after.take_while(equal).count(),
        period,
    })
}
