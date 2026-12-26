//! The `Bases` type.

/// Some of the merge bases, by their position. There are at most four.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Bases(u8);

impl Bases {
    pub(super) fn add(&mut self, base: usize) {
        self.0 |= bit(base);
    }

    pub(super) fn remove(&mut self, base: usize) {
        self.0 &= !bit(base);
    }

    pub(super) fn has(self, base: usize) -> bool {
        self.0 & bit(base) != 0
    }
}

fn bit(base: usize) -> u8 {
    u32::try_from(base)
        .ok()
        .and_then(|base| 1_u8.checked_shl(base))
        .unwrap_or(0)
}
