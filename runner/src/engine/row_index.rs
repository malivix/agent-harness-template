//! The `RowIndex` type.

use super::facts::{FileId, RowRef};

/// Turns rows of many files into numbers without holes, so that a join can use plain lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowIndex {
    /// The number of the first row of each file, then the count of all.
    starts: Vec<u32>,
}

impl RowIndex {
    /// `counts` gives the number of rows of each file, in the order of the `FileId`s, and 0 for a
    /// file without a record.
    #[must_use]
    pub fn new(counts: impl IntoIterator<Item = usize>) -> Self {
        let mut total = 0_u32;
        let mut starts = vec![0];
        for count in counts {
            total = total.saturating_add(u32::try_from(count).unwrap_or(u32::MAX));
            starts.push(total);
        }
        Self { starts }
    }

    /// The number of a row, or `None` when there is no such row.
    #[must_use]
    pub fn number(&self, row: RowRef) -> Option<u32> {
        let start = *self.starts.get(row.file.index())?;
        let end = *self.starts.get(row.file.index() + 1)?;
        let number = start.checked_add(row.row)?;
        (number < end).then_some(number)
    }

    /// The row with this number.
    #[must_use]
    pub fn row(&self, number: u32) -> Option<RowRef> {
        if number >= self.len() {
            return None;
        }
        let file = self.starts.partition_point(|&start| start <= number) - 1;
        Some(RowRef {
            file: FileId(u32::try_from(file).unwrap_or(u32::MAX)),
            row: number - self.starts[file],
        })
    }

    /// How many rows there are.
    #[must_use]
    pub fn len(&self) -> u32 {
        self.starts.last().copied().unwrap_or(0)
    }

    /// True without a row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_numbers_go_both_ways() {
        let index = RowIndex::new([2, 0, 0, 3]);
        let rows: Vec<RowRef> = (0..5).map(|number| index.row(number).unwrap()).collect();
        let found: Vec<(u32, u32)> = rows.iter().map(|row| (row.file.0, row.row)).collect();
        assert_eq!(found, [(0, 0), (0, 1), (3, 0), (3, 1), (3, 2)]);
        for (number, row) in (0..).zip(rows) {
            assert_eq!(index.number(row), Some(number));
        }
        assert_eq!(index.row(5), None);
        for (file, row) in [(0, 2), (1, 0), (4, 0), (3, u32::MAX)] {
            let file = FileId(file);
            assert_eq!(index.number(RowRef { file, row }), None);
        }
    }
}
