//! The `Limit` type.

use std::cmp::Ordering;
use std::fmt;

use serde::Deserialize;

use super::{Crossing, LimitKind};
use crate::engine::answer::{
    BaseValue, Bound, Comparison, Direction, Newness, PairKind, Sides, Value,
};

/// The one limit of a row, as its catalog file writes it. A share counts from 0 to 1 here.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    /// The kind. It says which of the other fields have a meaning; [`Limit::fault`] checks it.
    pub kind: LimitKind,
    /// The edge: more than this is beyond.
    pub over: Option<f64>,
    /// The edge: this or more is beyond.
    pub from: Option<f64>,
    /// The edge: less than this is beyond.
    pub under: Option<f64>,
    /// The edge: this or less is beyond.
    pub up_to: Option<f64>,
    /// The bad side, for `worse` and `percentile`.
    pub bad: Option<Direction>,
    /// For `worse`, and for `percentile` with `grown`: this difference or a smaller one does not
    /// count.
    pub step: Option<f64>,
    /// For `percentile`: which one, above 0 and below 100.
    pub at: Option<f64>,
    /// For `percentile`: how many values it needs.
    pub least: Option<usize>,
    /// For `percentile`: only a value that the change made worse.
    #[serde(default)]
    pub grown: bool,
    /// For `trend`: how many past values it needs.
    pub values: Option<usize>,
}

impl Limit {
    /// What is wrong with the fields, or `None`.
    #[must_use]
    pub fn fault(&self) -> Option<&'static str> {
        use LimitKind::{Declared, Each, Fixed, New, Percentile, Trend, Worse};
        let numbers = [
            self.over, self.from, self.under, self.up_to, self.step, self.at,
        ];
        if numbers.iter().flatten().any(|number| !number.is_finite()) {
            return Some("a number that is not finite");
        }
        let has_direction = matches!(self.kind, Worse | Percentile);
        let is_percentile = self.kind == Percentile;
        if self.has_edge() && !matches!(self.kind, New | Fixed) && !has_direction {
            return Some("an edge that has no meaning here");
        }
        if self.bad.is_some() != has_direction {
            return Some("`bad` belongs to `worse` and `percentile`, which need it");
        }
        if self.step.is_some() && self.kind != Worse && !self.grown {
            return Some("`step` belongs to `worse` and to `grown`");
        }
        if self.at.is_some() != is_percentile || self.least.is_some() != is_percentile {
            return Some("`at` and `least` belong to `percentile`, which needs both");
        }
        if self.at.is_some_and(|at| at <= 0.0 || at >= 100.0) {
            return Some("`at` must be above 0 and below 100");
        }
        if self.grown && !is_percentile {
            return Some("`grown` belongs to `percentile`");
        }
        match self.kind {
            Trend if self.values.is_none() => Some("`trend` needs `values`"),
            New | Worse | Fixed | Percentile | Declared | Each if self.values.is_some() => {
                Some("`values` belongs to `trend`")
            }
            New | Worse | Fixed | Percentile | Trend | Declared | Each => None,
        }
    }

    /// Whether a value is beyond the limit. `population` has the values of the whole project,
    /// rising; only a percentile looks at it.
    ///
    /// It says [`Crossing::Beyond`] only when that follows from the bounds.
    #[must_use]
    pub fn crossing(&self, sides: &Sides, population: &[f64]) -> Crossing {
        match self.kind {
            LimitKind::Fixed => self.edge(sides.head),
            LimitKind::New => self.new_beyond(sides),
            LimitKind::Worse => self.worse(sides),
            LimitKind::Percentile => self.percentile(sides, population),
            LimitKind::Trend | LimitKind::Each => Crossing::NoMark,
            LimitKind::Declared => Crossing::ByUnit,
        }
    }

    /// The same for a finding of a presence or an absence row, which has no value to compare.
    #[must_use]
    pub fn crossing_of_finding(&self, newness: &Newness) -> Crossing {
        match self.kind {
            LimitKind::Trend | LimitKind::Each => Crossing::NoMark,
            LimitKind::New => match newness {
                Newness::New => Crossing::Beyond,
                Newness::Old => Crossing::Within,
                Newness::NotKnown(_) | Newness::NotAsked => Crossing::NotComparable,
            },
            // The unit reports a finding only when it is beyond the limit.
            LimitKind::Worse | LimitKind::Fixed | LimitKind::Percentile | LimitKind::Declared => {
                Crossing::Beyond
            }
        }
    }

    fn edges(&self) -> String {
        let edges = [
            (self.over, "over"),
            (self.from, "from"),
            (self.under, "under"),
            (self.up_to, "up to"),
        ];
        let words = edges.into_iter();
        let words = words.filter_map(|(edge, word)| Some(format!("{word} {}", edge?)));
        words.collect::<Vec<_>>().join(" or ")
    }

    fn has_edge(&self) -> bool {
        let edges = [self.over, self.from, self.under, self.up_to];
        edges.iter().any(Option::is_some)
    }

    pub(super) fn edge(&self, value: Value) -> Crossing {
        if !self.has_edge() {
            return Crossing::ByUnit;
        }
        let sides = [
            self.over
                .map(|edge| is_above(value, edge, Ordering::Greater)),
            self.from.map(|edge| is_above(value, edge, Ordering::Equal)),
            self.under.map(|edge| is_below(value, edge, Ordering::Less)),
            self.up_to
                .map(|edge| is_below(value, edge, Ordering::Equal)),
        ];
        let mut found = Crossing::Within;
        for side in sides.into_iter().flatten() {
            match side {
                Some(true) => return Crossing::Beyond,
                Some(false) => {}
                None => found = Crossing::NotComparable,
            }
        }
        found
    }

    fn new_beyond(&self, sides: &Sides) -> Crossing {
        let now = self.edge(sides.head);
        if now != Crossing::Beyond {
            return now;
        }
        let mut is_open = sides.bases.is_empty();
        for base in &sides.bases {
            match base {
                BaseValue::Absent => {}
                BaseValue::Known { value, pair, .. } if *pair != PairKind::Guessed => {
                    match self.edge(*value) {
                        Crossing::Beyond => return Crossing::Within,
                        Crossing::Within => {}
                        Crossing::NotComparable
                        | Crossing::TooFew
                        | Crossing::NoMark
                        | Crossing::ByUnit => is_open = true,
                    }
                }
                BaseValue::Known { .. } | BaseValue::Unknown(_) => is_open = true,
            }
        }
        if is_open {
            Crossing::NotComparable
        } else {
            Crossing::Beyond
        }
    }

    fn worse(&self, sides: &Sides) -> Crossing {
        // Without an edge every value is far enough.
        let edge = if self.has_edge() {
            self.edge(sides.head)
        } else {
            Crossing::Beyond
        };
        if edge == Crossing::Within {
            return edge;
        }
        match self.compared(sides) {
            Comparison::Worse => self.past_step(sides, edge),
            Comparison::NoBase if sides.bases.is_empty() => Crossing::NotComparable,
            // A new item has nothing but the edge.
            Comparison::NoBase if self.has_edge() => edge,
            Comparison::NotWorse | Comparison::NoBase => Crossing::Within,
            Comparison::NotComparable => Crossing::NotComparable,
        }
    }

    fn percentile(&self, sides: &Sides, population: &[f64]) -> Crossing {
        let (Some(at), Some(least)) = (self.at, self.least) else {
            return Crossing::NotComparable;
        };
        if population.len() < least {
            return Crossing::TooFew;
        }
        let Some(edge) = nearest_rank(population, at) else {
            return Crossing::TooFew;
        };
        let is_outside = match self.bad {
            Some(Direction::Below) => is_below(sides.head, edge, Ordering::Less),
            Some(Direction::Above) | None => is_above(sides.head, edge, Ordering::Greater),
        };
        let fixed = if self.has_edge() {
            self.edge(sides.head)
        } else {
            Crossing::Beyond
        };
        match (is_outside, fixed) {
            (Some(false), _) | (_, Crossing::Within) => return Crossing::Within,
            (Some(true), Crossing::Beyond) => {}
            _ => return Crossing::NotComparable,
        }
        if !self.grown {
            return Crossing::Beyond;
        }
        match self.compared(sides) {
            Comparison::NoBase if sides.bases.is_empty() => Crossing::NotComparable,
            Comparison::Worse => self.past_step(sides, Crossing::Beyond),
            // A new item grew from nothing.
            Comparison::NoBase => Crossing::Beyond,
            Comparison::NotWorse => Crossing::Within,
            Comparison::NotComparable => Crossing::NotComparable,
        }
    }

    fn compared(&self, sides: &Sides) -> Comparison {
        sides.compare(self.bad.unwrap_or(Direction::Above))
    }

    /// `beyond` when the difference to each base is larger than the step.
    ///
    /// It is asked for a head that is worse, so the bounds already say that the difference is at
    /// least the printed one. Only two exact values say that it is not larger.
    fn past_step(&self, sides: &Sides, beyond: Crossing) -> Crossing {
        let Some(step) = self.step else {
            return beyond;
        };
        let head = sides.head;
        let mut found = beyond;
        for base in &sides.bases {
            let BaseValue::Known { value, .. } = base else {
                continue;
            };
            let numbers = head.amount.as_number().zip(value.amount.as_number());
            if numbers.is_some_and(|(now, before)| (now - before).abs() > step) {
                continue;
            }
            if head.bound == Bound::Exact && value.bound == Bound::Exact {
                return Crossing::Within;
            }
            found = Crossing::NotComparable;
        }
        found
    }
}

/// The limit in words, for a project that has set its own.
impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            LimitKind::New => "new".to_owned(),
            LimitKind::Worse => match self.step {
                Some(step) => format!("worse by more than {step}"),
                None => "worse than before".to_owned(),
            },
            LimitKind::Fixed => String::new(),
            LimitKind::Percentile => {
                let part = 100.0 - self.at.unwrap_or_default();
                let least = self.least.unwrap_or_default();
                let grown = match self.step {
                    Some(step) => format!(", and grown by more than {step}"),
                    None if self.grown => ", and grown".to_owned(),
                    None => String::new(),
                };
                format!("among the worst {part} % of at least {least} values{grown}")
            }
            LimitKind::Trend => "none, it is a trend".to_owned(),
            LimitKind::Declared => "the one in harness/declared.toml".to_owned(),
            LimitKind::Each => "each is shown".to_owned(),
        };
        let mut words = vec![kind, self.edges()];
        words.retain(|word| !word.is_empty());
        f.write_str(&words.join(", "))
    }
}

/// Whether the truth is above `edge`, or on it when `least` is `Equal`. `None` when the bound
/// leaves it open.
fn is_above(value: Value, edge: f64, least: Ordering) -> Option<bool> {
    let order = value.amount.as_number()?.partial_cmp(&edge)?;
    let is_beyond = order >= least;
    let is_proven = match value.bound {
        Bound::Exact => true,
        Bound::AtLeast => is_beyond,
        Bound::AtMost => !is_beyond,
        Bound::Estimate => false,
    };
    is_proven.then_some(is_beyond)
}

/// Whether the truth is below `edge`, or on it when `most` is `Equal`.
fn is_below(value: Value, edge: f64, most: Ordering) -> Option<bool> {
    let order = value.amount.as_number()?.partial_cmp(&edge)?;
    let is_beyond = order <= most;
    let is_proven = match value.bound {
        Bound::Exact => true,
        Bound::AtLeast => !is_beyond,
        Bound::AtMost => is_beyond,
        Bound::Estimate => false,
    };
    is_proven.then_some(is_beyond)
}

/// The smallest value with at least `at` percent of all values up to it.
#[expect(
    clippy::cast_precision_loss,
    reason = "a count above 2^53 does not fit into memory"
)]
fn nearest_rank(rising: &[f64], at: f64) -> Option<f64> {
    let count = rising.len() as f64;
    // The first rank that is large enough stands between these two.
    let (mut low, mut high) = (0, rising.len());
    while low < high {
        let middle = low.midpoint(high);
        if (middle + 1) as f64 * 100.0 < at * count {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    rising.get(low).copied()
}

#[cfg(test)]
mod tests;
