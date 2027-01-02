//! What an answer is: what a row claims, what it rests on, and [`judge`].
//!
//! A unit says what it found ([`RowAnswers`]). The engine says what was read ([`Coverage`]).
//! [`judge`] joins both and is the only place that builds an [`Outcome`]. A unit never sees the
//! coverage of its row, so it cannot claim more than was read.

mod amount;
mod base_coverage;
mod base_match;
mod base_value;
mod bound;
mod claim;
mod comparison;
mod coverage;
mod direction;
mod finding;
mod gap;
mod judge;
mod line_range;
mod link_count;
mod looks_at;
mod measurement;
mod newness;
mod origin;
mod outcome;
mod pair_kind;
mod place;
mod reason;
mod rests;
mod row_answers;
mod side_coverage;
mod sides;
mod value;

pub use amount::Amount;
pub use base_coverage::BaseCoverage;
pub use base_match::BaseMatch;
pub use base_value::BaseValue;
pub use bound::Bound;
pub use claim::Claim;
pub use comparison::Comparison;
pub use coverage::Coverage;
pub use direction::Direction;
pub use finding::{Finding, ReviewQuestion};
pub use gap::Gap;
pub use judge::judge;
pub use line_range::LineRange;
pub use link_count::LinkCount;
pub use looks_at::LooksAt;
pub use measurement::Measurement;
pub use newness::Newness;
pub use origin::Origin;
pub use outcome::Outcome;
pub use pair_kind::PairKind;
pub use place::Place;
pub use reason::Reason;
pub use rests::Rests;
pub use row_answers::RowAnswers;
pub use side_coverage::SideCoverage;
pub use sides::Sides;
pub use value::Value;
