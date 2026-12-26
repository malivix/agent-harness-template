//! The `BaseValue` type.

use std::path::Path;
use std::sync::Arc;

use super::{PairKind, Reason, Value};

/// The value of an item at one merge base.
#[derive(Clone, Debug, PartialEq)]
pub enum BaseValue {
    /// The item was there.
    Known {
        /// Its value there.
        value: Value,
        /// How the two were paired.
        pair: PairKind,
        /// The file where it stood, when that is another one than now. The gaps of that file can
        /// alter the value. For a moved item without it every gap of the base can.
        path: Option<Arc<Path>>,
    },
    /// The item was not there, and everything that could hold it was read.
    Absent,
    /// Nobody can say.
    Unknown(Reason),
}

impl BaseValue {
    /// The value of the same item in the same file.
    #[must_use]
    pub fn same(value: Value) -> Self {
        Self::Known {
            value,
            pair: PairKind::Same,
            path: None,
        }
    }
}
