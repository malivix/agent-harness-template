//! Round outward when composing probabilities. Avoid deciding a service goal
//! on a difference smaller than the error accumulated along the paths.
#[derive(Clone, Copy)]
pub(super) struct Range {
    low: f64,
    high: f64,
}

impl Range {
    pub(super) const ONE: Self = Self {
        low: 1.0,
        high: 1.0,
    };
    fn around(p: f64) -> Self {
        Self {
            low: p.next_down().max(0.0),
            high: p.next_up().min(1.0),
        }
    }
    pub(super) fn and(self, other: Self) -> Self {
        Self {
            low: (self.low * other.low).next_down().max(0.0),
            high: (self.high * other.high).next_up().min(1.0),
        }
    }
    // p + q (1-p) is monotone in both inputs on the unit square.
    fn or(self, other: Self) -> Self {
        let min = other.low * (1.0 - self.low).next_down().max(0.0);
        let max = other.high * (1.0 - self.high).next_up();
        Self {
            low: (self.low + min.next_down()).next_down().max(0.0),
            high: (self.high + max.next_up()).next_up().min(1.0),
        }
    }
    pub(super) fn any(share: f64, mut copies: u32) -> Self {
        let mut group = Self::around(share);
        if copies == 1 {
            return group;
        }
        let mut result = Self {
            low: 0.0,
            high: 0.0,
        };
        while copies != 0 {
            if copies & 1 == 1 {
                result = result.or(group);
            }
            copies >>= 1;
            group = group.or(group);
        }
        result
    }
    pub(super) fn uncertain(self, goal: f64) -> bool {
        self.low <= goal.next_up() && self.high >= goal.next_down()
    }
    pub(super) fn overlaps(self, other: Self) -> bool {
        self.low <= other.high && self.high >= other.low
    }
}
