//! The `Amount` type.

use std::cmp::Ordering;
use std::fmt;

/// A value in the form that keeps it honest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Amount {
    /// A sum or a maximum: it never falls when more is read. A number that can fall is a
    /// [`Amount::Number`], because [`judge`](super::judge) says "at least" for a count whose
    /// scope was read in part.
    Count(u64),
    /// A part of a whole. A whole of 0 is unknown and never 0 or 100 %.
    Share {
        /// The part.
        part: u64,
        /// The whole.
        whole: u64,
    },
    /// Any other number.
    Number(f64),
    /// Yes or no.
    Yes(bool),
}

impl Amount {
    /// False for a share of nothing and for a number that is not finite.
    #[must_use]
    pub fn is_defined(self) -> bool {
        match self {
            Self::Count(_) | Self::Yes(_) => true,
            Self::Share { part, whole } => whole > 0 && part <= whole,
            Self::Number(number) => number.is_finite(),
        }
    }

    /// The amount as a number, for limits and percentiles. A share is between 0 and 1.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "limits compare to about 15 digits; exact comparison is `compare`"
    )]
    pub fn as_number(self) -> Option<f64> {
        if !self.is_defined() {
            return None;
        }
        Some(match self {
            Self::Count(count) => count as f64,
            Self::Share { part, whole } => part as f64 / whole as f64,
            Self::Number(number) => number,
            Self::Yes(yes) => f64::from(u8::from(yes)),
        })
    }

    /// The order of two defined amounts of one kind. Counts and shares compare exactly.
    #[must_use]
    pub fn compare(self, other: Self) -> Option<Ordering> {
        if !self.is_defined() || !other.is_defined() {
            return None;
        }
        match (self, other) {
            (Self::Count(left), Self::Count(right)) => Some(left.cmp(&right)),
            (
                Self::Share { part, whole },
                Self::Share {
                    part: other_part,
                    whole: other_whole,
                },
            ) => {
                let left = u128::from(part) * u128::from(other_whole);
                Some(left.cmp(&(u128::from(other_part) * u128::from(whole))))
            }
            (Self::Number(left), Self::Number(right)) => left.partial_cmp(&right),
            (Self::Yes(left), Self::Yes(right)) => Some(left.cmp(&right)),
            _ => None,
        }
    }
}

/// Four significant digits: logarithms can differ in the last bit between systems.
fn four_digits(number: f64) -> String {
    let rounded = format!("{number:.3e}");
    match rounded.parse::<f64>() {
        // Adding 0 turns -0 into 0.
        Ok(value) if (1e-6..1e15).contains(&value.abs()) || value == 0.0 => {
            format!("{}", value + 0.0)
        }
        _ => rounded,
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Count(count) => write!(f, "{count}"),
            Self::Share { part, whole } => match self.as_number() {
                // The counts stand beside it, because 99.999 % rounds to 100 %.
                Some(share) => write!(f, "{part} of {whole} ({} %)", four_digits(share * 100.0)),
                None => f.write_str("unknown"),
            },
            Self::Number(number) if number.is_finite() => f.write_str(&four_digits(*number)),
            Self::Number(_) => f.write_str("unknown"),
            Self::Yes(true) => f.write_str("yes"),
            Self::Yes(false) => f.write_str("no"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_of_nothing_has_no_value() {
        let nothing = Amount::Share { part: 0, whole: 0 };
        assert_eq!(nothing.as_number(), None);
        assert_eq!(nothing.to_string(), "unknown");
        assert_eq!(nothing.compare(nothing), None);
        assert_eq!(Amount::Number(f64::NAN).to_string(), "unknown");
        assert_eq!(Amount::Number(f64::INFINITY).as_number(), None);
    }

    #[test]
    fn numbers_print_with_four_digits() {
        let text = |number| Amount::Number(number).to_string();
        assert_eq!(text(0.0), "0");
        assert_eq!(text(-0.0), "0");
        assert_eq!(text(1.0 / 3.0), "0.3333");
        assert_eq!(text(9.99996), "10");
        assert_eq!(text(123_456.0), "123500");
        assert_eq!(text(-2.5), "-2.5");
        assert_eq!(text(1e300), "1.000e300");
        let almost = Amount::Share {
            part: 99_999,
            whole: 100_000,
        };
        assert_eq!(almost.to_string(), "99999 of 100000 (100 %)");
    }

    #[test]
    fn shares_compare_without_rounding() {
        let big = u64::MAX;
        let less = Amount::Share {
            part: big - 2,
            whole: big - 1,
        };
        let more = Amount::Share {
            part: big - 1,
            whole: big,
        };
        assert_eq!(less.compare(more), Some(Ordering::Less));
        assert_eq!(Amount::Count(1).compare(Amount::Number(1.0)), None);
    }
}
