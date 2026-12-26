//! Hashes with a start value that is random for each process.
//!
//! A prepared file so cannot force collisions, and no hash leaves the run. All workers share the
//! start value, because the bodies and windows of different files are compared.

use std::hash::{BuildHasher, RandomState};
use std::sync::LazyLock;

use super::super::facts::BodyKey;

/// The random numbers of this process.
static SEEDS: LazyLock<Seeds> = LazyLock::new(Seeds::new);

/// See [`SEEDS`].
#[derive(Debug)]
pub(in crate::engine) struct Seeds {
    texts: RandomState,
    /// Odd factors, so that no factor is 0.
    factors: [u64; 3],
}

impl Seeds {
    fn new() -> Self {
        let texts = RandomState::new();
        let factors = [1_u8, 2, 3].map(|number| texts.hash_one(number) | 1);
        Self { texts, factors }
    }

    /// The seeds of this process.
    pub(in crate::engine) fn get() -> &'static Self {
        &SEEDS
    }

    /// The code of a text.
    pub(in crate::engine) fn text(&self, text: &[u8]) -> u64 {
        self.texts.hash_one(text)
    }

    /// The code of a small number, such as that of an operator.
    pub(in crate::engine) fn number(&self, number: u32) -> u64 {
        fold(u64::from(number) ^ self.factors[1], self.factors[2])
    }

    /// The factor of the rolling hash.
    pub(in crate::engine) fn factor(&self) -> u64 {
        self.factors[0]
    }

    /// Spreads all bits of a rolling hash, whose low bits depend on few tokens.
    pub(in crate::engine) fn spread(&self, hash: u64) -> u64 {
        fold(hash ^ self.factors[2], self.factors[1])
    }

    /// `key` with one more code. The order of the codes counts.
    #[inline]
    pub(in crate::engine) fn add(&self, key: BodyKey, code: u64) -> BodyKey {
        let [first, second] = key.0;
        BodyKey([
            fold(first ^ code, self.factors[0]).wrapping_add(self.factors[1]),
            fold(second.rotate_left(23) ^ code, self.factors[2]).wrapping_add(self.factors[0]),
        ])
    }
}

/// Both halves of the product, so each bit of `a` reaches all bits.
#[inline]
fn fold(a: u64, b: u64) -> u64 {
    let (low, high) = a.carrying_mul(b, 0);
    low ^ high
}

/// A hash of a path and a name that is the same in each run and on each machine. It picks the
/// sample, so it must not have a random start.
pub(in crate::engine) fn fixed(path: &[u8], name: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    // A path has no byte 0, so the two parts cannot run into each other.
    for byte in path.iter().chain(&[0]).chain(name) {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    // The plain form changes its high bits little for short texts, and the sample takes the
    // smallest ones.
    fold(hash, 0x9e37_79b9_7f4a_7c15)
}
