//! The `LineOf` type.

/// Finds the lines of rising bytes in one pass.
#[derive(Clone, Debug)]
pub struct LineOf<'a> {
    starts: &'a [u32],
    line: usize,
}

impl<'a> LineOf<'a> {
    pub(super) fn new(starts: &'a [u32]) -> Self {
        Self { starts, line: 1 }
    }

    /// The line of `byte`, counted from 1. A byte before an earlier one gets the line reached.
    pub fn at(&mut self, byte: u32) -> u32 {
        while self.starts.get(self.line).is_some_and(|&next| next <= byte) {
            self.line += 1;
        }
        u32::try_from(self.line).unwrap_or(u32::MAX)
    }
}
