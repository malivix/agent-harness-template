//! The `Ways` type.

/// The largest number of ways that is told apart.
pub(in crate::engine) const MOST: u64 = 1 << 63;

/// In how many ways a part of a function can be passed, by where they lead. All numbers stop at
/// [`MOST`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::engine) struct Ways {
    /// They go on behind it.
    pub(in crate::engine) on: u64,
    /// For a condition: it holds.
    pub(in crate::engine) yes: u64,
    /// For a condition: it does not hold.
    pub(in crate::engine) no: u64,
    /// They leave the statement around it.
    pub(in crate::engine) exits: Exits,
}

/// The ways that do not go on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::engine) struct Exits {
    /// `break`.
    pub(in crate::engine) out: u64,
    /// `continue`.
    pub(in crate::engine) round: u64,
    /// `break` or `continue` with the name of a loop.
    pub(in crate::engine) far: u64,
    /// `return` and `throw`.
    pub(in crate::engine) end: u64,
}

pub(in crate::engine) fn plus(a: u64, b: u64) -> u64 {
    a.saturating_add(b).min(MOST)
}

pub(in crate::engine) fn times(a: u64, b: u64) -> u64 {
    a.saturating_mul(b).min(MOST)
}

impl Ways {
    /// One way through.
    pub(in crate::engine) const PASS: Self = Self::through(1);

    pub(in crate::engine) const fn through(on: u64) -> Self {
        Self {
            on,
            yes: on,
            no: on,
            exits: Exits {
                out: 0,
                round: 0,
                far: 0,
                end: 0,
            },
        }
    }

    pub(in crate::engine) fn leaving(exits: Exits) -> Self {
        Self {
            exits,
            ..Self::default()
        }
    }

    /// All ways of a whole function. There is at least one, also when it never ends.
    pub(in crate::engine) fn all(self) -> u64 {
        plus(self.on, self.exits.all()).max(1)
    }
}

impl Exits {
    pub(in crate::engine) fn all(self) -> u64 {
        plus(plus(self.out, self.round), plus(self.far, self.end))
    }

    /// Both together.
    pub(in crate::engine) fn plus(self, other: Self) -> Self {
        Self {
            out: plus(self.out, other.out),
            round: plus(self.round, other.round),
            far: plus(self.far, other.far),
            end: plus(self.end, other.end),
        }
    }

    /// Each of them, reached in `ways` ways.
    pub(in crate::engine) fn times(self, ways: u64) -> Self {
        Self {
            out: times(self.out, ways),
            round: times(self.round, ways),
            far: times(self.far, ways),
            end: times(self.end, ways),
        }
    }
}
