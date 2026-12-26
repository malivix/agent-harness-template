//! The `RunOfNodes` type.

use super::ways::{Exits, Ways, plus, times};

/// Parts that are passed one after the other: statements, or an expression with its `&&` and `||`.
///
/// `&&` binds closer than `||`. Round brackets leave no node and `!` neither, so `(a || b) && c` is
/// counted as `a || b && c`: 4 ways and not 5. The number is an estimate where both are mixed.
#[derive(Clone, Copy, Debug)]
pub(in crate::engine) struct RunOfNodes {
    /// Ways through the part since the last operator.
    part: u64,
    /// Ways in which all parts since the last `||` hold.
    group_yes: u64,
    /// Ways in which one of them does not.
    group_no: u64,
    /// Ways in which no group before this one holds.
    before_no: u64,
    /// Ways in which one of them holds.
    before_yes: u64,
    exits: Exits,
}

impl RunOfNodes {
    pub(in crate::engine) const NEW: Self = Self {
        part: 1,
        group_yes: 1,
        group_no: 0,
        before_no: 1,
        before_yes: 0,
        exits: Exits {
            out: 0,
            round: 0,
            far: 0,
            end: 0,
        },
    };

    /// The next part.
    pub(in crate::engine) fn add(&mut self, next: Ways) {
        let here = times(times(self.before_no, self.group_yes), self.part);
        self.exits = self.exits.plus(next.exits.times(here));
        self.part = times(self.part, next.on);
    }

    /// `&&`.
    pub(in crate::engine) fn and(&mut self) {
        self.group_yes = times(self.group_yes, self.part);
        self.group_no = plus(self.group_no, self.group_yes);
        self.part = 1;
    }

    /// `||`.
    pub(in crate::engine) fn or(&mut self) {
        self.and();
        self.before_yes = plus(self.before_yes, times(self.before_no, self.group_yes));
        self.before_no = times(self.before_no, self.group_no);
        (self.group_yes, self.group_no) = (1, 0);
    }

    /// `??`: the right side is asked or not.
    pub(in crate::engine) fn coalesce(&mut self) {
        self.part = times(self.part, 2);
    }

    /// The ways through all of it.
    pub(in crate::engine) fn end(mut self) -> Ways {
        self.and();
        let last_yes = times(self.before_no, self.group_yes);
        let no = times(self.before_no, self.group_no);
        Ways {
            // The value of the last part is not asked, so it does not split the way.
            on: plus(self.before_yes, no),
            yes: plus(self.before_yes, last_yes),
            no,
            exits: self.exits,
        }
    }
}
